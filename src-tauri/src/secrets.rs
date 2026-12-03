//! API keys, kept in the Windows Credential Manager: one generic credential per key,
//! under `clawd-pet/<provider id>`, and `clawd-pet/exa` for Exa's. config.json holds a
//! key only while the vault couldn't take it (`migrate`); such a key goes before the
//! vault's. The front end never sees a key: `hide` takes them out of the config it gets,
//! `keep` puts back the ones config.json holds when it sends the config back, and
//! `status` tells the settings page which keys there are, by their last characters.
//!
//! A provider's key goes only to the address it was saved for (`bind`, in
//! `~/.clawd-pet/key-urls.json`, which the front end can't write): the address can be
//! changed through `set_config`, and a page that got to call that could otherwise have
//! the key sent wherever it likes. After a change of address the key is filled in again.

use crate::config::{AiConfig, Config};
use crate::lock::Locked;
use crate::log::OrLog;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What `which` is for Exa's key; anything else is a provider id.
pub const EXA: &str = "exa";

const PREFIX: &str = "clawd-pet/";

/// Why the vault last turned a key down at startup, for the settings page.
static TROUBLE: Mutex<Option<String>> = Mutex::new(None);
/// One change to the vault at a time from this process (`migrate`, `set`, `rename`): a key
/// is written and read back, or moved, with no other change landing in between.
static VAULT: Mutex<()> = Mutex::new(());

/// Where each key may go: the file, and provider id -> address.
static BOUND: Mutex<Option<(PathBuf, Map<String, Value>)>> = Mutex::new(None);

fn target(which: &str) -> String {
    format!("{PREFIX}{which}")
}

/// The key config.json holds for `which`, if there is a place for one.
fn plain_mut<'a>(ai: &'a mut AiConfig, which: &str) -> Option<&'a mut String> {
    if which == EXA {
        Some(&mut ai.exa_key)
    } else {
        ai.profiles.get_mut(which).map(|p| &mut p.api_key)
    }
}

/// The key for `which`: the one config.json still holds (`plain`), or the vault's;
/// empty for none.
pub fn key(plain: &str, which: &str) -> String {
    match plain.trim() {
        "" => cred::read(&target(which)).or_log(&format!("read the key for {which}")).flatten().unwrap_or_default().trim().to_owned(),
        plain => plain.to_owned(),
    }
}

/// Writes `key` for `which` and reads it back: only a key the vault gives back as
/// written counts as kept.
fn store(which: &str, key: &str) -> Result<(), String> {
    let target = target(which);
    cred::write(&target, key)?;
    match cred::read(&target)? {
        Some(back) if back == key => Ok(()),
        Some(_) => Err("写进去的和读出来的对不上".into()),
        None => Err("写进去了，却读不出来".into()),
    }
}

/// Moves the keys config.json still holds into the vault, taking each out of `ai` only
/// once the vault has it. Gives back whether `ai` changed (and wants saving).
pub fn migrate(ai: &mut AiConfig) -> bool {
    let _vault = VAULT.locked();
    let mut changed = false;
    let mut trouble = None;
    let plains = ai.profiles.iter_mut().map(|(id, p)| (id.as_str(), &mut p.api_key));
    for (which, plain) in plains.chain([(EXA, &mut ai.exa_key)]) {
        if plain.trim().is_empty() {
            continue;
        }
        match store(which, plain.trim()) {
            Ok(()) => {
                plain.clear();
                changed = true;
            }
            Err(e) => {
                crate::log::error(format_args!("move the key for {which} into the Credential Manager: {e}"));
                trouble = Some(e);
            }
        }
    }
    *TROUBLE.locked() = trouble;
    changed
}

