//! The note that goes after each of the user's messages: what time it is, whether the link in
//! it may be opened, and which pages the numbers in the replies so far stand for. Kept with the
//! message from then on (`Turn::tail`), so that what the provider has cached of the chat stays
//! good.

use super::prompts::{fill, inner, part};
use super::Turn;
use crate::config::AiConfig;
use std::collections::BTreeMap;

/// What goes after the user's latest message. `clock`: the time, when it is worth saying again;
/// `links`: the model may open the link the user just sent; `pages`: what it is to be told of
/// pages (`pages_note`).
pub fn reminder(ai: &AiConfig, clock: &str, links: bool, pages: &str) -> String {
    let mut parts = Vec::new();
    if !clock.is_empty() {
        parts.push(format!("现在 {clock}"));
    }
    if links {
        parts.push(links_note(ai));
    }
    parts.retain(|s| !s.is_empty());
    let note = if parts.is_empty() { String::new() } else { format!("（{}）", parts.join("；")) };
    [note.as_str(), pages].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")
}

/// The pages `list` has, a line each, in brackets of their own; nothing for none.
pub fn pages_note(edits: &BTreeMap<String, String>, list: &str) -> String {
    let text = part(edits, "pages").trim();
    if list.is_empty() || text.is_empty() {
        return String::new();
    }
    // The bracket on a line of its own: right after an address it would pass for part of it.
    format!("（{}\n）", fill(text, &[("{网页}", list)]))
}

/// What goes after the word that the chat so far was put shorter (shorten.rs): where the files
/// are that the user gave in it (`files`), and the pages it used, `pages` a line each.
pub fn put_shorter(edits: &BTreeMap<String, String>, files: &[String], pages: &str) -> String {
    let files =
        if files.is_empty() { String::new() } else { format!("（{}\n）", fill(inner("filesGiven"), &[("{文件}", &files.join("\n"))])) };
    [files, pages_note(edits, pages)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")
}

/// The pages that the latest reply in `history` used and no earlier one did, by number: those
/// the user's next message has yet to tell of.
pub fn new_pages(history: &[Turn]) -> Vec<usize> {
    let mut replies = history.iter().rev().filter(|h| h.role == "assistant");
    let Some(latest) = replies.next() else { return Vec::new() };
    let told: Vec<usize> = replies.flat_map(|h| h.pages.iter().copied()).collect();
    latest.pages.iter().copied().filter(|n| !told.contains(n)).collect()
}

/// What the reminder says about opening the link: the prompt's line, made a clause.
fn links_note(ai: &AiConfig) -> String {
    part(&ai.prompts, "links").trim().trim_start_matches(['-', ' ']).trim_end_matches('。').to_owned()
}

/// `tail` without what it says about opening the link: for the turn whose search the
/// provider turned down, so that the model isn't told of a tool it no longer has.
pub fn without_links(ai: &AiConfig, tail: &str) -> String {
    let note = links_note(ai);
    if note.is_empty() || !tail.contains(&note) {
        return tail.to_owned();
    }
    // Whichever side of it the others stand.
    for cut in [format!("{note}；"), format!("；{note}"), format!("（{note}）")] {
        if tail.contains(&cut) {
            return tail.replacen(&cut, "", 1);
        }
    }
    tail.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_needed_and_no_more() {
        let ai = AiConfig::default();
        assert_eq!(reminder(&ai, "", false, ""), "");
        assert_eq!(reminder(&ai, "18:05", false, ""), "（现在 18:05）");
        // The link it may open this turn, with this turn.
        assert_eq!(reminder(&ai, "", true, ""), "（这条消息里的链接可以打开看）");
        // Taken out again when the provider turns the search down, wherever it stands.
        assert_eq!(without_links(&ai, &reminder(&ai, "", true, "")), "");
        assert_eq!(without_links(&ai, &reminder(&ai, "9:00", true, "")), "（现在 9:00）");
        assert_eq!(without_links(&ai, "（现在 9:00）"), "（现在 9:00）");
    }

    #[test]
    fn pages_are_told_of_once_each() {
        let mut ai = AiConfig::default();
        let note = pages_note(&ai.prompts, "[3] 标题 https://a.com/x");
        assert_eq!(note, "（前面的回复用到的网页：\n[3] 标题 https://a.com/x\n）");
        assert_eq!(reminder(&ai, "9:00", false, &note), format!("（现在 9:00）\n{note}"));
        assert_eq!(reminder(&ai, "", false, &note), note);
        assert_eq!(pages_note(&ai.prompts, ""), "");
        // After a chat put shorter, with the files given in it before them.
        let files = ["C:\\a.txt".to_owned(), "C:\\b".to_owned()];
        assert_eq!(
            put_shorter(&ai.prompts, &files, "[3] https://a.com/x"),
            "（前面给过的文件：\nC:\\a.txt\nC:\\b\n）\n（前面的回复用到的网页：\n[3] https://a.com/x\n）"
        );
        assert_eq!(put_shorter(&ai.prompts, &[], ""), "");
        // Emptied by the user, it isn't said.
        ai.prompts.insert("pages".into(), " ".into());
        assert_eq!(pages_note(&ai.prompts, "[3] https://a.com/x"), "");
        // Only those no earlier reply used: the messages since have told of the others.
        let reply = |pages: &[usize]| Turn { role: "assistant".into(), pages: pages.to_vec(), ..Default::default() };
        let asked = || Turn { role: "user".into(), ..Default::default() };
        assert!(new_pages(&[asked()]).is_empty());
        assert_eq!(new_pages(&[asked(), reply(&[1, 4]), asked()]), [1, 4]);
        assert_eq!(new_pages(&[asked(), reply(&[1, 4]), asked(), reply(&[4, 2]), asked()]), [2]);
        assert!(new_pages(&[asked(), reply(&[1]), asked(), reply(&[]), asked()]).is_empty());
    }
}
