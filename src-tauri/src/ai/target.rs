//! Where a request goes: the provider, its address, the key tied to that address, and the
//! HTTP client.

use super::providers::Reasoning::Effort;
use super::providers::{offered, rule_for, Provider, Reasoning, Search, Wire, PROVIDERS};
use crate::config::{AiConfig, AiProfile};
use crate::lock::Locked;
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const ANTHROPIC_VERSION: &str = "2026-10-21";

/// Models that take server-side fallbacks on the Anthropic API: on a policy decline
/// the request reruns on another model instead of just stopping.
const FALLBACK_MODELS: &[&str] = &["claude-fable-5-2", "claude-fable-5-1", "claude-opus-5-5", "claude-opus-5", "claude-sonnet-5-5"];

/// Local servers (Ollama, LM Studio) skip the system proxy: hyper-util doesn't honor
/// its `<local>` bypass, so a proxy would get loopback requests it can't reach.
fn loopback(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    let host = u.host_str().unwrap_or("").trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
    match host.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => host == "localhost" || host.ends_with(".localhost"),
    }
}

/// No redirects: a key goes only to the address it was saved for, and on the way to
/// another host reqwest takes out `Authorization` but not `x-api-key`.
fn builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::none())
}

/// A client reads the system proxy once, when it is built, so it is built again
/// whenever the proxy settings have changed since.
pub fn client(url: &str) -> reqwest::Client {
    static LOCAL: OnceLock<reqwest::Client> = OnceLock::new();
    static CLIENT: Mutex<Option<(Vec<u16>, reqwest::Client)>> = Mutex::new(None);
    if loopback(url) {
        return LOCAL.get_or_init(|| builder().no_proxy().build().expect("http client")).clone();
    }
    let proxy = proxy_settings();
    let mut cached = CLIENT.locked();
    match &*cached {
        Some((p, c)) if *p == proxy => c.clone(),
        _ => {
            let c = builder().build().expect("http client");
            *cached = Some((proxy, c.clone()));
            c
        }
    }
}

/// The system proxy settings as reqwest reads them (WinINet's, in the registry), only
/// to tell when they change.
#[cfg(windows)]
fn proxy_settings() -> Vec<u16> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_ANY};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
    let mut all = Vec::new();
    for name in ["ProxyEnable", "ProxyServer", "ProxyOverride"] {
        let name = wide(name);
        let mut buf = [0u16; 1024];
        let mut bytes = (buf.len() * 2) as u32;
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_ANY,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if rc == 0 {
            all.extend_from_slice(&buf[..(bytes as usize).div_ceil(2)]);
        }
        all.push(0xFFFF);
    }
    all
}

#[cfg(not(windows))]
fn proxy_settings() -> Vec<u16> {
    Vec::new()
}

pub struct Target {
    pub wire: Wire,
    pub base: String,
    pub key: String,
    pub model: String,
    /// Anthropic's own API, which takes the extras that only it knows.
    pub official: bool,
    pub search: Search,
    /// How the reasoning level goes in.
    pub reasoning: Reasoning,
    /// The user's reasoning level for this provider, if the model takes it; empty for
    /// the model's own default.
    pub level: String,
    /// The prompt as the user rewrote it, for the tools' descriptions (`PROMPTS`).
    pub edits: BTreeMap<String, String>,
}

/// The provider `id` names: a built-in one, or one the user added, which works like the
/// template it names.
fn provider_of(ai: &AiConfig, id: &str) -> Option<&'static Provider> {
    let id = match ai.custom_providers.iter().find(|c| c.id == id) {
        Some(c) if c.kind == "custom-anthropic" => "custom-anthropic",
        Some(_) => "custom",
        None => id,
    };
    PROVIDERS.iter().find(|p| p.id == id)
}

/// What a key for `provider` is tied to: the address the user typed in, or "" while it
/// uses the built-in one. The built-in one is in the code, out of the settings page's
/// reach, so a later version may move it without everyone typing their keys in again.
/// None while there's no address at all: a key would have nowhere to go yet.
pub fn key_address(ai: &AiConfig, provider: &str) -> Option<String> {
    let p = provider_of(ai, provider)?;
    let own = ai.profiles.get(provider).map_or("", |pr| pr.base_url.trim().trim_end_matches('/'));
    (!own.is_empty() || !p.base_url.is_empty()).then(|| own.to_string())
}