/// Puts `key` in the vault for `which`, or with an empty one, takes it out. Gives back
/// whether `ai` changed (config.json no longer holds a key for it), and whether that went
/// through. A key that doesn't go in leaves config.json as it was; removing one takes it
/// out of config.json even when the vault fails, as config.json holds one just then.
pub fn set(ai: &mut AiConfig, which: &str, key: &str) -> (bool, Result<(), String>) {
    let _vault = VAULT.locked();
    let key = key.trim();
    if !key.is_empty() {
        if let Err(e) = store(which, key) {
            crate::log::error(format_args!("store the key for {which}: {e}"));
            return (false, Err(format!("没能存进 Windows 凭据管理器：{e}")));
        }
    }
    let changed = plain_mut(ai, which).is_some_and(|p| !std::mem::take(p).is_empty());
    let done = if key.is_empty() {
        cred::delete(&target(which)).map_err(|e| {
            crate::log::error(format_args!("delete the key for {which}: {e}"));
            format!("没能从 Windows 凭据管理器里删掉：{e}")
        })
    } else {
        Ok(())
    };
    (changed, done)
}

/// Whether config.json still holds any key.
pub fn any_plain(ai: &AiConfig) -> bool {
    !ai.exa_key.trim().is_empty() || ai.profiles.values().any(|p| !p.api_key.trim().is_empty())
}

/// Takes the keys out of the config.json at `path`, if there is one holding any: the one
/// at the old location, which stays behind after the config is copied over. Only keys
/// the vault holds the same go; one typed in over there since (by an older version still
/// using that file) has no other copy and stays.
pub fn strip_file(path: &Path) {
    let Ok(Some(mut cfg)) = crate::store::read::<Value>(path) else { return };
    if !strip(&mut cfg, |which, plain| plain.trim().is_empty() || key("", which) == plain.trim()) {
        return;
    }
    if let Ok(text) = serde_json::to_string_pretty(&cfg) {
        if let Err(e) = crate::store::write(path, &text) {
            crate::log::error(format_args!("couldn't take the keys out of {}: {e}", path.display()));
        }
    }
}

