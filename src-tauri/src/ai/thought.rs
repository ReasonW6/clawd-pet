//! What a model thought before each of its replies, for the ones that want that back with the
//! reply in every request from then on: DeepSeek turns down (400) a request with tools in it
//! whose earlier replies come without. Kept in memory only, by what the reply said; the page,
//! which has the chat, never gets any of it.

use super::providers::Wire;
use super::target::Target;
use super::{knows, remember};
use crate::lock::Locked;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

/// The name it goes by in a message.
pub const FIELD: &str = "reasoning_content";

/// Models that gave their thinking by that name, as "address model".
static GIVES: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

struct Thought {
    /// Whose it is, as "address model": another gets nothing of it.
    model: String,
    said: String,
    thinking: String,
}

/// By the number of the chat, the latest few: one that is over is gone over once more
/// (memory.rs).
static THOUGHTS: Mutex<BTreeMap<u64, Vec<Thought>>> = Mutex::new(BTreeMap::new());

/// Whether `t` wants its thinking back: DeepSeek's models, at its own address or at another that
/// gave it by the same name. Others may turn down a field they don't know.
fn wanted(t: &Target) -> bool {
    let own =
        || reqwest::Url::parse(&t.base).is_ok_and(|u| u.host_str().is_some_and(|h| h == "deepseek.com" || h.ends_with(".deepseek.com")));
    t.wire == Wire::OpenAi && (own() || (t.model.to_ascii_lowercase().contains("deepseek") && knows(&GIVES, &t.key())))
}

/// `t` gave its thinking as `FIELD`.
pub fn given(t: &Target) {
    remember(&GIVES, t.key());
}

/// Keeps what `t` thought before it said `said` in `chat`, if that is wanted back. Not for a
/// reply that said nothing: no reply is known by that, and one stopped before it said anything
/// would get it.
pub fn keep(t: &Target, chat: u64, said: &str, thinking: Option<&str>) {
    let said = said.trim();
    let Some(thinking) = thinking.filter(|s| !s.is_empty() && !said.is_empty() && wanted(t)) else { return };
    let mut all = THOUGHTS.locked();
    let (model, said) = (t.key(), said.to_owned());
    let of = all.entry(chat).or_default();
    of.retain(|x| x.said != said);
    of.push(Thought { model, said, thinking: thinking.to_owned() });
    while all.len() > 4 {
        all.pop_first();
    }
}

/// What `t` thought before it said `said` in `chat`, if it wants that back and it is kept.
pub fn of(t: &Target, chat: u64, said: &str) -> Option<String> {
    let said = said.trim();
    if said.is_empty() || !wanted(t) {
        return None;
    }
    let (all, model) = (THOUGHTS.locked(), t.key());
    all.get(&chat)?.iter().find(|x| x.model == model && x.said == said).map(|x| x.thinking.clone())
}

/// Every reply in `msgs` is to have the field, for a model that wants it: an empty one where
/// there was no thinking, or none is kept (another model's reply, one that broke off).
pub fn fill_in(t: &Target, msgs: &mut [Value]) {
    if !wanted(t) {
        return;
    }
    for m in msgs.iter_mut().filter(|m| m["role"] == "assistant") {
        if m.get(FIELD).is_none() {
            m[FIELD] = "".into();
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::super::tests::{answer, at, body, http, turn_alone, turns, windowless, ONE_AT_A_TIME};
    use super::super::Turn;
    use super::*;
    use crate::config::AiConfig;
    use serde_json::json;

    /// Thinks "想…" of the last thing the user said and answers it; turns the chat down
    /// where an earlier reply comes without the field (`strict`), or with it.
    fn thinker(strict: bool) -> impl Fn(&str) -> String + Send + 'static {
        move |got| {
            let asked = body(got);
            let msgs = asked["messages"].as_array().unwrap();
            if msgs.iter().any(|m| m["role"] == "assistant" && m.get(FIELD).is_some() != strict) {
                let error = "The `reasoning_content` in the thinking mode must be passed back to the API.";
                return http("400 Bad Request", &json!({ "error": { "message": error } }).to_string());
            }
            let last = msgs.last().unwrap()["content"].as_str().unwrap();
            let delta = json!({ "choices": [{ "delta": { FIELD: format!("想{last}"), "content": format!("答{last}") } }] });
            http("200 OK", &format!("data: {delta}\n\ndata: [DONE]\n\n"))
        }
    }

    fn model(port: u16, name: &str) -> AiConfig {
        let mut ai = AiConfig { retries: 0, ..at(port, "") };
        ai.profiles.get_mut("test-local").unwrap().model = name.into();
        ai
    }

    #[test]
    fn deepseek_gets_back_what_it_thought() {
        let _alone = ONE_AT_A_TIME.locked();
        let app = windowless();
        let (port, rx) = answer(thinker(true));
        let ai = || model(port, "deepseek-x");
        let mut history = turns(&["一"]);
        let answered = |chat: u64, history: &[Turn]| {
            turn_alone(app.handle(), ai(), chat, history.to_vec(), String::new()).last().unwrap()["kind"] == "done"
        };
        assert!(answered(301, &history));
        for said in ["二", "三"] {
            let last = history.last().unwrap().text.clone();
            history.push(Turn { role: "assistant".into(), text: format!("答{last}"), ..Default::default() });
            history.push(Turn { role: "user".into(), text: said.into(), ..Default::default() });
            assert!(answered(301, &history));
        }
        let asked = body(&rx.try_iter().last().unwrap());
        let thought: Vec<&str> = asked["messages"].as_array().unwrap().iter().filter_map(|m| m[FIELD].as_str()).collect();
        assert_eq!(thought, ["想一", "想二"]);
        // In a chat where none of it is kept (it was another model's, or broke off), the field
        // is there all the same.
        assert!(answered(302, &history));
        let asked = body(&rx.try_iter().last().unwrap());
        assert!(asked["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "assistant").all(|m| m[FIELD] == ""));
    }

    #[test]
    fn a_reply_that_said_nothing_gets_no_thinking() {
        let ai = model(1, "deepseek-said-nothing");
        let t = super::super::target(&ai, &ai.provider, true).unwrap();
        given(&t);
        keep(&t, 304, " ", Some("想了半天"));
        assert_eq!(of(&t, 304, ""), None);
        keep(&t, 304, "答", Some("想"));
        assert_eq!(of(&t, 304, "答").as_deref(), Some("想"));
        assert_eq!(of(&t, 304, ""), None);
    }

    #[test]
    fn others_dont_get_a_field_they_may_not_know() {
        let _alone = ONE_AT_A_TIME.locked();
        let app = windowless();
        let (port, _) = answer(thinker(false));
        let mut history = turns(&["一"]);
        for said in ["二", "三"] {
            let events = turn_alone(app.handle(), model(port, "other-x"), 303, history.clone(), String::new());
            assert_eq!(events.last().unwrap()["kind"], "done");
            let last = history.last().unwrap().text.clone();
            history.push(Turn { role: "assistant".into(), text: format!("答{last}"), ..Default::default() });
            history.push(Turn { role: "user".into(), text: said.into(), ..Default::default() });
        }
    }
}
