//! What the chat is told of the notes, and reads of them.

use super::events::{describe, known};
use super::notes::{about, dated, Open};
use super::parse::note_path;
use super::{cfg, on, with, FORGETS, OPEN};
use crate::ai;
use crate::lock::Locked;
use std::sync::atomic::Ordering;

// ---------------------------------------------------------------- the chat

/// What a chat is told of memory: what it remembers (with the rest of what stays the same from
/// one chat to the next), how long they have known each other, and the day so far (with what
/// is the chat's own; ai/prompts.rs puts them where they go).
#[derive(Clone, Default)]
pub struct ForChat {
    /// The notes, or a list of them where they are many (`Store::told`); empty with memory off.
    pub notes: String,
    /// There is more to them than that, to read with `memory_read`.
    pub more: bool,
    /// All of them in full, for a model without tools.
    pub whole: String,
    /// Which day of knowing each other it is, and which chat this is.
    pub known: Option<(i64, u32)>,
    /// What happened today, in words; empty for nothing yet.
    pub today: String,
}

/// What chat number `chat` is told of memory, all as it was when the chat started: changes in
/// the settings meanwhile go to the next chat. Nothing with memory off, or with the part of
/// the prompt about it emptied.
pub fn for_chat(chat: u64, day: &str) -> ForChat {
    let cfg = cfg();
    // Emptied (blank counts) is memory left out of the chat.
    if !on(&cfg) || ai::part(&cfg.ai.prompts, "memory").trim().is_empty() {
        return ForChat::default();
    }
    let mut open = OPEN.locked();
    if open.chat != chat {
        *open = Open { chat, told: None, since: FORGETS.load(Ordering::SeqCst) };
    }
    open.told
        .get_or_insert_with(|| {
            with(|s| {
                let st = &s.state;
                // The chat that is starting is counted already: it isn't something that happened
                // today.
                let mut today = st.pending.get(day).cloned().unwrap_or_default();
                today.chats = today.chats.saturating_sub(1);
                let (notes, more) = s.told(false);
                let known = Some((known(&st.bond, day), st.bond.chats.max(1)));
                ForChat { notes, more, whole: s.told(true).0, known, today: describe(&today) }
            })
            .unwrap_or_default()
        })
        .clone()
}

/// The notes called `names`, in full, with what was so before: what the chat's
/// `memory_read` gives back.
pub fn read(names: &[&str]) -> String {
    if !on(&cfg()) {
        return "记忆已经关掉了".into();
    }
    let all = with(|s| {
        let read: Vec<String> = names
            .iter()
            .map(|name| {
                let path = note_path(name).unwrap_or_else(|| name.trim().to_owned());
                match s.note(&path) {
                    Some(n) if n.before.is_empty() => format!("== {}{}\n{}", n.path, about(n), dated(&n.lines)),
                    Some(n) => format!("== {}{}\n{}\n以前：\n{}", n.path, about(n), dated(&n.lines), dated(&n.before)),
                    None => {
                        let have: Vec<&str> = s.state.notes.iter().map(|n| n.path.as_str()).collect();
                        format!("== {name}\n没有这条笔记。有的是：{}", if have.is_empty() { "（还没有）".into() } else { have.join("、") })
                    }
                }
            })
            .collect();
        read.join("\n\n")
    });
    all.unwrap_or_else(|| "现在读不了记忆".into())
}
