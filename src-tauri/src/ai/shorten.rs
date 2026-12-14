//! A chat too long for the model: the model itself puts it shorter, and it goes on from
//! there.

use super::fail::{clip, too_long, Fail};
use super::prompts::{fill, inner};
use super::target::Target;
use super::usage::Kind;
use super::{ask, files, Turn};
use serde_json::Value;

/// Only a message longer than this (in characters) is put shorter by itself.
const LONG: usize = 4000;

/// How much of it stays word for word at either end: what the user wants with a long text
/// is said before or after it.
const ENDS: usize = 500;

/// What came before isn't worth putting shorter from this little down.
const LEAST: usize = 1000;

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

/// The chat put shorter: the one message that is most of it or, without one, all that came
/// before what the user just said. None when there is nothing to put shorter.
pub async fn shorten(t: &Target, chat: &[Turn]) -> Result<Option<Vec<Turn>>, Fail> {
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
        return Ok(Some(chat));
    }
    if lens[..before.len()].iter().sum::<usize>() <= LEAST {
        return Ok(None);
    }
    let said: Vec<String> = before.iter().map(said).collect();
    let short = digest(t, &said.join("\n\n"), &question).await?;
    let turn = |role: &str, text: String| Turn { role: role.into(), text, short: true, ..Default::default() };
    Ok(Some(vec![turn("user", "前面聊得太长了，先压缩一下，再接着聊。".into()), turn("assistant", short), asked.clone()]))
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
/// which the chat then goes on without.
fn said(h: &Turn) -> String {
    let files: String = files::paths(&h.files).iter().map(|path| format!("\n（附了文件 {path}）")).collect();
    let quoted = h.quoted();
    let quoted = if quoted.is_empty() { quoted } else { format!("\n{quoted}") };
    format!("{}：{quoted}{}{files}", if h.role == "user" { "用户" } else { "你" }, h.text)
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
