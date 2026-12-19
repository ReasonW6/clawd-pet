//! How many tokens the chat's providers counted this month, and how many of them were cached,
//! for the settings page: `~/.clawd-pet/usage.json`. Also by what each request was for
//! (`Kind`), to tell where the cache helps and where it doesn't.

use crate::lock::Locked;
use crate::store;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// What a request was for.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Kind {
    /// A chat's first request: new to the provider but for what earlier chats began with.
    First,
    /// Any later request of a chat: another message, or another round after tools.
    Chat,
    /// Memory's own: going over a chat, putting what it remembers in order.
    Memory,
    /// The rest: a chat put shorter, the settings page's test.
    #[default]
    Other,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Kind::First => "first",
            Kind::Chat => "chat",
            Kind::Memory => "memory",
            Kind::Other => "other",
        }
    }
}

/// What was sent for one kind of request, and of that what the provider had cached.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    sent: u64,
    cached: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Month {
    /// "YYYY-MM", on the user's clock.
    month: String,
    /// What was sent, of that what the provider had cached, and what came back.
    sent: u64,
    cached: u64,
    back: u64,
    /// `sent` and `cached` by `Kind`: only since this was kept, so they may add up to less.
    kinds: BTreeMap<String, Part>,
}

static MONTH: Mutex<Option<(PathBuf, Month)>> = Mutex::new(None);
/// Writes usage.json out of `MONTH`'s lock.
static SAVER: store::Saver = store::Saver::new();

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
    /// Adds what a provider says a `kind` of request took, in OpenAI's or Anthropic's words. A
    /// gateway may give both: OpenAI's then, where what was sent includes what was cached.
    fn add(&mut self, kind: Kind, usage: &Value) {
        let n = |v: &Value| v.as_u64().unwrap_or(0);
        let (sent, cached) = if usage["prompt_tokens"].is_u64() {
            // DeepSeek's own name for it, the usual one, and Kimi's older one.
            let cached = [&usage["prompt_cache_hit_tokens"], &usage["prompt_tokens_details"]["cached_tokens"], &usage["cached_tokens"]];
            (n(&usage["prompt_tokens"]), cached.into_iter().map(n).max().unwrap_or(0))
        } else {
            // Anthropic counts what was cached apart from the rest.
            let read = n(&usage["cache_read_input_tokens"]);
            (n(&usage["input_tokens"]) + read + n(&usage["cache_creation_input_tokens"]), read)
        };
        self.sent += sent;
        self.cached += cached;
        let part = self.kinds.entry(kind.key().to_owned()).or_default();
        part.sent += sent;
        part.cached += cached;
        self.back += if usage["completion_tokens"].is_u64() { n(&usage["completion_tokens"]) } else { n(&usage["output_tokens"]) };
    }
}

pub fn add(kind: Kind, usage: &Value) {
    if !usage.is_object() {
        return;
    }
    let job = {
        let mut kept = MONTH.locked();
        let Some((path, month)) = kept.as_mut() else { return };
        let now = this_month();
        if month.month != now {
            *month = Month { month: now, ..Default::default() };
        }
        month.add(kind, usage);
        serde_json::to_string(month).ok().map(|text| (path.clone(), SAVER.number(), text))
    };
    // Out of the lock: the settings page's `ai_usage` reads it. Not written, it goes along
    // with the next (logged in `store::write`).
    if let Some((path, n, text)) = job {
        SAVER.write(n, &path, &text, || {});
    }
}

/// As the pet quits: a write under way is waited for.
pub fn settle() {
    SAVER.settle();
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
            m.add(Kind::Other, &v);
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

    #[test]
    fn each_kind_of_request_is_counted_apart() {
        let mut m = Month::default();
        m.add(Kind::First, &json!({ "prompt_tokens": 100, "prompt_cache_hit_tokens": 20 }));
        m.add(Kind::Chat, &json!({ "prompt_tokens": 200, "prompt_cache_hit_tokens": 180 }));
        m.add(Kind::Chat, &json!({ "prompt_tokens": 100, "prompt_cache_hit_tokens": 90 }));
        assert_eq!((m.sent, m.cached), (400, 290));
        let part = |k: &str| m.kinds.get(k).map(|p| (p.sent, p.cached));
        assert_eq!((part("first"), part("chat"), part("memory")), (Some((100, 20)), Some((300, 270)), None));
        // Kept from before there were kinds: what was there stays, the kinds start empty.
        let old: Month = serde_json::from_str(r#"{"month":"2026-12","sent":5,"cached":1,"back":2}"#).unwrap();
        assert_eq!((old.sent, old.kinds.len()), (5, 0));
    }
}