/// Takes every key the vault holds out of the file at `path`, which may not even parse: a
/// config.json that was set aside.
pub fn blank_keys(path: &Path) {
    let Ok(Some(text)) = crate::store::read_text(path) else { return };
    let mut blank = text.clone();
    for (_, key) in cred::list(PREFIX).unwrap_or_default() {
        // Only where a key goes: one like "ollama" is a name elsewhere in there.
        for field in ["apiKey", "exaKey"] {
            let entry = |key: &str| format!(r#""{field}": "{key}""#);
            blank = blank.replace(&entry(key.trim()), &entry(""));
        }
    }
    if blank != text {
        // A failure is logged there, and the next start tries again.
        let _ = crate::store::write(path, &blank);
    }
}

/// Takes `ai.exaKey` and every `ai.profiles.*.apiKey` that `held` says is kept elsewhere
/// (called with "exa" or the provider's id, and the key) out of a config. Gives back
/// whether any went.
fn strip(cfg: &mut Value, held: impl Fn(&str, &str) -> bool) -> bool {
    let Some(ai) = cfg.get_mut("ai").and_then(Value::as_object_mut) else { return false };
    let take = |obj: &mut serde_json::Map<String, Value>, field: &str, which: &str| {
        let gone = obj.get(field).is_some_and(|v| held(which, v.as_str().unwrap_or_default()));
        gone && obj.remove(field).is_some()
    };
    let mut any = take(ai, "exaKey", "exa");
    if let Some(profiles) = ai.get_mut("profiles").and_then(Value::as_object_mut) {
        for (id, p) in profiles.iter_mut() {
            if let Some(p) = p.as_object_mut() {
                any |= take(p, "apiKey", id);
            }
        }
    }
    any
}

/// Moves the key of provider `from` to provider `to` (the settings page turning a
/// template's settings into a provider of the user's own). Gives back whether `ai` changed.
pub fn rename(ai: &mut AiConfig, from: &str, to: &str) -> Result<bool, String> {
    let _vault = VAULT.locked();
    if let Some(key) = cred::read(&target(from))? {
        store(to, &key)?;
        cred::delete(&target(from))?;
    }
    if let Some(base) = bound(from) {
        bind(to, &base);
        unbind(from);
    }
    let key = plain_mut(ai, from).map(std::mem::take).unwrap_or_default();
    if key.is_empty() {
        return Ok(false);
    }
    ai.profiles.entry(to.to_owned()).or_default().api_key = key;
    Ok(true)
}

/// Reads where the keys may go, from `dir`. A build before this one tied a key that
/// used its provider's built-in address to that address itself; `builtin(which,
/// address)` tells such an address, and it becomes "" as `bind` now has it.
pub fn load_bindings(dir: &Path, builtin: impl Fn(&str, &str) -> bool) {
    let path = dir.join("key-urls.json");
    let mut map: Map<String, Value> = crate::store::load(&path);
    let old = rewrite_builtin(&mut map, builtin);
    *BOUND.locked() = Some((path, map));
    if old {
        change_bindings(|_| ());
    }
}

/// Puts "" for each address `builtin` tells; whether there was any.
fn rewrite_builtin(map: &mut Map<String, Value>, builtin: impl Fn(&str, &str) -> bool) -> bool {
    let mut any = false;
    for (which, address) in map.iter_mut() {
        if address.as_str().is_some_and(|a| !a.is_empty() && builtin(which, a)) {
            *address = json!("");
            any = true;
        }
    }
    any
}

/// The address `which`'s key was saved for, if it is known.
pub fn bound(which: &str) -> Option<String> {
    let bound = BOUND.locked();
    bound.as_ref()?.1.get(which)?.as_str().map(str::to_owned)
}

/// Lets `which`'s key go to `base` (and nowhere else) from now on; "" is the provider's
/// built-in address.
pub fn bind(which: &str, base: &str) {
    change_bindings(|m| {
        m.insert(which.to_owned(), json!(same_base_form(base)));
    });
}

pub fn unbind(which: &str) {
    change_bindings(|m| {
        m.remove(which);
    });
}

fn change_bindings(f: impl FnOnce(&mut Map<String, Value>)) {
    let mut bound = BOUND.locked();
    let Some((path, map)) = bound.as_mut() else { return };
    f(map);
    if let Ok(text) = serde_json::to_string_pretty(map) {
        // A failure is logged there; the bindings in memory still hold.
        let _ = crate::store::write(path, &text);
    }
}

/// At start: keys saved before keys had an address get the one their provider has
/// now (`ai::key_address`), before anything can change it. A key whose provider has no
/// address, or isn't in the config at all, stays unbound and isn't sent until it's typed
/// in again. Nor do keys whose address was lost with a file that didn't parse: their
/// provider's may have changed since.
pub fn bind_unbound(ai: &AiConfig, address_of: impl Fn(&str) -> Option<String>) {
    if BOUND.locked().as_ref().is_some_and(|(path, _)| !crate::store::set_aside(path).is_empty()) {
        return;
    }
    let vault = cred::list(PREFIX).unwrap_or_default().into_iter().map(|(which, _)| which);
    let plain = ai.profiles.iter().filter(|(_, p)| !p.api_key.trim().is_empty()).map(|(id, _)| id.clone());
    for which in vault.chain(plain) {
        if which != EXA && bound(&which).is_none() {
            if let Some(address) = address_of(&which) {
                bind(&which, &address);
            }
        }
    }
}

/// An address as compared: no surrounding spaces or trailing slashes, any case.
fn same_base_form(base: &str) -> String {
    base.trim().trim_end_matches('/').to_ascii_lowercase()
}

/// Whether a key saved for `bound` may go to `base`.
pub fn may_go(bound: &str, base: &str) -> bool {
    same_base_form(bound) == same_base_form(base)
}

/// Gives `ai`, as the settings page sent it (without keys), the keys config.json holds
/// in `from` for the providers it still has.
pub fn keep(ai: &mut AiConfig, from: &AiConfig) {
    for (id, p) in ai.profiles.iter_mut() {
        p.api_key = from.profiles.get(id).map(|o| o.api_key.clone()).unwrap_or_default();
    }
    ai.exa_key = from.exa_key.clone();
}

/// The config without any key in it, for the front end.
pub fn hide(mut cfg: Config) -> Config {
    for p in cfg.ai.profiles.values_mut() {
        p.api_key.clear();
    }
    cfg.ai.exa_key.clear();
    cfg
}

/// The last four characters of a key long enough not to give much away by them.
fn tail(key: &str) -> String {
    let chars: Vec<char> = key.trim().chars().collect();
    if chars.len() < 12 {
        return String::new();
    }
    chars[chars.len() - 4..].iter().collect()
}

/// The keys there are, for the settings page: `{ keys: { <which>: { tail, plain } },
/// trouble }`, where `plain` marks a key config.json still holds because the vault
/// turned it down, and `trouble` says why.
pub fn status(ai: &AiConfig) -> Value {
    let mut keys = Map::new();
    let mut trouble = TROUBLE.locked().clone();
    match cred::list(PREFIX) {
        Ok(list) => {
            for (which, key) in list {
                keys.insert(which, json!({ "tail": tail(&key), "plain": false }));
            }
        }
        Err(e) => trouble = Some(e),
    }
    let plains = ai.profiles.iter().map(|(id, p)| (id.as_str(), &p.api_key));
    for (which, key) in plains.chain([(EXA, &ai.exa_key)]) {
        if !key.trim().is_empty() {
            keys.insert(which.to_owned(), json!({ "tail": tail(key), "plain": true }));
        }
    }
    json!({ "keys": keys, "trouble": trouble })
}

/// The Win32 credential calls. A key goes in as UTF-16, as cmdkey writes one.
#[cfg(windows)]
mod cred {
    use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_MAX_CREDENTIAL_BLOB_SIZE,
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// The last error, worded for the settings page: "拒绝访问，错误码 5".
    fn last_error() -> String {
        let e = std::io::Error::last_os_error();
        let text = e.to_string();
        let text = text.split(" (os error").next().unwrap_or_default().trim().trim_end_matches(['。', '.']);
        format!("{text}，错误码 {}", e.raw_os_error().unwrap_or_default())
    }

    /// The last error, unless it is that there is no such credential.
    fn failed() -> Option<String> {
        (std::io::Error::last_os_error().raw_os_error() != Some(ERROR_NOT_FOUND as i32)).then(last_error)
    }

    unsafe fn secret(c: &CREDENTIALW) -> String {
        if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
            return String::new();
        }
        let blob = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
        let units: Vec<u16> = blob.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
        String::from_utf16_lossy(&units)
    }

    unsafe fn text(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let len = (0..).take_while(|&i| *p.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }

    pub fn read(target: &str) -> Result<Option<String>, String> {
        let name = wide(target);
        let mut c: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut c) == 0 {
                return failed().map_or(Ok(None), Err);
            }
            let s = secret(&*c);
            CredFree(c.cast());
            Ok(Some(s))
        }
    }

    pub fn write(target: &str, secret: &str) -> Result<(), String> {
        let mut blob: Vec<u8> = secret.encode_utf16().flat_map(u16::to_le_bytes).collect();
        if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return Err("密钥太长了".into());
        }
        let (mut name, mut user) = (wide(target), wide("clawd-pet"));
        let c = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            UserName: user.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        if unsafe { CredWriteW(&c, 0) } == 0 {
            return Err(last_error());
        }
        Ok(())
    }

    /// Deleting one there isn't counts as done.
    pub fn delete(target: &str) -> Result<(), String> {
        let name = wide(target);
        if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
            return failed().map_or(Ok(()), Err);
        }
        Ok(())
    }

    /// Every generic credential under `prefix`: (the rest of its target, its secret).
    pub fn list(prefix: &str) -> Result<Vec<(String, String)>, String> {
        let filter = wide(&format!("{prefix}*"));
        let (mut n, mut all): (u32, *mut *mut CREDENTIALW) = (0, std::ptr::null_mut());
        unsafe {
            if CredEnumerateW(filter.as_ptr(), 0, &mut n, &mut all) == 0 {
                return failed().map_or(Ok(Vec::new()), Err);
            }
            let list = std::slice::from_raw_parts(all, n as usize)
                .iter()
                .map(|&c| &*c)
                .filter(|c| c.Type == CRED_TYPE_GENERIC)
                .filter_map(|c| Some((text(c.TargetName).strip_prefix(prefix)?.to_owned(), secret(c))))
                .collect();
            CredFree(all.cast());
            Ok(list)
        }
    }
}

