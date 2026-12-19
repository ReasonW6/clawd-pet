//! Reading what the model says: the changes it makes, by line number.

use super::*;

// ---------------------------------------------------------------- reading what the model says

/// What a text says, without punctuation and the words that only colour it.
pub(super) fn plain(s: &str) -> String {
    const LEFT_OUT: &str = "，。、；：！？…～“”‘’,;:!?~\"'了呀啊呢吧哦啦的";
    s.to_lowercase().chars().filter(|c| !c.is_whitespace() && !LEFT_OUT.contains(*c)).collect()
}

/// The note a path a model wrote stands for, if it is one of the kinds: a kind that is one
/// note keeps no name after it; one of many without a name is "其他".
pub(super) fn note_path(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_matches(|c: char| "<>「」`*".contains(c)).replace(['／', '\\'], "/");
    let (kind, name) = raw.split_once('/').unwrap_or((raw.as_str(), ""));
    let kind = match kind.trim() {
        "关于你" => "关于用户",
        k => k,
    };
    if SINGLE.contains(&kind) {
        return Some(kind.to_owned());
    }
    if !MANY.contains(&kind) {
        return None;
    }
    // No colon either: what a model writes about a note is "<path>：…", split at the first one.
    let name: String = name.chars().filter(|c| !"/:：".contains(*c) && !c.is_control()).collect();
    let name: String = name.trim().chars().take(NAME_MAX).collect();
    Some(format!("{kind}/{}", if name.is_empty() { "其他" } else { name.trim() }))
}

/// A line as it is kept: on one line, as long as a line may be; empty for nothing.
pub(super) fn one_line(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if ["无", "没有", "空"].contains(&text.as_str()) {
        return String::new();
    }
    text.chars().take(LINE_MAX).collect()
}

/// A line's number as a model wrote it: "3", "3.", "#3", "第 3 行".
pub(super) fn number(s: &str) -> Option<usize> {
    let s = s.trim().trim_start_matches(['#', '第', ' ']).trim_end_matches(['.', '。', '条', '行', '号', ' ']);
    s.trim().parse().ok()
}

/// A change to the notes a model asked for.
#[derive(Debug, PartialEq)]
pub(super) enum Op {
    /// A line for the note at a path, which may be new.
    Add(String, String),
    /// Line number so-and-so, as it is now.
    Change(usize, String),
    /// Lines to forget.
    Drop(Vec<usize>),
    /// What the note at a path is about.
    About(String, String),
}

/// The changes in what a model wrote, one a line, in the form it was given (prompts.md,
/// "reflect"). Anything else is left out.
pub(super) fn ops(text: &str) -> Vec<Op> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches(['-', '·', '*', ' ']).trim();
        let parts = |rest: &str| rest.split_once(['：', ':']).map(|(a, b)| (a.trim().to_owned(), one_line(b)));
        let op = if let Some(rest) = line.strip_prefix("说明") {
            parts(rest).and_then(|(path, what)| Some(Op::About(note_path(&path)?, what)))
        } else if let Some(rest) = line.strip_prefix('加') {
            parts(rest).and_then(|(path, what)| Some(Op::Add(note_path(&path)?, what)))
        } else if let Some(rest) = line.strip_prefix('改') {
            parts(rest).and_then(|(n, what)| Some(Op::Change(number(&n)?, what)))
        } else if let Some(rest) = line.strip_prefix("删除").or_else(|| line.strip_prefix('删')) {
            numbers(rest).map(Op::Drop)
        } else {
            None
        };
        // An empty line to add or change to says nothing.
        match op {
            Some(Op::Add(_, ref w) | Op::Change(_, ref w) | Op::About(_, ref w)) if w.is_empty() => {}
            Some(op) => out.push(op),
            None => {}
        }
    }
    out
}

