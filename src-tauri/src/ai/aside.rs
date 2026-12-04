//! The line the model keeps memory with: `<m>…</m>` at the end of each reply, which the user
//! doesn't see (memory.rs reads it). Noting something down this way takes no request of its
//! own, and as the model has to write the tags every time, it looks every time.

use super::speaker::{tag_start, talks_in_code};

const OPEN: &str = "<m>";
const CLOSE: &str = "</m>";

/// Takes the line out of the text as it streams in.
#[derive(Default)]
pub struct Aside {
    /// The chat was told to write it; otherwise the tags are just text.
    on: bool,
    /// Text not given out yet: the space before a tag, or what may be the start of one.
    held: String,
    inside: bool,
    /// What the turn has in the tags so far; None if it didn't write them.
    pub got: Option<String>,
    /// `got` as the round began, to take the round back to.
    mark: Option<String>,
}

impl Aside {
    pub fn new(on: bool) -> Self {
        Aside { on, ..Default::default() }
    }

    /// Before a round.
    pub fn begin(&mut self) {
        self.mark = self.got.clone();
        self.drop_held();
    }

    /// What the round said is taken back.
    pub fn unsay(&mut self) {
        self.got = self.mark.clone();
        self.drop_held();
    }

    fn drop_held(&mut self) {
        self.held.clear();
        self.inside = false;
    }

    /// Takes more of the text, after `said`, and gives back what is for the user.
    pub fn feed(&mut self, s: &str, said: &str) -> String {
        if !self.on {
            return s.to_owned();
        }
        self.held.push_str(s);
        let mut out = String::new();
        loop {
            if self.inside {
                let Some(i) = self.held.find(CLOSE) else { return out };
                self.note(i);
                self.held.drain(..CLOSE.len());
                self.inside = false;
            } else if let Some(i) = self.held.find(OPEN) {
                out.push_str(&self.held[..i]);
                self.held.drain(..i + OPEN.len());
                // A reply about the tags has them in code.
                if talks_in_code(&format!("{said}{out}")) {
                    out.push_str(OPEN);
                } else {
                    out.truncate(out.trim_end().len());
                    self.inside = true;
                    self.got.get_or_insert_default();
                }
            } else {
                let sure = &self.held[..self.held.len() - tag_start(&self.held, OPEN)];
                let n = sure.trim_end().len();
                out.push_str(&self.held[..n]);
                self.held.drain(..n);
                return out;
            }
        }
    }

    /// The first `n` bytes held are part of the line.
    fn note(&mut self, n: usize) {
        let got = self.got.get_or_insert_default();
        if !got.is_empty() {
            got.push('\n');
        }
        got.push_str(self.held[..n].trim());
        self.held.drain(..n);
    }

    /// The round is over: what was held back, unless it belongs to the line. One cut off
    /// before its end tag counts as it is.
    pub fn finish(&mut self) -> String {
        if self.inside {
            self.note(self.held.len() - tag_start(&self.held, CLOSE));
            self.drop_held();
        }
        let rest = std::mem::take(&mut self.held);
        // Only the space after the line.
        if rest.trim().is_empty() && self.got.is_some() {
            return String::new();
        }
        rest
    }
}