#[cfg(not(windows))]
mod cred {
    const NONE: &str = "只有 Windows 上有凭据管理器";

    pub fn read(_: &str) -> Result<Option<String>, String> {
        Err(NONE.into())
    }

    pub fn write(_: &str, _: &str) -> Result<(), String> {
        Err(NONE.into())
    }

    pub fn delete(_: &str) -> Result<(), String> {
        Err(NONE.into())
    }

    pub fn list(_: &str) -> Result<Vec<(String, String)>, String> {
        Err(NONE.into())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::config::AiProfile;

    /// The tests that use the real vault run one after another: it is one store for the
    /// whole machine, and on the Windows runner a key written while another test wrote,
    /// read and deleted its own sometimes read back as missing.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// A provider id of the test's own, so that tests running side by side don't meet.
    fn which(name: &str) -> String {
        format!("test-{}-{name}", std::process::id())
    }

    /// Deletes the test's credentials when the test ends, failed or not.
    struct Cleanup<'a>(&'a [&'a str]);

    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            for n in self.0 {
                let _ = cred::delete(&target(n));
            }
        }
    }

    #[test]
    fn round_trip() {
        let _serial = SERIAL.locked();
        let w = which("round");
        let _cleanup = Cleanup(&[&w]);
        assert_eq!(cred::read(&target(&w)), Ok(None));
        cred::write(&target(&w), "sk-ünï-密钥-0123").unwrap();
        assert_eq!(cred::read(&target(&w)).unwrap().as_deref(), Some("sk-ünï-密钥-0123"));
        assert!(cred::list(PREFIX).unwrap().iter().any(|(t, k)| *t == w && k == "sk-ünï-密钥-0123"));
        cred::delete(&target(&w)).unwrap();
        assert_eq!(cred::read(&target(&w)), Ok(None));
        // Deleting one there isn't is no failure.
        cred::delete(&target(&w)).unwrap();
        assert!(cred::write(&target(&w), &"k".repeat(2000)).is_err());
    }

