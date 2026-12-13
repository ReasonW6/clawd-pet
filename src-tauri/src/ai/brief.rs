//! The note that goes after each of the user's messages: what time it is, and whether the link
//! in it may be opened. Kept with the message from then on (`Turn::tail`), so that what the
//! provider has cached of the chat stays good.

use super::prompts::part;
use crate::config::AiConfig;

/// What goes after the user's latest message. `clock`: the time, when it is worth saying again;
/// `links`: the model may open the link the user just sent.
pub fn reminder(ai: &AiConfig, clock: &str, links: bool) -> String {
    let mut parts = Vec::new();
    if !clock.is_empty() {
        parts.push(format!("现在 {clock}"));
    }
    if links {
        parts.push(links_note(ai));
    }
    parts.retain(|s| !s.is_empty());
    if parts.is_empty() {
        String::new()
    } else {
        format!("（{}）", parts.join("；"))
    }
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
        assert_eq!(reminder(&ai, "", false), "");
        assert_eq!(reminder(&ai, "18:05", false), "（现在 18:05）");
        // The link it may open this turn, with this turn.
        assert_eq!(reminder(&ai, "", true), "（这条消息里的链接可以打开看）");
        // Taken out again when the provider turns the search down, wherever it stands.
        assert_eq!(without_links(&ai, &reminder(&ai, "", true)), "");
        assert_eq!(without_links(&ai, &reminder(&ai, "9:00", true)), "（现在 9:00）");
        assert_eq!(without_links(&ai, "（现在 9:00）"), "（现在 9:00）");
    }
}
