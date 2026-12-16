//! A chat too long for the model: the model itself puts it shorter, and it goes on from
//! there.

use super::fail::{clip, too_long, Fail};
use super::prompts::{fill, inner};
use super::target::Target;
use super::usage::Kind;
use super::{ask, brief, exa, files, Turn};
use serde::Serialize;
use serde_json::Value;

/// Only a message longer than this (in characters) is put shorter by itself.
const LONG: usize = 4000;

/// How much of it stays word for word at either end: what the user wants with a long text
/// is said before or after it.
const ENDS: usize = 500;

/// What came before isn't worth putting shorter from this little down.
const LEAST: usize = 1000;

/// The latest turns stay as they are, as much of them as is this part of the chat: what the user
/// just said is mostly about those.
const STAYS: usize = 4;

/// Pages told of with a chat put shorter, at most.
const PAGES: usize = 20;

/// Parts a text may be put shorter in. One that takes more is too much for the model.
const PARTS: usize = 16;

/// Cuts what the tools gave the model this turn (`msgs`) in half, where it is long. Gives
/// back whether anything was.
pub fn halve_results(msgs: &mut [Value]) -> bool {
    let mut halved = false;
    let mut halve = |content: &mut Value| {
        let len = content.as_str().map_or(0, |s| s.chars().count());
        if len > LEAST {
            *content = clip(content.as_str().unwrap_or_default(), len / 2).into();
            halved = true;
        }
    };
    for m in msgs {
        // OpenAI's are messages of their own, Anthropic's blocks in the user's.
        if m["role"] == "tool" {
            halve(&mut m["content"]);
        }
        for block in m["content"].as_array_mut().into_iter().flatten().filter(|b| b["type"] == "tool_result") {
            halve(&mut block["content"]);
        }
    }
    halved
}

/// A chat put shorter, which goes to the page as it is.
#[derive(Serialize)]
pub struct Short {
    pub history: Vec<Turn>,
    /// How many of them, the latest, are the chat's own, the ones before standing for the rest.
    pub kept: usize,
}

/// `chat`, number `of`, put shorter: the one message that is most of it or, without one, what
/// came before its latest turns. None when there is nothing to put shorter.
pub async fn shorten(t: &Target, of: u64, chat: &[Turn]) -> Result<Option<Short>, Fail> {
    let Some((asked, before)) = chat.split_last() else { return Ok(None) };
    let (head, middle, tail) = split(&asked.text);
    let question = format!("{head}{}{tail}", if middle.is_empty() { "" } else { "……" });
    // What a turn says and the words it quotes, which go to the model along with it.
    let lens: Vec<usize> = chat.iter().map(|h| pieces(h).map(|(_, p)| p.chars().count()).sum()).collect();
    let all: usize = lens.iter().sum();
    if let Some((i, quote)) = most(chat, all) {
        let mut chat = chat.to_vec();
        let piece = match quote {
            Some(j) => &mut chat[i].quotes[j],
            None => &mut chat[i].text,
        };
        let (head, middle, tail) = split(piece);
        let short = digest(t, middle, &question).await?;
        *piece = format!("{head}\n（这里原来很长，下面是压缩后的内容：）\n{short}\n（压缩的内容到这里为止）\n{tail}");
        chat[i].short = true;
        return Ok(Some(Short { kept: chat.len(), history: chat }));
    }
    if lens[..before.len()].iter().sum::<usize>() <= LEAST {
        return Ok(None);
    }
    let (old, stay) = before.split_at(before.len() - staying(before, &lens, all));
    let said: Vec<String> = old.iter().map(said).collect();
    let short = digest(t, &said.join("\n\n"), &question).await?;
    // The files and the pages of what is gone, by which they can be had again: said with it,
    // but for the pages that the message right after tells of.
    let gave = once(old.iter().flat_map(|h| h.gave.iter().chain(&h.files).copied()));
    let next = &stay.first().unwrap_or(asked).tail;
    let (there, gone): (Vec<usize>, Vec<usize>) =
        once(old.iter().flat_map(|h| h.pages.iter().copied())).into_iter().partition(|n| next.contains(&format!("[{n}] ")));
    let gone = fewer(gone, &short);
    let tail = brief::put_shorter(&t.edits, &files::paths(&gave), &exa::told(of, &gone));
    let turn = |role: &str, text: String| Turn { role: role.into(), text, short: true, ..Default::default() };
    let word = Turn { tail, gave, ..turn("user", inner("shortened").into()) };
    let mut history = vec![word, Turn { pages: [there, gone].concat(), ..turn("assistant", short) }];
    history.extend_from_slice(stay);
    history.push(asked.clone());
    Ok(Some(Short { history, kept: stay.len() + 1 }))
}