    #[test]
    fn migrates_and_strips() {
        let _serial = SERIAL.locked();
        let w = which("migrate");
        let _cleanup = Cleanup(&[&w]);
        let mut ai = AiConfig::default();
        ai.profiles.insert(w.clone(), AiProfile { api_key: " sk-abcdefghijklmnop ".into(), model: "m".into(), ..Default::default() });
        ai.profiles.insert(which("empty"), AiProfile::default());
        assert!(migrate(&mut ai));
        assert_eq!(ai.profiles[&w].api_key, "");
        assert_eq!(ai.profiles[&w].model, "m");
        assert_eq!(key("", &w), "sk-abcdefghijklmnop");
        // A key config.json holds goes first.
        assert_eq!(key("sk-plain", &w), "sk-plain");
        assert!(!migrate(&mut ai));
        // Nor does one set aside as it didn't parse keep it.
        let bad = std::env::temp_dir().join(format!("{w}.json.bad"));
        std::fs::write(&bad, r#"{ "apiKey": "sk-abcdefghijklmnop", "model": "sk-abcdefghijklmnop", "size": "#).unwrap();
        blank_keys(&bad);
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), r#"{ "apiKey": "", "model": "sk-abcdefghijklmnop", "size": "#);
        std::fs::remove_file(bad).unwrap();
        let s = status(&ai);
        assert_eq!(s["keys"][&w], json!({ "tail": "mnop", "plain": false }));
    }

