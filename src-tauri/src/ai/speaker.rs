//! Hands a reply on to the page as it streams in, without the thinking some models write
//! into it.

use super::aside::Aside;
use super::usage::Kind;
use super::{emit, stopped};
use tauri::AppHandle;

/// The tags some models put their thinking in, within the reply's text instead of
/// apart from it (`reasoning_content`, thinking blocks): DeepSeek R1 as some hosts serve
/// it, Qwen, MiniMax and others write `<think>`, Kimi `◁think▷`.
const THOUGHT_TAGS: &[(&str, &str)] = &[
    ("<think>", "</think>"),
    ("<thinking>", "</thinking>"),
    ("<thought>", "</thought>"),
    ("<reasoning>", "</reasoning>"),
    ("◁think▷", "◁/think▷"),
];

/// Where the chat template puts the opening `<think>` into the prompt, the text starts
/// with the thinking, and only this tells where it ends.
const THINK_END: &str = "</think>";

/// How much of the end of `s` could be the start of `tag`.
pub fn tag_start(s: &str, tag: &str) -> usize {
    (1..tag.len()).rev().find(|&k| tag.is_char_boundary(k) && s.ends_with(&tag[..k])).unwrap_or(0)
}

/// Whether a `</think>` after `before` (the round's text up to it) is the reply talking
/// about the tags rather than the end of thinking the chat template opened: it is in
/// code, right after a backtick or inside a code block, or an opening tag was written
/// in code before it ("`<think>.*?</think>`"). Thinking itself may name a tag too, but
/// in plain words, which still counts as thinking.
fn talks_of_tags(before: &str) -> bool {
    before.ends_with('`')
        || before.matches("```").count() % 2 == 1
        || THOUGHT_TAGS.iter().any(|(open, _)| before.contains(&format!("`{open}")))
}

/// Takes the thinking out of one round's text as it streams in. Thinking counts only at
/// the start (whitespace aside), so that a reply that talks about the tags keeps them;
/// a `</think>` nothing opened is the end of thinking unless it is in code
/// (`talks_of_tags`).
#[derive(Default)]
pub struct Thoughts {
    /// Text not given out yet, as it may be the start of a tag.
    pub held: String,
    /// Inside thinking, which ends with this tag.
    pub until: Option<&'static str>,
    /// A closing tag is just text: the thinking was marked as such, or the reply was
    /// seen to talk about the tags.
    pub opened: bool,
    /// Text was given out this round.
    pub told: bool,
    /// What was given out this round while a `</think>` could still take it back.
    pub seen: String,
}

impl Thoughts {
    /// Takes more of the text. Gives back what can be shown of it, and first whether
    /// what was shown this round has to be taken back: a `</think>` nothing opened
    /// says that it was thinking.
    pub fn feed(&mut self, s: &str) -> (bool, String) {
        self.held.push_str(s);
        let (mut back, mut out) = (false, String::new());
        loop {
            if let Some(end) = self.until {
                let Some(i) = self.held.find(end) else {
                    let keep = tag_start(&self.held, end);
                    self.held.drain(..self.held.len() - keep);
                    return (back, out);
                };
                self.held.drain(..i + end.len());
                self.until = None;
                continue;
            }
            if !self.told {
                let rest = self.held.trim_start();
                if let Some((open, end)) = THOUGHT_TAGS.iter().find(|(open, _)| rest.starts_with(open)) {
                    let at = self.held.len() - rest.len() + open.len();
                    self.held.drain(..at);
                    (self.until, self.opened) = (Some(*end), true);
                    continue;
                }
                if rest.is_empty() || THOUGHT_TAGS.iter().any(|(open, _)| open.starts_with(rest)) {
                    return (back, out);
                }
                let at = self.held.len() - rest.len();
                self.held.drain(..at);
                self.told = true;
            }
            if !self.opened {
                if let Some(i) = self.held.find(THINK_END) {
                    self.seen.push_str(&self.held[..i]);
                    let talk = talks_of_tags(&self.seen);
                    (self.seen, self.opened) = (String::new(), true);
                    if !talk {
                        self.held.drain(..i + THINK_END.len());
                        (back, self.told) = (true, false);
                        out.clear();
                        continue;
                    }
                }
            }
            let keep = if self.opened { 0 } else { tag_start(&self.held, THINK_END) };
            let n = self.held.len() - keep;
            if !self.opened {
                self.seen.push_str(&self.held[..n]);
            }
            out.push_str(&self.held[..n]);
            self.held.drain(..n);
            return (back, out);
        }
    }

