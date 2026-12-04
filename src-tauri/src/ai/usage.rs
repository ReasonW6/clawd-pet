//! How many tokens the chat's providers counted this month, and how many of them were cached,
//! for the settings page: `~/.clawd-pet/usage.json`.

use crate::lock::Locked;
use crate::store;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Month {
    /// "YYYY-MM", on the user's clock.
    month: String,
    /// What was sent, of that what the provider had cached, and what came back.
    sent: u64,
    cached: u64,
    back: u64,
}

static MONTH: Mutex<Option<(PathBuf, Month)>> = Mutex::new(None);

pub fn load(path: PathBuf) {
    let month = store::load(&path);
    *MONTH.locked() = Some((path, month));
}

/// "YYYY-MM" on the user's clock: a month starts when theirs does, not when UTC's does.
#[cfg(windows)]
fn this_month() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: GetLocalTime only fills in the struct it is given.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}", t.wYear, t.wMonth)
}

#[cfg(not(windows))]
fn this_month() -> String {
    crate::log::stamp(std::time::SystemTime::now())[..7].to_owned()
}

impl Month {
    /// Adds what a provider says a request took, in OpenAI's or Anthropic's words. A gateway
    /// may give both: OpenAI's then, where what was sent includes what was cached.
    fn add(&mut self, usage: &Value) {
        let n = |v: &Value| v.as_u64().unwrap_or(0);
        if usage["prompt_tokens"].is_u64() {
            self.sent += n(&usage["prompt_tokens"]);
            // DeepSeek's own name for it, the usual one, and Kimi's older one.
            self.cached += [&usage["prompt_cache_hit_tokens"], &usage["prompt_tokens_details"]["cached_tokens"], &usage["cached_tokens"]]
                .into_iter()
                .map(n)
                .max()
                .unwrap_or(0);
        } else {
            // Anthropic counts what was cached apart from the rest.
            let read = n(&usage["cache_read_input_tokens"]);
            self.sent += n(&usage["input_tokens"]) + read + n(&usage["cache_creation_input_tokens"]);
            self.cached += read;
        }
        self.back += if usage["completion_tokens"].is_u64() { n(&usage["completion_tokens"]) } else { n(&usage["output_tokens"]) };
    }
}

pub fn add(usage: &Value) {
    if !usage.is_object() {
        return;
    }
    let mut kept = MONTH.locked();
    let Some((path, month)) = kept.as_mut() else { return };
    let now = this_month();
    if month.month != now {
        *month = Month { month: now, ..Default::default() };
    }
    month.add(usage);
    if let Ok(text) = serde_json::to_string(month) {
        // Not written, it goes along with the next.
        let _ = store::write(path, &text);
    }
}

/// This month so far.
pub fn this() -> Month {
    let kept = MONTH.locked().as_ref().map(|m| m.1.clone());
    kept.filter(|m| m.month == this_month()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_provider_counts_in_its_own_words() {
        let of = |v: Value| {
            let mut m = Month::default();
            m.add(&v);
            (m.sent, m.cached, m.back)
        };
        let deepseek = json!({ "prompt_tokens": 100, "completion_tokens": 7, "prompt_cache_hit_tokens": 64, "prompt_tokens_details": { "cached_tokens": 64 } });
        assert_eq!(of(deepseek), (100, 64, 7));
        assert_eq!(of(json!({ "prompt_tokens": 100, "completion_tokens": 7, "prompt_tokens_details": null })), (100, 0, 7));
        assert_eq!(
            of(json!({ "input_tokens": 10, "cache_read_input_tokens": 80, "cache_creation_input_tokens": 5, "output_tokens": 7 })),
            (95, 80, 7)
        );
        // Kimi's older place for it.
        assert_eq!(of(json!({ "prompt_tokens": 100, "completion_tokens": 7, "cached_tokens": 40 })), (100, 40, 7));
        // A gateway that gives both counts once.
        let both = json!({ "prompt_tokens": 100, "input_tokens": 100, "completion_tokens": 7, "output_tokens": 7, "prompt_tokens_details": { "cached_tokens": 30 } });
        assert_eq!(of(both), (100, 30, 7));
    }
}
