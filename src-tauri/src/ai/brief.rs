//! The reminder that goes after each of the user's messages: how short to be, in which
//! persona, and what time it is. Picked by the user's own words, without asking a model, and
//! kept with the message from then on (`Turn::tail`), so that what the provider has cached
//! of the chat stays good.

use super::prompts::{fill, part, persona_name};
use super::Turn;
use crate::config::AiConfig;

/// What the user is after.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Want {
    /// Just talking.
    Talk,
    /// An answer, or a command.
    Answer,
    /// A long text: nothing about its length.
    Long,
}

/// A message this long has a text in it to work on.
const PASTED: usize = 300;

fn want(text: &str) -> Want {
    const LONG: &str = "详细|展开|具体说|细说|翻译|写一|写个|写篇|写份|写段|写首|帮我写|总结|润色|改写|列出|列一|讲讲|讲个|讲一|in detail|translate|summarize";
    const ANSWER: &str = "?|？|怎么|什么|为啥|哪|多少|几点|吗|命令|代码|脚本|正则|查一下|搜一下|帮我|how |what |why ";
    let text = text.to_lowercase();
    let has = |words: &str| words.split('|').any(|w| text.contains(w));
    if text.chars().count() > PASTED || has(LONG) {
        Want::Long
    } else if has(ANSWER) {
        Want::Answer
    } else {
        Want::Talk
    }
}

/// What goes after the last message of `chat`. `clock`: the time, when it is worth saying
/// again; `missed`: what the message before gave to remember wasn't noted down.
/// `links`: the model may open the link the user just sent.
pub fn reminder(ai: &AiConfig, chat: &[Turn], clock: &str, missed: bool, links: bool) -> String {
    let Some(asked) = chat.last() else { return String::new() };
    let p = |key| part(&ai.prompts, key).trim();
    let mut parts = Vec::new();
    if !clock.is_empty() {
        parts.push(format!("现在 {clock}"));
    }
    if missed {
        parts.push("用户上一句里该记的，补进 <m>".into());
    }
    if links {
        parts.push(links_note(ai));
    }
    parts.push(match want(&asked.text) {
        Want::Talk => fill(p("hintChat"), &[("{人设}", persona_name(ai))]),
        Want::Answer => p("hintAnswer").to_owned(),
        Want::Long => String::new(),
    });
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

    fn turn(role: &str, text: &str) -> Turn {
        Turn { role: role.into(), text: text.into(), ..Default::default() }
    }

    #[test]
    fn goes_by_what_the_user_says() {
        assert_eq!(want("今天又改 bug 到好晚"), Want::Talk);
        assert_eq!(want("ffmpeg 转 mp4 的命令"), Want::Answer);
        assert_eq!(want("这个报错啥意思？"), Want::Answer);
        assert_eq!(want("详细说说 Rust 的所有权"), Want::Long);
        assert_eq!(want(&"长".repeat(400)), Want::Long);
    }

    #[test]
    fn says_what_is_needed_and_no_more() {
        let ai = AiConfig { persona: "sunny".into(), ..Default::default() };
        let of = |chat: &[Turn], clock: &str, missed| reminder(&ai, chat, clock, missed, false);
        assert_eq!(of(&[turn("user", "下班啦")], "18:05", false), "（现在 18:05；元气的口吻，用户没要长的就像发消息一样短）");
        assert_eq!(of(&[turn("user", "翻译一下：你好")], "", false), "");
        assert_eq!(of(&[turn("user", "晚饭吃什么？")], "", true), "（用户上一句里该记的，补进 <m>；先给答案，说清楚就停）");
        assert_eq!(of(&[], "", false), "");
        // The link it may open this turn, with this turn.
        let link = [turn("user", "看看这个 https://example.com/a 讲啥？")];
        assert_eq!(reminder(&ai, &link, "", false, true), "（对方发来链接，你可以直接打开看；先给答案，说清楚就停）");
        // Taken out again when the provider turns the search down, wherever it stands.
        assert_eq!(without_links(&ai, &reminder(&ai, &link, "", false, true)), reminder(&ai, &link, "", false, false));
        assert_eq!(without_links(&ai, &reminder(&ai, &link, "9:00", false, true)), reminder(&ai, &link, "9:00", false, false));
        let long = [turn("user", "详细讲讲 https://example.com/a")];
        assert_eq!(reminder(&ai, &long, "", false, true), "（对方发来链接，你可以直接打开看）");
        assert_eq!(without_links(&ai, &reminder(&ai, &long, "", false, true)), "");
        assert_eq!(without_links(&ai, "（现在 9:00）"), "（现在 9:00）");
    }
}