/// Whether `bound`, where an earlier build tied `provider`'s key, is the provider's
/// built-in address while the provider still uses that one: what is now tied as "".
pub fn builtin_bound(ai: &AiConfig, provider: &str, bound: &str) -> bool {
    key_address(ai, provider).is_some_and(|a| a.is_empty())
        && provider_of(ai, provider).is_some_and(|p| crate::secrets::may_go(bound, p.base_url))
}

/// The address requests for `provider` go to: the one set for it, or the provider's
/// own; empty for none.
fn base_for(ai: &AiConfig, provider: &str) -> Option<String> {
    let p = provider_of(ai, provider)?;
    let own = ai.profiles.get(provider).map_or("", |pr| pr.base_url.trim().trim_end_matches('/'));
    Some(if own.is_empty() { p.base_url } else { own }.to_string())
}

pub fn target(ai: &AiConfig, provider: &str, need_model: bool) -> Result<Target, String> {
    let p = provider_of(ai, provider).ok_or("不认识这个服务商")?;
    let empty = AiProfile::default();
    let profile = ai.profiles.get(provider).unwrap_or(&empty);
    let base = base_for(ai, provider).unwrap_or_default();
    let base = base.as_str();
    if base.is_empty() {
        return Err("先在设置里填上 API 地址吧～".into());
    }
    let key = crate::secrets::key(&profile.api_key, provider);
    if p.needs_key && key.is_empty() {
        return Err("先在设置里填上 API 密钥吧～".into());
    }
    if !key.is_empty() {
        // Shown with the address it would go to now, which the user should look at
        // before typing the key in again: something else may have changed it.
        match (crate::secrets::bound(provider), key_address(ai, provider)) {
            (Some(b), Some(now)) if crate::secrets::may_go(&b, &now) => {}
            (Some(_), _) => {
                return Err(format!(
                    "API 地址改过了，现在是 {base}。密钥只发给填它时的那个地址：确认这个地址没问题，再在设置里把密钥重新填一次吧～"
                ))
            }
            // Not bound at start (`secrets::bind_unbound`): nothing to tell where it may
            // go, so it goes nowhere until it's typed in again.
            (None, _) => {
                return Err(format!("这个密钥还没记下能发去哪个地址。现在的 API 地址是 {base}：确认没问题，再在设置里把密钥重新填一次吧～"))
            }
        }
    }
    let model = Some(profile.model.trim()).filter(|m| !m.is_empty()).unwrap_or(p.model);
    if need_model && model.is_empty() {
        return Err("先在设置里选个模型吧～".into());
    }
    // Whatever the user pasted: the base, or the base with the endpoint on it.
    let base = match p.wire {
        Wire::OpenAi => base.trim_end_matches("/chat/completions").trim_end_matches("/models"),
        Wire::Anthropic => base.trim_end_matches("/messages").trim_end_matches("/models").trim_end_matches("/v1"),
    };
    // A level the model doesn't take (picked for another model) is left out, and so is
    // one for a model whose levels are a guess unless it was picked for this one.
    let mine = profile.reasoning_model.trim().eq_ignore_ascii_case(model) || !rule_for(p, model).is_some_and(|l| l.guess);
    let levels = offered(p, model);
    let level = profile.reasoning.trim();
    Ok(Target {
        wire: p.wire,
        base: base.to_string(),
        key: key.to_string(),
        model: model.to_string(),
        official: p.id == "anthropic" && base == p.base_url,
        search: p.search,
        reasoning: levels.map_or(Effort, |l| l.0),
        level: levels.filter(|l| mine && l.1.contains(&level)).map_or(String::new(), |_| level.to_owned()),
        edits: ai.prompts.clone(),
    })
}

impl Target {
    pub fn url(&self, path: &str) -> String {
        match self.wire {
            Wire::OpenAi => format!("{}/{path}", self.base),
            Wire::Anthropic => format!("{}/v1/{path}", self.base),
        }
    }

    pub fn authed(&self, rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let mut rb = rb;
        match self.wire {
            Wire::OpenAi if !self.key.is_empty() => rb = rb.bearer_auth(&self.key),
            Wire::OpenAi => {}
            Wire::Anthropic => {
                // Compatible services may not know a version newer than the first.
                rb = rb.header("anthropic-version", if self.official { ANTHROPIC_VERSION } else { "2023-06-01" });
                if !self.key.is_empty() {
                    rb = rb.header("x-api-key", &self.key);
                    // Compatible services differ on which one they read.
                    if !self.official {
                        rb = rb.bearer_auth(&self.key);
                    }
                }
            }
        }
        rb
    }

