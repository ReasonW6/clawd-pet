//! The line the model keeps memory with: `<m>…</m>` at the end of each reply, which the user
//! doesn't see (memory.rs reads it). Noting something down this way takes no request of its
//! own, and as the model has to write the tags every time, it looks every time.

use super::speaker::tag_start;
use crate::memory::is_note;

const OPEN: &str = "<m>";
const CLOSE: &str = "</m>";

/// Takes the line out of the text as it streams in.
#[derive(Default)]
pub struct Aside {
    /// The chat may have the line; otherwise the tags are just text.
    on: bool,
    /// Text not given out yet: what may be the line or its start, and the space before it.
    held: String,
    /// What the turn has in the tags so far; None if it didn't write them.
    pub got: Option<String>,
    /// `got` as the round began, to take the round back to.
    mark: Option<String>,
}

/// What a `<m>` is.
enum Tag {
    /// The line, with so much in it.
    Line(usize),
    /// The reply talking about the tag.
    Text,
    /// That depends on what comes next.
    Open,
}

/// What the `<m>` between `before` (of the round) and `after` is.
fn read(before: &str, after: &str) -> Tag {
    let line = before.rsplit('\n').next().unwrap_or_default().replace("```", "");
    let alone = line.trim().is_empty();
    let block = before.matches("```").count() % 2 == 1;
    // In code, or there is another one before this one ends.
    let end = after.find(CLOSE);
    let again = after.find(OPEN).is_some_and(|i| end.is_none_or(|end| i < end));
    if line.matches('`').count() % 2 == 1 || (block && !alone) || again {
        return Tag::Text;
    }
    let Some(end) = end else {
        // In the middle of a line, and what follows (once there is enough to tell) isn't a
        // note: the reply naming the tag, to go on showing as it comes.
        let head = after.trim_start();
        let first = head.lines().next().unwrap_or_default();
        let told = head.contains('\n') || first.trim_end().chars().count() > 2;
        return if !alone && told && !is_note(first) { Tag::Text } else { Tag::Open };
    };
    if !block && alone {
        Tag::Line(end)
    } else if after[end + CLOSE.len()..].trim().is_empty() {
        // The line if this is the end: in the middle of a line, only with nothing after it.
        Tag::Open
    } else {
        Tag::Text
    }
}

impl Aside {
    pub fn new(on: bool) -> Self {
        Aside { on, ..Default::default() }
    }

    /// Before a round.
    pub fn begin(&mut self) {
        self.mark = self.got.clone();
        self.held.clear();
    }

    /// What the round said is taken back.
    pub fn unsay(&mut self) {
        self.got = self.mark.clone();
        self.held.clear();
    }

    /// Takes more of the text, after `said` (of the round), and gives back what is for the user.
    pub fn feed(&mut self, s: &str, said: &str) -> String {
        if !self.on {
            return s.to_owned();
        }
        self.held.push_str(s);
        let mut out = String::new();
        // Tags before this are text.
        let mut from = 0;
        loop {
            let tag = self.held[from..].find(OPEN).map(|i| from + i);
            let (at, end) = match tag {
                None => (self.held.len() - tag_start(&self.held, OPEN), None),
                Some(i) => match read(&format!("{said}{out}{}", &self.held[..i]), &self.held[i + OPEN.len()..]) {
                    Tag::Text => {
                        from = i + OPEN.len();
                        continue;
                    }
                    Tag::Open => (i, None),
                    Tag::Line(n) => (i, Some(i + OPEN.len() + n)),
                },
            };
            // The space before the line goes with it.
            let n = self.held[..at].trim_end().len();
            out.push_str(&self.held[..n]);
            let Some(end) = end else {
                self.held.drain(..n);
                return out;
            };
            self.note(at + OPEN.len(), end);
            self.held.drain(..end + CLOSE.len());
            from = 0;
        }
    }

    /// What is held from `start` to `end` is in the line.
    fn note(&mut self, start: usize, end: usize) {
        let got = self.got.get_or_insert_default();
        if !got.is_empty() {
            got.push('\n');
        }
        got.push_str(self.held[start..end].trim());
    }

    /// The round is over: what was held back, unless it is the line. One that never ended
    /// counts as it is, if that is what is in it.
    pub fn finish(&mut self) -> String {
        if let Some(i) = self.held.find(OPEN) {
            let start = i + OPEN.len();
            let rest = &self.held[start..];
            let end = rest.find(CLOSE);
            if end.is_some() || rest.lines().find(|l| !l.trim().is_empty()).is_none_or(is_note) {
                self.note(start, start + end.unwrap_or(rest.len() - tag_start(rest, CLOSE)));
                self.held.clear();
            } else if i == 0 || self.held[..i].ends_with('\n') {
                self.held.replace_range(i..start, "");
                self.held = self.held.trim_start().to_owned();
            }
        }
        let rest = std::mem::take(&mut self.held);
        // Only the space after the line.
        if rest.trim().is_empty() && self.got.is_some() {
            return String::new();
        }
        rest
    }
}