/// How many of the turns `before` what the user just said stay as they are: the latest, from a
/// message of the user's on, as long as together they are no more than their part of the chat
/// (`all` characters, each turn `lens`). None where little would be left to put shorter.
fn staying(before: &[Turn], lens: &[usize], all: usize) -> usize {
    let (mut room, mut stay) = (all / STAYS, 0);
    for (i, h) in before.iter().enumerate().rev() {
        if lens[i] > room {
            break;
        }
        room -= lens[i];
        if h.role == "user" {
            stay = before.len() - i;
        }
    }
    let rest: usize = lens[..before.len() - stay].iter().sum();
    if rest > LEAST {
        stay
    } else {
        0
    }
}

/// Each of `all` once, where it came first.
fn once<T: PartialEq>(all: impl Iterator<Item = T>) -> Vec<T> {
    let mut list = Vec::new();
    for x in all {
        if !list.contains(&x) {
            list.push(x);
        }
    }
    list
}

/// `pages`, no more than `PAGES` of them: the first go that `short` doesn't point at.
fn fewer(mut pages: Vec<usize>, short: &str) -> Vec<usize> {
    let mut over = pages.len().saturating_sub(PAGES);
    pages.retain(|n| {
        let goes = over > 0 && !short.contains(&format!("[{n}]"));
        over -= usize::from(goes);
        !goes
    });
    pages
}

/// What `h` says (None) and each of the words it quotes (by their place), which a long one
/// is put shorter by itself in.
fn pieces(h: &Turn) -> impl Iterator<Item = (Option<usize>, &str)> {
    std::iter::once((None, h.text.as_str())).chain(h.quotes.iter().enumerate().map(|(j, q)| (Some(j), q.as_str())))
}

/// The one piece of `chat` that is most of it (`all` characters), where there is one: the
/// turn it is in, and which of its quotes, or None for what the turn says.
fn most(chat: &[Turn], all: usize) -> Option<(usize, Option<usize>)> {
    chat.iter()
        .enumerate()
        .flat_map(|(i, h)| pieces(h).map(move |(quote, p)| (i, quote, p.chars().count())))
        .find(|&(_, _, n)| n > LONG && n > all / 2)
        .map(|(i, quote, _)| (i, quote))
}

/// A turn as it goes into what the model puts shorter: with where the files it came with are,
/// which are no longer sent along then.
fn said(h: &Turn) -> String {
    let files: String = files::paths(&h.files).iter().map(|path| format!("\n（附了文件 {path}）")).collect();
    let quoted = h.quoted();
    let quoted = if quoted.is_empty() { quoted } else { format!("\n{quoted}") };
    format!("{}：{quoted}{}{files}", if h.role == "user" { "用户" } else { "你" }, h.words())
}

/// The start and the end of `text`, which stay as they are, with what is in between.
fn split(text: &str) -> (&str, &str, &str) {
    let (head, rest) = text.split_at(text.char_indices().nth(ENDS).map_or(text.len(), |(i, _)| i));
    let (middle, tail) = rest.split_at(rest.char_indices().rev().nth(ENDS - 1).map_or(0, |(i, _)| i));
    (head, middle, tail)
}