    /// Which model at which address, for remembering what it can't do.
    pub fn key(&self) -> String {
        format!("{} {}", self.base, self.model)
    }

    pub fn fallbacks(&self) -> bool {
        self.official && FALLBACK_MODELS.contains(&self.model.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bindings in a folder of the test run's own, so that keys can be tied. They are
    /// kept in memory too, so the folder can go as each test ends (`drop_bindings`).
    fn bindings_dir() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("clawd-pet-ai-{}", std::process::id()))
    }

    fn test_bindings() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| crate::secrets::load_bindings(&bindings_dir(), |_, _| false));
    }

    fn drop_bindings() {
        let _ = std::fs::remove_dir_all(bindings_dir());
    }

    #[test]
    fn a_key_goes_only_to_the_address_it_was_saved_for() {
        test_bindings();
        let mut ai = AiConfig { provider: "moonshot".into(), ..Default::default() };
        ai.profiles.insert("moonshot".into(), AiProfile { api_key: "k".into(), ..Default::default() });
        let err = |ai: &AiConfig| target(ai, "moonshot", false).err().unwrap_or_default();
        // Not tied to anything: goes nowhere.
        crate::secrets::unbind("moonshot");
        assert!(err(&ai).contains("还没记下"), "{}", err(&ai));
        // Tied to the built-in address, while that's the one in use.
        assert_eq!(key_address(&ai, "moonshot").as_deref(), Some(""));
        crate::secrets::bind("moonshot", "");
        assert_eq!(err(&ai), "");
        // An address typed in since: not without the key typed in again, and the
        // message says where it would go.
        ai.profiles.get_mut("moonshot").unwrap().base_url = "https://elsewhere.example/v1/".into();
        assert!(err(&ai).contains("https://elsewhere.example/v1"), "{}", err(&ai));
        crate::secrets::bind("moonshot", &key_address(&ai, "moonshot").unwrap());
        assert_eq!(err(&ai), "");
        crate::secrets::unbind("moonshot");
        // No such provider: nothing to tie a key to.
        assert_eq!(key_address(&AiConfig::default(), "nobody"), None);
        drop_bindings();
    }

    #[test]
    fn an_old_binding_to_the_built_in_address_reads_as_the_built_in_one() {
        let mut ai = AiConfig::default();
        let builtin = provider_of(&ai, "moonshot").unwrap().base_url;
        assert!(!builtin.is_empty());
        assert!(builtin_bound(&ai, "moonshot", builtin));
        assert!(builtin_bound(&ai, "moonshot", &format!("{}/", builtin.to_uppercase())));
        assert!(!builtin_bound(&ai, "moonshot", "https://elsewhere.example/v1"));
        // Typed in by the user, the same address stays what it was.
        ai.profiles.insert("moonshot".into(), AiProfile { base_url: builtin.into(), ..Default::default() });
        assert!(!builtin_bound(&ai, "moonshot", builtin));
        // No such provider.
        assert!(!builtin_bound(&ai, "nobody", builtin));
    }

    #[test]
    fn a_guessed_level_goes_only_to_the_model_it_was_picked_for() {
        test_bindings();
        crate::secrets::bind("mistral", "");
        let mut ai = AiConfig { provider: "mistral".into(), ..Default::default() };
        let mine = AiProfile { api_key: "k".into(), model: "codestral-9".into(), reasoning: "high".into(), ..Default::default() };
        ai.profiles.insert("mistral".into(), mine);
        let level = |ai: &AiConfig| target(ai, "mistral", true).map(|t| t.level).unwrap_or_default();
        // Kept from before, or picked for another model.
        assert_eq!(level(&ai), "");
        ai.profiles.get_mut("mistral").unwrap().reasoning_model = "Codestral-9".into();
        assert_eq!(level(&ai), "high");
        // Models the provider describes go by their own levels.
        ai.profiles.get_mut("mistral").unwrap().model = "mistral-small-2".into();
        assert_eq!(level(&ai), "high");
        drop_bindings();
    }
}