    #[test]
    fn sets_renames_and_removes() {
        let _serial = SERIAL.locked();
        let (a, b) = (which("from"), which("to"));
        let _cleanup = Cleanup(&[&a, &b]);
        let mut ai = AiConfig::default();
        ai.profiles.insert(a.clone(), AiProfile { api_key: "sk-old".into(), ..Default::default() });
        // Setting a key takes the plain one out.
        let (changed, done) = set(&mut ai, &a, "sk-new-key-1234");
        assert!(changed && done.is_ok());
        assert_eq!(ai.profiles[&a].api_key, "");
        assert!(!rename(&mut ai, &a, &b).unwrap());
        assert_eq!(key("", &a), "");
        assert_eq!(key("", &b), "sk-new-key-1234");
        // A plain key moves along too.
        ai.profiles.get_mut(&a).unwrap().api_key = "sk-plain".into();
        assert!(rename(&mut ai, &a, &b).unwrap());
        assert_eq!(ai.profiles[&b].api_key, "sk-plain");
        let (changed, done) = set(&mut ai, &b, "");
        assert!(changed && done.is_ok());
        assert_eq!(key("", &b), "");
        assert_eq!(ai.profiles[&b].api_key, "");
    }

    #[test]
    fn hides_and_keeps() {
        let mut cfg = Config::default();
        cfg.ai.profiles.insert("deepseek".into(), AiProfile { api_key: "sk-secret".into(), ..Default::default() });
        cfg.ai.exa_key = "exa-secret".into();
        let shown = hide(cfg.clone());
        let text = serde_json::to_string(&shown).unwrap();
        assert!(!text.contains("secret") && !text.contains("apiKey") && !text.contains("exaKey"));
        let mut back = shown.ai.clone();
        keep(&mut back, &cfg.ai);
        assert_eq!(back.profiles["deepseek"].api_key, "sk-secret");
        assert_eq!(back.exa_key, "exa-secret");
        assert_eq!(tail("short"), "");
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;

    #[test]
    fn a_key_goes_only_where_it_was_saved_for() {
        assert!(may_go("https://api.openai.com/v1", "https://API.openai.com/v1/ "));
        assert!(may_go("https://api.openai.com/v1/", "https://api.openai.com/v1"));
        assert!(!may_go("https://api.openai.com/v1", "http://api.openai.com/v1"));
        assert!(!may_go("https://api.openai.com/v1", "https://api.openai.com.evil.example/v1"));
    }

    #[test]
    fn old_bindings_to_built_in_addresses_become_empty() {
        let builtin = |which: &str, address: &str| which == "a" && may_go(address, "https://a.example/v1");
        let mut map = json!({ "a": "https://a.example/v1", "b": "https://a.example/v1", "c": "" }).as_object().unwrap().clone();
        assert!(rewrite_builtin(&mut map, builtin));
        assert_eq!(Value::Object(map.clone()), json!({ "a": "", "b": "https://a.example/v1", "c": "" }));
        assert!(!rewrite_builtin(&mut map, builtin));
    }

    #[test]
    fn strips_keys_from_an_old_config() {
        let all = |_: &str, _: &str| true;
        let mut cfg = json!({ "ai": { "exaKey": "e", "profiles": { "a": { "apiKey": "k", "model": "m" }, "b": {} } }, "size": 1 });
        assert!(strip(&mut cfg, all));
        assert_eq!(cfg, json!({ "ai": { "profiles": { "a": { "model": "m" }, "b": {} } }, "size": 1 }));
        assert!(!strip(&mut cfg, all));
        assert!(!strip(&mut json!({ "size": 1 }), all));
    }

    #[test]
    fn keeps_a_key_the_vault_does_not_hold() {
        let held = |which: &str, key: &str| (which, key) == ("a", "k");
        let mut cfg = json!({ "ai": { "exaKey": "e", "profiles": { "a": { "apiKey": "k" }, "b": { "apiKey": "new" } } } });
        assert!(strip(&mut cfg, held));
        assert_eq!(cfg, json!({ "ai": { "exaKey": "e", "profiles": { "a": {}, "b": { "apiKey": "new" } } } }));
    }
}