/// Whether what a model wrote looking back at a chat is in the form it was given: changes, or
/// that there are none.
pub(super) fn understood(text: &str) -> bool {
    let bare = text.trim().trim_matches(|c: char| c.is_ascii_punctuation() || c.is_whitespace() || "。！～…「」（）".contains(c));
    // A few words that there is nothing ("无", "无需记录", "没有新的"), but not turning it down
    // ("无法…", "没法…").
    let lower = bare.to_lowercase();
    let says_none = ["无", "没有", "none", "nothing"].iter().any(|w| lower.starts_with(w));
    let refuses = ["无法", "没法", "没有办法"].iter().any(|w| lower.starts_with(w));
    let none = says_none && !refuses && bare.chars().count() <= 20;
    none || !ops(text).is_empty()
}

/// Line numbers as a model wrote them: "3 5", "3、5"; none for anything else.
pub(super) fn numbers(s: &str) -> Option<Vec<usize>> {
    let ids: Option<Vec<usize>> = s.split([' ', ',', '，', '、', '和']).filter(|x| !x.trim().is_empty()).map(number).collect();
    ids.filter(|ids| !ids.is_empty())
}

/// A step in putting the notes in order that a model asked for.
#[derive(Debug, PartialEq)]
pub(super) enum Step {
    /// Lines that say one thing, as one line (or one line said better).
    Merge(Vec<usize>, String),
    /// A line that is over, to keep under 以前.
    Old(usize),
    /// A line in the wrong note, and the note it belongs in.
    Move(usize, String),
    /// What the note at a path is about.
    About(String, String),
    /// Something to ask about by itself, and the line it is about.
    Ask(usize, String),
}

/// The steps in what a model wrote putting the notes in order (prompts.md, "dream"), and
/// what it makes of the user: the lines under "== 画像" that are no step. Anything else is
/// left out.
pub(super) fn dream_steps(text: &str) -> (Vec<Step>, Option<String>) {
    let mut steps = Vec::new();
    let mut portrait: Option<Vec<&str>> = None;
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches(['-', '·', '*', ' ']).trim();
        let heading = line.trim_start_matches(['=', '#', ' ']);
        if heading.len() < line.len() && heading.trim_end_matches(['=', '#', ' ', '：', ':']) == "画像" {
            portrait = Some(Vec::new());
            continue;
        }
        let parts = |rest: &str| rest.split_once(['：', ':']).map(|(a, b)| (a.trim().to_owned(), one_line(b)));
        // What comes before a note in brackets, or a colon: "旧 3（已经过去）".
        let ids = |rest: &str| numbers(rest.split(['（', '(', '：', ':']).next().unwrap_or(""));
        let found: Vec<Step> = if let Some(rest) = line.strip_prefix("说明") {
            parts(rest).and_then(|(path, what)| Some(Step::About(note_path(&path)?, what))).into_iter().collect()
        } else if let Some(rest) = line.strip_prefix('并') {
            parts(rest).and_then(|(i, what)| Some(Step::Merge(numbers(&i)?, what))).into_iter().collect()
        } else if let Some(rest) = line.strip_prefix('旧') {
            ids(rest).unwrap_or_default().into_iter().map(Step::Old).collect()
        } else if let Some(rest) = line.strip_prefix('移') {
            let to = |(i, path): (&str, &str)| Some(Step::Move(number(i.trim_end_matches(['-', '=', ' ']))?, note_path(path)?));
            rest.split_once(['→', '>']).and_then(to).into_iter().collect()
        } else if let Some(rest) = line.strip_prefix('问') {
            parts(rest).and_then(|(i, what)| Some(Step::Ask(number(&i)?, what))).into_iter().collect()
        } else {
            Vec::new()
        };
        if found.is_empty() {
            if let Some(p) = portrait.as_mut().filter(|_| !line.is_empty()) {
                p.push(raw.trim());
            }
        }
        // An empty line to merge into, or say, says nothing.
        steps.extend(found.into_iter().filter(|s| !matches!(s, Step::Merge(_, w) | Step::About(_, w) | Step::Ask(_, w) if w.is_empty())));
    }
    let portrait = portrait.map(|p| p.join("\n")).filter(|p| !p.is_empty() && !["无", "没有"].contains(&p.as_str()));
    (steps, portrait)
}