    /// The round is over: what was held back, unless it is thinking that never ended.
    pub fn finish(&mut self) -> String {
        let t = std::mem::take(self);
        match t.until {
            Some(_) => String::new(),
            None if t.told => t.held,
            None => t.held.trim_start().to_owned(),
        }
    }
}

/// Streams text deltas to the front end, starting a new line if an earlier round of
/// the same turn already said something. Without `app` it tells nobody (`complete`).
/// Thinking written into the text is left out (`Thoughts`).
#[derive(Default)]
pub struct Speaker<'a> {
    pub app: Option<&'a AppHandle>,
    pub id: u64,
    pub newline: bool,
    pub wrote: bool,
    /// The provider's own searches under way ("search" or "link"): started, not yet
    /// seen to end. They end when the model writes on, or with the round.
    pub going: Vec<&'static str>,
    /// This round told of a search already: signs of one afterwards are that one.
    pub marked: bool,
    /// It went online through the provider this turn.
    pub online: bool,
    pub thoughts: Thoughts,
    /// The line about memory, which isn't for the user.
    pub aside: Aside,
    /// All the turn said, as the front end has it.
    pub said: String,
    /// `said`'s length and `newline` as the round began, to take the round back to.
    pub mark: (usize, bool),
    /// What the request is for, as its usage is counted.
    pub kind: Kind,
}