/// `text` as the model puts it shorter, in as many parts as it takes. `question`: what the
/// user just said.
async fn digest(t: &Target, text: &str, question: &str) -> Result<String, Fail> {
    let (mut rest, mut size, mut short) = (text, text.len(), Vec::new());
    while !rest.is_empty() {
        let (part, after) = rest.split_at(rest.floor_char_boundary(size));
        let parts = text.len().div_ceil(size);
        // All of them together are to fit easily where one part did.
        let most = (part.chars().count() / parts / 2).clamp(100, 1500);
        let system = fill(inner("shorten"), &[("{字数}", &most.to_string()), ("{最近说的}", question)]);
        match ask(t, Kind::Other, &system, part, "聊天太长了，模型又不肯压缩它").await {
            Ok(s) if s.trim().is_empty() => return Err(Fail::Other("聊天太长了，模型又没压缩出来".into())),
            Ok(s) => {
                short.push(s.trim().to_owned());
                rest = after;
            }
            Err(f) if (too_long(&f) || matches!(f, Fail::Cut(_))) && parts * 2 <= PARTS => size = size.div_ceil(2),
            Err(f) => return Err(f),
        }
    }
    Ok(short.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_ends_stay_word_for_word() {
        assert_eq!(split("短"), ("短", "", ""));
        let text = "头".repeat(ENDS) + "中间" + &"尾".repeat(ENDS);
        assert_eq!(split(&text), ("头".repeat(ENDS).as_str(), "中间", "尾".repeat(ENDS).as_str()));
    }

    #[test]
    fn a_long_quote_is_put_shorter_by_itself() {
        let turn = |text: &str, quotes: &[&str]| Turn {
            text: text.into(),
            quotes: quotes.iter().map(|&q| q.into()).collect(),
            ..Default::default()
        };
        let long = "长".repeat(LONG + 1);
        let all = |chat: &[Turn]| chat.iter().map(|h| pieces(h).map(|(_, p)| p.chars().count()).sum::<usize>()).sum();
        let chat = [turn("你好", &[]), turn("翻译一下", &["短的", &long])];
        assert_eq!(most(&chat, all(&chat)), Some((1, Some(1))));
        let chat = [turn(&long, &["短的"]), turn("什么意思", &[])];
        assert_eq!(most(&chat, all(&chat)), Some((0, None)));
        // Two long ones: neither is most of it.
        let chat = [turn(&long, &[]), turn("翻译一下", &[&long])];
        assert_eq!(most(&chat, all(&chat)), None);
    }

    #[test]
    fn the_latest_turns_stay_as_they_are() {
        let chat = |lens: &[usize]| -> Vec<Turn> {
            let role = |i: usize| if i.is_multiple_of(2) { "user" } else { "assistant" };
            lens.iter().enumerate().map(|(i, n)| Turn { role: role(i).into(), text: "字".repeat(*n), ..Default::default() }).collect()
        };
        let stay = |lens: &[usize]| staying(&chat(lens), lens, lens.iter().sum());
        // Two exchanges are a quarter of it, a third is more.
        assert_eq!(stay(&[3000, 3000, 500, 500, 500, 500, 500, 500]), 4);
        // From one of the user's on: never a reply without what it is to.
        assert_eq!(stay(&[3000, 3000, 3000, 100]), 0);
        assert_eq!(stay(&[3000, 3000, 10, 100, 10, 100]), 4);
        // With little left to put shorter, all of it is.
        assert_eq!(stay(&[400, 400, 10, 100]), 0);
    }

    #[test]
    fn pages_told_of_are_those_pointed_at_and_the_latest() {
        assert_eq!(once([3, 1, 3, 2, 1].into_iter()), [3, 1, 2]);
        let all: Vec<usize> = (1..=PAGES + 2).collect();
        let kept = fewer(all.clone(), "照 [1][3] 说的");
        assert_eq!(kept.len(), PAGES);
        assert!(kept.contains(&1) && kept.contains(&3) && !kept.contains(&2) && !kept.contains(&4));
        assert_eq!(fewer(all[..PAGES].to_vec(), ""), all[..PAGES]);
    }

    #[test]
    fn only_what_tools_gave_is_cut() {
        let long = "长".repeat(3000);
        let mut msgs = [
            json!({ "role": "assistant", "content": long }),
            json!({ "role": "tool", "content": long }),
            json!({ "role": "user", "content": [{ "type": "tool_result", "content": long }, { "type": "text", "text": long }] }),
        ];
        assert!(halve_results(&mut msgs));
        assert_eq!(msgs[0]["content"], long);
        assert_eq!(msgs[1]["content"], msgs[2]["content"][0]["content"]);
        assert_eq!(msgs[1]["content"].as_str().unwrap().chars().count(), 1501);
        assert_eq!(msgs[2]["content"][1]["text"], long);
        assert!(halve_results(&mut msgs));
        // Down to where cutting more would leave nothing worth having.
        assert!(!halve_results(&mut msgs));
    }
}