impl Speaker<'_> {
    pub fn say(&mut self, s: &str) {
        let (back, s) = self.thoughts.feed(s);
        if back {
            self.unsay();
        }
        let s = self.aside.feed(&s, &self.said[self.mark.0..]);
        self.tell(&s);
    }

    pub fn tell(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        // Writing on, it has what it searched for.
        self.settle();
        self.wrote = true;
        let newline = std::mem::take(&mut self.newline);
        if newline {
            self.said.push('\n');
        }
        self.said.push_str(s);
        let Some(app) = self.app else { return };
        if newline {
            emit(app, self.id, "text", "\n");
        }
        emit(app, self.id, "text", s);
    }

    /// Before a round: its text is looked at afresh for thinking.
    pub fn begin(&mut self) {
        self.thoughts = Thoughts::default();
        self.aside.begin();
        self.mark = (self.said.len(), self.newline);
        self.marked = false;
    }

    /// After a round: gives out what was held back in case it began a tag.
    pub fn end(&mut self) {
        let rest = self.thoughts.finish();
        let rest = self.aside.feed(&rest, &self.said[self.mark.0..]) + &self.aside.finish();
        self.tell(&rest);
        self.settle();
    }

    /// What the round said was thinking: the front end goes back to what came before.
    pub fn unsay(&mut self) {
        self.aside.unsay();
        let (len, newline) = self.mark;
        if self.said.len() == len {
            return;
        }
        self.said.truncate(len);
        self.newline = newline;
        self.wrote = !self.said.is_empty();
        if let Some(app) = self.app {
            emit(app, self.id, "unsay", &self.said);
        }
    }

    /// Whether the answer is still wanted: the chat is open, or it isn't for a chat.
    pub fn live(&self) -> impl Fn() -> bool {
        let (quiet, id) = (self.app.is_none(), self.id);
        move || quiet || !stopped(id)
    }

    /// Going online, each time: "web-start" as a search ("search"), the reading of a
    /// link the user sent ("link") or pages read through Exa ("read") starts, then
    /// "web-done" or "web-fail" as it comes back.
    pub fn web(&self, kind: &str, how: &str) {
        if let Some(app) = self.app {
            emit(app, self.id, kind, how);
        }
    }

    /// The provider's own search starts.
    pub fn searching(&mut self, how: &'static str) {
        (self.online, self.marked) = (true, true);
        self.going.push(how);
        self.web("web-start", how);
    }

    /// A sign that the provider searched (its results, sources, citations): the search
    /// under way came back, or, from a provider that only tells afterwards, one search
    /// this round.
    pub fn searched(&mut self, how: &'static str) {
        self.online = true;
        if !self.going.is_empty() {
            self.settle();
        } else if !std::mem::replace(&mut self.marked, true) {
            self.web("web-start", how);
            self.web("web-done", how);
        }
    }

    /// A search of the provider's came back with an error instead of results: the first
    /// under way, or one this round from a provider that only tells afterwards.
    pub fn search_failed(&mut self, how: &'static str) {
        self.online = true;
        if !self.going.is_empty() {
            let how = self.going.remove(0);
            self.web("web-fail", how);
        } else if !std::mem::replace(&mut self.marked, true) {
            self.web("web-start", how);
            self.web("web-fail", how);
        }
    }

    /// The provider's searches under way came back.
    pub fn settle(&mut self) {
        for how in std::mem::take(&mut self.going) {
            self.web("web-done", how);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a round shows when its text comes in these pieces, as the front end ends up
    /// with it ("unsay" taking the round back).
    fn shown(pieces: &[&str]) -> String {
        let mut out = Speaker::default();
        out.begin();
        for p in pieces {
            out.say(p);
        }
        out.end();
        out.said
    }

    #[test]
    fn thinking_in_the_text_is_left_out() {
        assert_eq!(shown(&["你好"]), "你好");
        assert_eq!(shown(&["<think>嗯，用户在打招呼", "</think>\n\n你好～"]), "你好～");
        // Tags cut across pieces.
        assert_eq!(shown(&["\n<th", "ink>想", "想</thi", "nk>", "好的"]), "好的");
        assert_eq!(shown(&["<thinking>x</thinking>", "<think>y</think>答"]), "答");
        assert_eq!(shown(&["◁think▷想想◁/th", "ink▷嗯"]), "嗯");
        // Thinking that never ends is all thinking.
        assert_eq!(shown(&["<think>想啊想"]), "");
        // The opening tag came with the prompt: what showed before is taken back.
        assert_eq!(shown(&["用户问", "好不好</th", "ink>\n\n好！"]), "好！");
        // Tags anywhere but the start, or after marked thinking, are what it says.
        assert_eq!(shown(&["用 <think> 标签"]), "用 <think> 标签");
        assert_eq!(shown(&["<think>a</think>写 </think> 就行"]), "写 </think> 就行");
        // A closing tag after an opening one the reply wrote is what it says, too.
        assert_eq!(shown(&["用正则 `<think>.*?</think>` 把它删掉就行"]), "用正则 `<think>.*?</think>` 把它删掉就行");
        assert_eq!(shown(&["用 `<th", "ink>` 和 `</think>` 包起来"]), "用 `<think>` 和 `</think>` 包起来");
        assert_eq!(
            shown(&["用 `<think>` 和", "很多很多很多很多字", " `</think>` 包起来"]),
            "用 `<think>` 和很多很多很多很多字 `</think>` 包起来"
        );
        // Or one in code by itself, or in a code block.
        assert_eq!(shown(&["多出来的 `</think>` 是模板的问题，删掉就行"]), "多出来的 `</think>` 是模板的问题，删掉就行");
        assert_eq!(shown(&["像这样：\n```\n", "<think>想</think>\n```"]), "像这样：\n```\n<think>想</think>\n```");
        // Thinking from the template that names a tag in plain words is still thinking.
        assert_eq!(shown(&["用户在问 <think> 标签怎么去。", "</think>", "答：用正则删掉"]), "答：用正则删掉");
        assert_eq!(shown(&["a <"]), "a <");
        assert_eq!(shown(&["<"]), "<");
        assert_eq!(shown(&["<b>粗</b>"]), "<b>粗</b>");
    }

    #[test]
    fn the_line_about_memory_is_not_shown() {
        // What shows, and what the line says.
        let heard = |pieces: &[&str]| {
            let mut out = Speaker { aside: Aside::new(true), ..Default::default() };
            out.begin();
            for p in pieces {
                out.say(p);
            }
            out.end();
            (out.said, out.aside.got)
        };
        let got = |said: &str, line: &str| (said.to_owned(), Some(line.to_owned()));
        assert_eq!(heard(&["早点睡。\n<m></m>"]), got("早点睡。", ""));
        assert_eq!(heard(&["早点睡。", "\n", "<", "m>我 养了", "猫\n近 在加班</", "m>\n"]), got("早点睡。", "我 养了猫\n近 在加班"));
        assert_eq!(heard(&["好嘞 <m>规 要命令时：只给命令"]), got("好嘞", "规 要命令时：只给命令"));
        assert_eq!(heard(&["<m>我 爱喝茶</m>", "记着呢"]), got("记着呢", "我 爱喝茶"));
        // Not written, or written about.
        assert_eq!(heard(&["a < b", "\n\n<b>"]), ("a < b\n\n<b>".to_owned(), None));
        assert_eq!(heard(&["用 `<m>` 就行"]), ("用 `<m>` 就行".to_owned(), None));
        assert_eq!(heard(&["用 `std::array<", "m>` 就行。\n<m></m>"]), got("用 `std::array<m>` 就行。", ""));
        assert_eq!(heard(&["没有 <m> 这个标签。\n<m></m>"]), got("没有 <m> 这个标签。", ""));
        assert_eq!(heard(&["没有 <m> 这个标签"]), ("没有 <m> 这个标签".to_owned(), None));
        assert_eq!(heard(&["用 <m> 和 </m> 包起来"]), ("用 <m> 和 </m> 包起来".to_owned(), None));
        assert_eq!(heard(&["```\n<m>a</m>\n```\n好\n<m></m>"]), got("```\n<m>a</m>\n```\n好", ""));
        // After code, or code that never ended.
        assert_eq!(heard(&["跑 `npm test` <m></m>"]), got("跑 `npm test`", ""));
        assert_eq!(heard(&["```\nnpm test\n```<m>我 用 npm</m>"]), got("```\nnpm test\n```", "我 用 npm"));
        assert_eq!(heard(&["```\nnpm test\n<m>我 用 npm</m>"]), got("```\nnpm test", "我 用 npm"));
        // Begun and never ended, the reply is still the reply.
        assert_eq!(heard(&["<m>\n你好", "呀"]).0, "你好呀");
        // Thinking taken back takes its line along.
        assert_eq!(heard(&["想想 <m>我 x</m>", "</think>好", "<m></m>"]), got("好", ""));
        // Not told to write it: just text.
        assert_eq!(shown(&["看 <m>这个</m> "]), "看 <m>这个</m> ");
        // In the middle of a line with words after it, a tag that looks like the line is the
        // reply talking about it: nothing is taken out, nothing noted down.
        let said = "我记事会写成 <m>我 喜欢猫</m> 这样一行，你看不到。";
        assert_eq!(heard(&[said, "\n<m></m>"]), got(said, ""));
        assert_eq!(heard(&["我记事会写成 <m>我 喜欢猫</m>", " 这样一行，你看不到。\n<m></m>"]), got(said, ""));
        assert_eq!(heard(&["用 <m></m> 包起来就行"]), ("用 <m></m> 包起来就行".to_owned(), None));
        assert_eq!(heard(&["用 <m></m> 包起来就行。\n<m></m>"]), got("用 <m></m> 包起来就行。", ""));
        // At the end of one, it is still the line.
        assert_eq!(heard(&["好嘞 <m>我 爱喝茶</m>", "\n"]), got("好嘞", "我 爱喝茶"));
    }

    #[test]
    fn a_tag_named_in_passing_does_not_hold_the_rest_back() {
        let mut out = Speaker { aside: Aside::new(true), ..Default::default() };
        out.begin();
        out.say("用 <m> 标");
        out.say("签写，后面的字照常出来");
        assert_eq!(out.said, "用 <m> 标签写，后面的字照常出来");
        out.say("\n<m></m>");
        out.end();
        assert_eq!((out.said.as_str(), out.aside.got.as_deref()), ("用 <m> 标签写，后面的字照常出来", Some("")));
    }

    #[test]
    fn taking_a_round_back_keeps_the_rounds_before() {
        let mut out = Speaker::default();
        out.begin();
        out.say("先看看");
        out.end();
        out.newline = out.wrote;
        out.begin();
        out.say("想一想");
        assert_eq!(out.said, "先看看\n想一想");
        out.say("</think>看好了");
        out.end();
        assert_eq!(out.said, "先看看\n看好了");
    }
}
