//! The notes and what is kept with them (`Store`, saved as state.json), and the changes made to
//! them: by the chat's going over, by the user, by the pet's dreams.

use super::chat::ForChat;
use super::events::day_number;
use super::parse::{dream_steps, one_line, ops, plain, Op, Step};
use super::{
    ASKED_MAX, ASKS_MAX, ASK_DAYS, ASK_MAX, BEFORE_MAX, DREAM_EVERY, FRESH_MAX, KNOWS_FEW, PORTRAIT, PORTRAIT_MAX, QUESTIONS, RECENT_DAYS,
    SAVER, SAVE_NOW, TOLD_LINES_MAX, TOLD_WHOLE, WHOLE_HARD_MAX, WHOLE_MAX,
};
use crate::ai;
use crate::store;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Bond {
    /// The day memory first saw them; "known for N days" counts from it.
    pub first_met: String,
    /// Days the pet saw them on.
    pub days: u32,
    pub chats: u32,
    pub tasks: u32,
    /// The latest day anything came in on.
    pub last_day: String,
    /// Milestones reached (`MILESTONES` ids, and "first-chat"), with the day.
    pub milestones: BTreeMap<String, String>,
}

/// What happened on one day, as counts.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Day {
    /// Claude Code turns finished, by project folder: [turns, minutes].
    pub projects: BTreeMap<String, [u32; 2]>,
    /// Turns of five minutes or more.
    pub big: u32,
    /// Turns that went badly: many tool errors, or an API error.
    pub rough: u32,
    /// Git commands by name ("commit", "push"...).
    pub git: BTreeMap<String, u32>,
    /// The latest "HH:MM" before 05:00 the user was still at the computer.
    pub late: String,
    pub petted: u32,
    pub grumpy: u32,
    pub chats: u32,
    pub holidays: Vec<String>,
    pub milestones: Vec<String>,
}

/// One line of a note: one thing the user said, and the day it was written down.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub(super) text: String,
    pub(super) day: String,
    /// Noted since the notes were last put in order: the chat is told it word for word.
    #[serde(skip_serializing_if = "is_false")]
    pub(super) fresh: bool,
    /// Written by the user in the settings: not changed, put together, moved or put away by
    /// itself; only forgotten when the user says so.
    #[serde(skip_serializing_if = "is_false")]
    pub(super) mine: bool,
    /// Under 以前: the line that took its place, if one did, so that forgetting that one
    /// forgets this too.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(super) became: String,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Line {
    /// Just noted down on `day`.
    pub(super) fn new(text: &str, day: &str) -> Self {
        Line { text: text.to_owned(), day: day.to_owned(), fresh: true, ..Line::default() }
    }
}

/// A note on one topic: `path` is one of `SINGLE`, or one of `MANY` with a name after a
/// slash.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub(super) path: String,
    /// What it is about, in a sentence: all the chat is told of most notes.
    pub(super) about: String,
    pub(super) lines: Vec<Line>,
    /// Lines that were so once: changed since, or put away as over.
    pub(super) before: Vec<Line>,
    /// The day it last changed.
    pub(super) updated: String,
}

impl Note {
    /// Nothing in it, and nothing under 以前 either: a note put away as over keeps what it
    /// said there.
    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.before.is_empty()
    }
}

/// What the pet makes of the user, in a paragraph, and the day it was written. `mine`: by the
/// user, in the settings; only they change it from then on.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Portrait {
    #[serde(rename = "portrait")]
    pub(super) text: String,
    #[serde(rename = "portraitDay")]
    pub(super) day: String,
    #[serde(rename = "portraitMine", skip_serializing_if = "is_false")]
    pub(super) mine: bool,
}

/// A card of the versions before notes, read once to turn into lines (`Store::migrate`).
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct OldCard {
    pub(super) kind: String,
    pub(super) text: String,
    pub(super) day: String,
    pub(super) due: String,
}

/// Something the pet asks about by itself: when it last did, and how often in a row nobody
/// answered since.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Asked {
    pub(super) day: String,
    pub(super) ignored: u32,
}

impl Asked {
    /// Whether it may ask again on `day`, `every` so many days: less often when nobody
    /// answers.
    fn rested(&self, day: &str, every: i64) -> bool {
        let wait = match self.ignored {
            0 | 1 => every,
            2 => every * 2,
            _ => 14,
        };
        day_number(&self.day).zip(day_number(day)).is_none_or(|(last, now)| now - last >= wait)
    }

    pub(super) fn asked(&mut self, day: &str) {
        self.day = day.to_owned();
        self.ignored += 1;
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct State {
    pub(super) bond: Bond,
    /// What happened lately, by day.
    pub(super) pending: BTreeMap<String, Day>,
    pub(super) notes: Vec<Note>,
    /// Kept by versions before notes: turned into notes when read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) cards: Vec<OldCard>,
    /// Changes to the notes since they were last put in order.
    pub(super) changes: u32,
    /// Something new since it last dreamed.
    pub(super) fresh: bool,
    /// The day the notes were last put in order.
    pub(super) last_dream: String,
    /// The day they were last asked to be, whatever came of it.
    pub(super) last_try: String,
    /// When they were last put in order, in ms since the epoch (0: not since this was kept).
    pub(super) last_tidied: u64,
    /// Why remembering or putting in order failed the last time, until it works.
    pub(super) last_error: String,
    /// Written when the notes are put in order, or by the user.
    #[serde(flatten)]
    pub(super) portrait: Portrait,
    /// What it means to ask about by itself, picked when the notes are put in order.
    pub(super) asks: Vec<Ask>,
    /// Those it asked lately, the latest last, with the day it did.
    pub(super) asked: Vec<Ask>,
    pub(super) follow_up: Asked,
    pub(super) wonder: Asked,
    /// The last thing it asked was one of `QUESTIONS`, not one of `asks`.
    pub(super) wondered: bool,
    /// `QUESTIONS` asked so far.
    pub(super) questions: usize,
}

/// Something to ask about by itself (`topic`), the day it was picked, and the line it is
/// about.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Ask {
    pub(super) text: String,
    pub(super) day: String,
    pub(super) about: String,
}

pub(super) struct Store {
    pub(super) dir: PathBuf,
    pub(super) state: State,
    /// Something changed since it was last written.
    pub(super) dirty: bool,
    /// What was last deleted in the settings, to bring back.
    pub(super) dropped: Option<Dropped>,
    /// Lines forgotten since it was loaded: what was asked for with one of them still there
    /// isn't taken.
    pub(super) forgot: u64,
    /// What the last change the user asked for in words (`change`) touched, as it was before
    /// and after it: to undo it while nothing else has changed the notes since.
    pub(super) unchange: Option<(Kept, Kept)>,
}

/// Something deleted in the settings.
pub(super) enum Dropped {
    Note(Note),
    Portrait(Portrait),
}

impl Dropped {
    /// What the settings page knows it by.
    pub(super) fn path(&self) -> &str {
        match self {
            Dropped::Note(n) => &n.path,
            Dropped::Portrait(_) => PORTRAIT,
        }
    }
}

/// What a change can touch, as it was at one time.
pub(super) struct Kept {
    pub(super) notes: Vec<Note>,
    pub(super) portrait: Portrait,
    pub(super) asks: Vec<Ask>,
    pub(super) asked: Vec<Ask>,
}

/// What a look back at a chat, or a change asked for in words, made, by kind; and where, for
/// the settings page to mark: the notes it touched, in the order it did, and the lines it
/// wrote.
#[derive(Clone, Default, Debug, PartialEq, Serialize)]
pub struct Made {
    pub(super) added: u32,
    pub(super) changed: u32,
    pub(super) dropped: u32,
    /// What notes are about.
    pub(super) about: u32,
    pub(super) notes: Vec<String>,
    pub(super) lines: Vec<String>,
}

impl Made {
    fn total(&self) -> u32 {
        self.added + self.changed + self.dropped + self.about
    }

    /// Counts a change to the note at `path` that `done` says was made, writing `line`.
    pub(super) fn note(&mut self, done: bool, path: &str, line: Option<&str>) -> u32 {
        if !done {
            return 0;
        }
        if !self.notes.iter().any(|n| n == path) {
            self.notes.push(path.to_owned());
        }
        self.lines.extend(line.map(str::to_owned));
        1
    }
}

/// The chat that is open, as far as memory goes.
pub(super) struct Open {
    pub(super) chat: u64,
    /// What it is told. Stays as it was when the chat started (unless everything is
    /// forgotten), so that what the provider has cached of the chat stays good.
    pub(super) told: Option<ForChat>,
    /// `FORGETS` as the chat began.
    pub(super) since: u64,
}

impl Store {
    /// To be written as soon as the store's lock is let go (`with`), not under it: the main
    /// thread's commands wait for that lock.
    pub(super) fn save(&mut self) {
        self.dirty = true;
        SAVE_NOW.store(true, Ordering::SeqCst);
    }

    /// The text to write now, if anything changed, numbered under the store's lock
    /// (`store::Saver`); it counts as written until `flush` says it wasn't.
    pub(super) fn take_text(&mut self) -> Option<(PathBuf, u64, String)> {
        if !self.dirty {
            return None;
        }
        let text = serde_json::to_string_pretty(&self.state).ok()?;
        self.dirty = false;
        Some((self.dir.join("state.json"), SAVER.number(), text))
    }

    /// Turns the cards of the versions before notes into lines: rules into how the user wants
    /// things done, plans and how they are doing lately into one note of what is going on.
    /// What landed in the wrong note goes where it belongs when they are next put in order.
    pub(super) fn migrate(&mut self) {
        self.forget_days_ahead();
        let cards = std::mem::take(&mut self.state.cards);
        if cards.is_empty() {
            return;
        }
        for c in cards {
            let path = match c.kind.as_str() {
                "rule" => "偏好",
                "about" => "关于用户",
                "us" => "我们",
                _ => "在忙/近况",
            };
            // A plan with its day in front, as the chat was told it.
            let text = match c.due.get(5..) {
                Some(md) if c.kind == "plan" => format!("{md} {}", c.text),
                _ => c.text,
            };
            self.add_line(path, Line::new(&one_line(&text), &c.day));
        }
        if self.state.notes.iter().any(|n| n.path == "在忙/近况" && n.about.is_empty()) {
            self.set_about("在忙/近况", "最近的状况和接下来的事");
        }
        // The chat was told all of them already.
        for line in self.state.notes.iter_mut().flat_map(|n| n.lines.iter_mut()) {
            line.fresh = false;
        }
        self.state.changes += 1;
        self.dirty = true;
        self.save();
    }

    /// Days kept from a clock that was set ahead (before `event` turned them away): the
    /// latest day seen, put in order, asked about, counted. Gone, as if never had: kept, they
    /// would hold back the days known, the tidying and the asking until they came.
    fn forget_days_ahead(&mut self) {
        let ahead = |day: &String| day_number(day).is_some_and(|d| !crate::clock::not_ahead(d));
        let st = &mut self.state;
        for day in [&mut st.bond.last_day, &mut st.last_dream, &mut st.last_try, &mut st.follow_up.day, &mut st.wonder.day] {
            if ahead(day) {
                day.clear();
                self.dirty = true;
            }
        }
        let n = st.pending.len();
        st.pending.retain(|d, _| !ahead(d));
        self.dirty |= st.pending.len() < n;
    }

    pub(super) fn note(&self, path: &str) -> Option<&Note> {
        self.state.notes.iter().find(|n| n.path == path)
    }

    pub(super) fn note_mut(&mut self, path: &str) -> Option<&mut Note> {
        self.state.notes.iter_mut().find(|n| n.path == path)
    }

    /// Adds `line` to the note at `path`, starting the note if there is none, unless it says
    /// what a line there says already. Gives back whether it did.
    fn add_line(&mut self, path: &str, line: Line) -> bool {
        if line.text.is_empty() {
            return false;
        }
        let day = line.day.clone();
        match self.note_mut(path) {
            Some(note) if note.lines.iter().any(|l| plain(&l.text) == plain(&line.text)) => false,
            Some(note) => {
                note.lines.push(line);
                note.updated = day;
                true
            }
            None => {
                let about = default_about(path).to_owned();
                self.state.notes.push(Note { path: path.to_owned(), about, lines: vec![line], before: Vec::new(), updated: day });
                true
            }
        }
    }

    /// Puts `new` in the place of the line of `path` that says `old`; the old one goes under
    /// 以前. Not if that line has changed meanwhile. Only what the user said in a chat changes
    /// a line: one they wrote in the settings stays theirs once changed. `mine`: the user
    /// asked for it in the settings, so it is theirs now.
    fn change_line(&mut self, path: &str, old: &str, new: &str, day: &str, mine: bool) -> bool {
        let Some(note) = self.note_mut(path) else { return false };
        let Some(i) = note.lines.iter().position(|l| l.text == old) else { return false };
        if new.is_empty() || plain(new) == plain(old) {
            return false;
        }
        let mine = mine || note.lines[i].mine;
        let mut was = std::mem::replace(&mut note.lines[i], Line { mine, ..Line::new(new, day) });
        was.became = new.to_owned();
        put_before(note, was);
        note.updated = day.to_owned();
        true
    }

    /// Takes the line of `path` that says `old` out, or out of its 以前, with all of it that is
    /// kept (`forget_line`).
    fn drop_line(&mut self, path: &str, old: &str, day: &str) -> bool {
        let Some(note) = self.note_mut(path) else { return false };
        let n = note.lines.len() + note.before.len();
        note.lines.retain(|l| l.text != old);
        note.before.retain(|l| l.text != old);
        if note.lines.len() + note.before.len() == n {
            return false;
        }
        note.updated = day.to_owned();
        self.forget_line(old);
        true
    }

    /// What is kept of a line that is to be forgotten, gone with it: what it said before it
    /// changed (in whatever note that is now), something picked to ask about it or asked, and
    /// what the pet made of the user, which may tell of it (written again the next time the
    /// notes are put in order). What the user wrote of themselves stays as they wrote it.
    pub(super) fn forget_line(&mut self, text: &str) {
        let gone = forget_before(&mut self.state.notes, text);
        let st = &mut self.state;
        st.asks.retain(|a| !gone.contains(&a.about));
        st.asked.retain(|a| !gone.contains(&a.about));
        if !st.portrait.mine {
            st.portrait = Portrait::default();
        }
        if matches!(&self.dropped, Some(Dropped::Portrait(p)) if !p.mine) {
            self.dropped = None;
        }
        st.changes += 1;
        self.forgot += 1;
        self.dirty = true;
    }

    fn set_about(&mut self, path: &str, about: &str) -> bool {
        match self.note_mut(path) {
            Some(note) if !about.is_empty() && note.about != about => {
                note.about = about.to_owned();
                true
            }
            _ => false,
        }
    }

    pub(super) fn changed(&mut self, n: u32) {
        if n > 0 {
            self.state.changes += n;
            self.state.fresh = true;
            self.dirty = true;
        }
        // A note with nothing left in it is gone; one with only 以前 left keeps it.
        self.state.notes.retain(|n| !n.is_empty());
    }

    /// Counts of days long past go.
    pub(super) fn expire(&mut self, day: &str) {
        let Some(today) = day_number(day) else { return };
        let n = self.state.pending.len();
        self.state.pending.retain(|d, _| day_number(d).is_none_or(|d| today - d <= RECENT_DAYS));
        self.dirty |= self.state.pending.len() < n;
    }

    /// The notes for the chat, and whether there is more to them than that, to read with
    /// `memory_read`: what it makes of the user first, then all of the notes, or, where that
    /// would be much (`WHOLE_MAX`), who the user is and how they want things done, the rest by
    /// what each is about, and what was noted since they were last put in order word for word.
    /// `whole`: all of them however much it is, for a model that has no tools to read them with.
    pub(super) fn told(&self, whole: bool) -> (String, bool) {
        let st = &self.state;
        let mut out = Vec::new();
        if !st.portrait.text.is_empty() {
            let part = ai::inner(if st.portrait.mine { "portraitMine" } else { "portrait" });
            out.push(ai::fill(part, &[("{日子}", &st.portrait.day), ("{画像}", &st.portrait.text)]));
        }
        // The latest lines of a note, as many as are told of one; with a model that has tools,
        // the rest are read with them.
        let most = if whole { usize::MAX } else { TOLD_LINES_MAX };
        let in_full = |n: &Note| {
            let earlier = n.lines.len().saturating_sub(most);
            let mut more = String::new();
            if earlier > 0 {
                more += &format!("，另有 {earlier} 行更早的");
            }
            if !whole && !n.before.is_empty() {
                more += &format!("，另有 {} 行以前的", n.before.len());
            }
            format!("{}{}{more}：\n{}", n.path, about(n), dated(&n.lines[earlier..]))
        };
        let first: Vec<&Note> = TOLD_WHOLE.iter().filter_map(|p| self.note(p)).collect();
        let others: Vec<&Note> = st.notes.iter().filter(|n| !TOLD_WHOLE.contains(&n.path.as_str())).collect();
        let cut = first.iter().chain(&others).any(|n| n.lines.len() > most);
        let all: Vec<String> = first.iter().chain(&others).map(|n| in_full(n)).collect();
        let fits = whole || all.iter().map(|n| n.chars().count()).sum::<usize>() <= WHOLE_MAX;
        if whole {
            // The request goes out with all of it every time: up to `WHOLE_HARD_MAX`. Who the
            // user is and how they want things done first, each with room of its own (a third),
            // then the rest in order; a note that doesn't fit is told by its latest lines.
            let mut left = WHOLE_HARD_MAX;
            let mut told = 0;
            for (i, n) in first.iter().chain(&others).enumerate() {
                let room = if i < first.len() { left.min(WHOLE_HARD_MAX / 3) } else { left };
                let Some(text) = latest_within(n, room) else { break };
                left = left.saturating_sub(text.chars().count());
                out.push(text);
                told += 1;
            }
            if told < first.len() + others.len() {
                out.push(format!("（另有 {} 条笔记，太长没有列出）", first.len() + others.len() - told));
            }
        } else if fits {
            out.extend(all);
        } else {
            out.extend_from_slice(&all[..first.len()]);
            let list: Vec<String> = others.iter().map(|n| format!("- {}{}，{} 行", n.path, about(n), n.lines.len())).collect();
            out.push(ai::fill(ai::inner("notesListed"), &[("{目录}", &list.join("\n"))]));
            let mut fresh: Vec<(&str, &str, &str)> = others
                .iter()
                .flat_map(|n| n.lines.iter().filter(|l| l.fresh).map(|l| (l.day.as_str(), n.path.as_str(), l.text.as_str())))
                .collect();
            // The latest last, so that what is noted later goes after it.
            fresh.sort_by_key(|f| f.0);
            let fresh: Vec<String> =
                fresh.iter().skip(fresh.len().saturating_sub(FRESH_MAX)).map(|(_, p, t)| format!("- [{p}] {t}")).collect();
            if !fresh.is_empty() {
                out.push(ai::fill(ai::inner("notesFresh"), &[("{新记的}", &fresh.join("\n"))]));
            }
        }
        let text = if out.is_empty() { "（还什么都没记下）".into() } else { out.join("\n") };
        (text, !fits || cut || st.notes.iter().any(|n| !n.before.is_empty()))
    }

    /// All the lines, numbered from 1, for a model to say what to change by number: the text,
    /// and what each number is (path, text). To put them in order (`tidy`), each with the day
    /// it was noted; to look back at a chat, with what is kept under 以前 too, to be forgotten
    /// if the user asks.
    pub(super) fn numbered(&self, tidy: bool) -> (String, Vec<(String, String)>) {
        let mut text = String::new();
        let mut seen = Vec::new();
        for n in &self.state.notes {
            text += &format!("{}{}\n", n.path, about(n));
            let before = if tidy { &[][..] } else { &n.before[..] };
            for (l, was) in n.lines.iter().map(|l| (l, false)).chain(before.iter().map(|l| (l, true))) {
                seen.push((n.path.clone(), l.text.clone()));
                text += &format!("{}. {}", seen.len(), l.text);
                if tidy && !l.day.is_empty() {
                    text += &format!("（{}）", l.day);
                }
                if was {
                    text += "（以前）";
                }
                text += "\n";
            }
        }
        if seen.is_empty() {
            return ("（还没有）".into(), seen);
        }
        (text.trim_end().to_owned(), seen)
    }

    /// Makes the changes a look back at a chat asks for, by number as in `seen`: forgetting
    /// first, so that what is so now isn't taken along. A line changed or gone since stays as
    /// it is now. `mine`: what the user asked for in the settings (`change`), the lines it
    /// writes theirs. Gives back how many changes it made.
    pub(super) fn apply(&mut self, text: &str, seen: &[(String, String)], day: &str, mine: bool) -> u32 {
        self.apply_made(text, seen, day, mine).total()
    }

    /// `apply`, giving back what it made by kind.
    fn apply_made(&mut self, text: &str, seen: &[(String, String)], day: &str, mine: bool) -> Made {
        let ops = ops(text);
        let at = |i: usize| seen.get(i.wrapping_sub(1));
        let mut made = Made::default();
        for op in &ops {
            if let Op::Drop(ids) = op {
                for (path, old) in ids.iter().filter_map(|i| at(*i)) {
                    let done = self.drop_line(path, old, day);
                    made.dropped += made.note(done, path, None);
                }
            }
        }
        for op in &ops {
            if let Op::Change(i, new) = op {
                if let Some((path, old)) = at(*i) {
                    let done = self.change_line(path, old, new, day, mine);
                    made.changed += made.note(done, path, Some(new));
                }
            }
        }
        for op in &ops {
            if let Op::Add(path, what) = op {
                let done = self.add_line(path, Line { mine, ..Line::new(what, day) });
                made.added += made.note(done, path, Some(what));
            }
        }
        for op in &ops {
            if let Op::About(path, what) = op {
                let done = self.set_about(path, what);
                made.about += made.note(done, path, None);
            }
        }
        self.changed(made.total());
        made
    }

    /// Makes a change the user asked for in words (`change`), as lines they wrote, keeping
    /// what to undo it with.
    pub(super) fn make_change(&mut self, reply: &str, seen: &[(String, String)], day: &str) -> Made {
        let kept = self.kept();
        let made = self.apply_made(reply, seen, day, true);
        if made.total() > 0 {
            self.unchange = Some((kept, self.kept()));
        }
        made
    }

    /// Undoes the last change asked for in words, if nothing changed the notes since: the
    /// notes go back as they were, and what the change forgot with them (what was made of the
    /// user, what to ask) comes back, unless something else changed that since. What it made
    /// is forgotten as any line is, so that tidying under way doesn't keep it.
    pub(super) fn unchange(&mut self) -> bool {
        let Some((before, after)) = self.unchange.take() else { return false };
        if after.notes != self.state.notes {
            return false;
        }
        let st = &mut self.state;
        st.notes = before.notes;
        if st.portrait == after.portrait {
            st.portrait = before.portrait;
        } else if !st.portrait.mine {
            st.portrait = Portrait::default();
        }
        // What the change took away: what was picked or asked since stays.
        let back = |was: Vec<Ask>, left: &[Ask], now: &[Ask]| -> Vec<Ask> {
            was.into_iter().filter(|a| !left.contains(a) && !now.contains(a)).collect()
        };
        let asks = back(before.asks, &after.asks, &st.asks);
        st.asks.extend(asks);
        let asked = back(before.asked, &after.asked, &st.asked);
        st.asked.extend(asked);
        // The latest last, as they were asked.
        st.asked.sort_by(|a, b| a.day.cmp(&b.day));
        // Not about a line that isn't there now.
        let there: Vec<&str> = st.notes.iter().flat_map(|n| n.lines.iter().chain(&n.before)).map(|l| l.text.as_str()).collect();
        st.asks.retain(|a| there.contains(&a.about.as_str()));
        st.asked.retain(|a| there.contains(&a.about.as_str()));
        st.changes += 1;
        self.forgot += 1;
        true
    }

    /// What a change can touch, as it is now (`unchange`).
    pub(super) fn kept(&self) -> Kept {
        let st = &self.state;
        Kept { notes: st.notes.clone(), portrait: st.portrait.clone(), asks: st.asks.clone(), asked: st.asked.clone() }
    }

    /// How many things it knows about the user and their habits.
    fn known_things(&self) -> usize {
        let counts = |n: &&Note| n.path == "关于用户" || n.path.starts_with("习惯/");
        self.state.notes.iter().filter(counts).map(|n| n.lines.len()).sum()
    }

    /// Something to bring up (`topic`): what it picked to ask about when it put the notes in
    /// order, a day apart at least; or, with `wonder`, while it knows little, a question about
    /// the user.
    pub(super) fn topic(&mut self, day: &str, wonder: bool) -> Option<String> {
        let few = self.known_things() < KNOWS_FEW;
        let st = &mut self.state;
        // Those picked a while ago may be over by now.
        let n = st.asks.len();
        st.asks.retain(|a| day_number(&a.day).zip(day_number(day)).is_some_and(|(at, now)| now - at < ASK_DAYS));
        self.dirty |= st.asks.len() < n;
        if !st.asks.is_empty() && st.follow_up.rested(day, 1) {
            let ask = st.asks.remove(0);
            st.follow_up.asked(day);
            st.wondered = false;
            // Not picked again while the line it is about says the same.
            st.asked.push(Ask { day: day.to_owned(), ..ask.clone() });
            let over = st.asked.len().saturating_sub(ASKED_MAX);
            st.asked.drain(..over);
            self.dirty = true;
            return Some(ask.text);
        }
        if !wonder || !few || !st.wonder.rested(day, 3) {
            return None;
        }
        let ask = QUESTIONS.get(st.questions)?;
        st.questions += 1;
        st.wonder.asked(day);
        st.wondered = true;
        self.dirty = true;
        Some(ask.to_string())
    }

    /// Whether the notes are worth a request to put them in order on `day`: once a day at most,
    /// with something changed since the last time, or every few days, for what came due.
    pub(super) fn untidy(&self, day: &str) -> bool {
        let st = &self.state;
        // A try that was turned down counts as one: not asked again the next day for that.
        let last = st.last_dream.as_str().max(st.last_try.as_str());
        if st.notes.is_empty() || last >= day {
            return false;
        }
        let waited = day_number(last).zip(day_number(day)).is_none_or(|(last, now)| now - last >= DREAM_EVERY);
        st.changes > 0 || waited
    }

    /// Makes the changes putting the notes in order asks for, by number as in `seen`; keeps
    /// what it makes of the user and what to ask about. Lines changed or gone since stay as
    /// they are now, and so does what the user wrote. Nothing is taken if most of the lines
    /// would go.
    pub(super) fn tidy(&mut self, text: &str, seen: &[(String, String)], day: &str) -> Result<(), String> {
        let (steps, portrait) = dream_steps(text);
        let at = |i: usize| seen.get(i.wrapping_sub(1));
        let mine: Vec<&(String, String)> =
            seen.iter().filter(|(p, t)| self.note(p).is_some_and(|n| n.lines.iter().any(|l| &l.text == t && l.mine))).collect();
        let asked: Vec<&str> = self.state.asked.iter().map(|a| a.about.as_str()).collect();
        // Each line it names once: two steps on one line would undo each other.
        let mut named = std::collections::BTreeSet::new();
        let mut name =
            |ids: &[usize]| ids.iter().all(|i| at(*i).is_some_and(|l| !mine.contains(&l))) && ids.iter().all(|i| named.insert(*i));
        let steps: Vec<Step> = steps
            .into_iter()
            .filter(|s| match s {
                Step::Merge(ids, _) => name(ids),
                Step::Old(i) | Step::Move(i, _) => name(&[*i]),
                Step::About(..) => true,
                Step::Ask(i, _) => at(*i).is_some_and(|(_, t)| !asked.contains(&t.as_str())),
            })
            .collect();
        let gone: usize = steps
            .iter()
            .map(|s| match s {
                Step::Merge(ids, _) => ids.len() - 1,
                Step::Old(_) | Step::Move(..) => 1,
                _ => 0,
            })
            .sum();
        // It misunderstood: putting things in order doesn't move most of them.
        if gone > 2 && gone * 2 > seen.len() {
            return Err("这次整理要动一大半，没有采用".into());
        }
        // Before the lines change: one put together with others is asked about as what it
        // became (`merge_lines`).
        self.state.asks = steps
            .iter()
            .filter_map(|s| match s {
                Step::Ask(i, text) => {
                    Some(Ask { text: text.chars().take(ASK_MAX).collect(), day: day.to_owned(), about: seen[*i - 1].1.clone() })
                }
                _ => None,
            })
            .take(ASKS_MAX)
            .collect();
        for step in &steps {
            match step {
                Step::Merge(ids, new) => self.merge_lines(&ids.iter().filter_map(|i| at(*i)).collect::<Vec<_>>(), new, day),
                Step::Old(i) => {
                    let (path, old) = &seen[*i - 1];
                    self.put_away(path, old, day);
                }
                Step::Move(i, to) => {
                    let (path, old) = &seen[*i - 1];
                    self.move_line(path, old, to, day);
                }
                Step::About(path, what) => {
                    self.set_about(path, what);
                }
                Step::Ask(..) => {}
            }
        }
        // A note with nothing left in it is gone; one with only 以前 left keeps it.
        self.state.notes.retain(|n| !n.is_empty());
        // What it has gone over is no longer new; what came in meanwhile is.
        let gone_over: Vec<&str> = seen.iter().map(|(_, t)| t.as_str()).collect();
        for line in self.state.notes.iter_mut().flat_map(|n| n.lines.iter_mut()) {
            line.fresh &= !gone_over.contains(&line.text.as_str());
        }
        if let Some(p) = portrait.filter(|_| !self.state.portrait.mine) {
            self.state.portrait = Portrait { text: p.chars().take(PORTRAIT_MAX).collect(), day: day.to_owned(), mine: false };
            // One of the pet's deleted before isn't brought back over it, as with one the user
            // writes (`Edit::Portrait`).
            if matches!(&self.dropped, Some(Dropped::Portrait(p)) if !p.mine) {
                self.dropped = None;
            }
        }
        self.dirty = true;
        Ok(())
    }

    /// Puts the lines `which` (path, text) together into `new`, in the place of the first, as
    /// noted on the latest of their days. Not if any of them changed meanwhile, or they are in
    /// different notes.
    fn merge_lines(&mut self, which: &[&(String, String)], new: &str, day: &str) {
        let path = &which[0].0;
        if new.is_empty() || which.iter().any(|(p, _)| p != path) {
            return;
        }
        let Some(note) = self.note_mut(path) else { return };
        let Some(found) = which.iter().map(|(_, t)| note.lines.iter().position(|l| &l.text == t)).collect::<Option<Vec<usize>>>() else {
            return;
        };
        let latest = found.iter().map(|i| note.lines[*i].day.clone()).max().unwrap_or_default();
        note.lines[found[0]] = Line { text: new.to_owned(), day: latest, ..Line::default() };
        // By place, not by what they say: the new line may say what one of them did.
        let mut rest: Vec<usize> = found[1..].iter().copied().filter(|i| *i != found[0]).collect();
        rest.sort_unstable();
        rest.dedup();
        for i in rest.into_iter().rev() {
            note.lines.remove(i);
        }
        note.updated = day.to_owned();
        // What they said before is what the new line said before, to forget along with it; what
        // is or was asked about them is about it.
        let olds: Vec<&str> = which.iter().map(|(_, t)| t.as_str()).collect();
        for line in self.state.notes.iter_mut().flat_map(|n| n.before.iter_mut()) {
            if olds.contains(&line.became.as_str()) {
                line.became = new.to_owned();
            }
        }
        for ask in self.state.asks.iter_mut().chain(&mut self.state.asked) {
            if olds.contains(&ask.about.as_str()) {
                ask.about = new.to_owned();
            }
        }
    }

    /// Takes the line of `path` that says `old` out, to keep under 以前: it is over.
    pub(super) fn put_away(&mut self, path: &str, old: &str, day: &str) {
        let Some(note) = self.note_mut(path) else { return };
        let Some(i) = note.lines.iter().position(|l| l.text == old) else { return };
        let line = note.lines.remove(i);
        put_before(note, line);
        note.updated = day.to_owned();
    }

    /// Takes the line of `path` that says `old` to the note at `to`, which may be new, keeping
    /// its day.
    fn move_line(&mut self, path: &str, old: &str, to: &str, day: &str) {
        if path == to {
            return;
        }
        let Some(note) = self.note_mut(path) else { return };
        let Some(i) = note.lines.iter().position(|l| l.text == old) else { return };
        let line = note.lines.remove(i);
        note.updated = day.to_owned();
        // Said already there, it is only taken out here.
        if self.add_line(to, line) {
            if let Some(note) = self.note_mut(to) {
                note.updated = day.to_owned();
            }
        }
    }

    pub(super) fn forget(&mut self) {
        self.state = State::default();
        self.dropped = None;
        self.unchange = None;
        self.save();
        // The note early versions kept, which may still be there.
        let note = self.dir.join("note.md");
        for p in store::set_aside(&note).iter().chain(&store::set_aside(&self.dir.join("state.json"))).chain([&note]) {
            store::remove(p);
        }
    }
}

/// A note in full, as the chat is told it, or as many of its latest lines as come to no more
/// than `room` characters, saying how many earlier ones there are. None if not even one fits.
fn latest_within(n: &Note, room: usize) -> Option<String> {
    let head = |earlier: usize| {
        let more = if earlier > 0 { format!("，另有 {earlier} 行更早的") } else { String::new() };
        format!("{}{}{more}：\n", n.path, about(n))
    };
    // From the latest back, each line with its line break.
    let mut size = head(n.lines.len()).chars().count();
    let mut kept = 0;
    for line in n.lines.iter().rev() {
        let one = dated(std::slice::from_ref(line)).chars().count() + 1;
        if size + one > room {
            break;
        }
        size += one;
        kept += 1;
    }
    let earlier = n.lines.len() - kept;
    // A note with no lines (only 以前 left) is its head alone, which has to fit as well.
    (kept > 0 || (n.lines.is_empty() && size <= room)).then(|| format!("{}{}", head(earlier), dated(&n.lines[earlier..])))
}

/// What a note is about, after its name: "（…）", or nothing.
pub(super) fn about(n: &Note) -> String {
    if n.about.is_empty() {
        String::new()
    } else {
        format!("（{}）", n.about)
    }
}

/// Lines as the chat gets them, one under another, each with the day it was noted.
pub(super) fn dated(lines: &[Line]) -> String {
    let day = |l: &Line| if l.day.is_empty() { String::new() } else { format!("（{}）", l.day) };
    lines.iter().map(|l| format!("- {}{}", l.text, day(l))).collect::<Vec<_>>().join("\n")
}

/// What the notes that are one of a kind are about, unless a model says otherwise.
pub(super) fn default_about(path: &str) -> &'static str {
    match path {
        "关于用户" => "用户是谁、做什么",
        "偏好" => "用户希望你怎么说话、怎么做事",
        "我们" => "你们之间的事、共同的梗",
        _ => "",
    }
}

/// Takes out of the notes' 以前 what the line saying `text` said before it changed, and what
/// that said before, and so on, wherever the line was moved since. Gives back all it said,
/// `text` first.
fn forget_before(notes: &mut [Note], text: &str) -> Vec<String> {
    let mut said = vec![text.to_owned()];
    let mut next = 0;
    while let Some(text) = said.get(next).cloned() {
        next += 1;
        for note in notes.iter_mut() {
            let (was, kept): (Vec<Line>, Vec<Line>) = note.before.drain(..).partition(|l| l.became == text);
            note.before = kept;
            said.extend(was.into_iter().map(|l| l.text));
        }
    }
    said
}

/// Keeps `line` under the note's 以前, as many of them as are kept.
pub(super) fn put_before(note: &mut Note, line: Line) {
    note.before.push(line);
    let over = note.before.len().saturating_sub(BEFORE_MAX);
    note.before.drain(..over);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::testing::*;

    #[test]
    fn what_the_model_writes_changes_the_notes() {
        let mut s = store_in("ops");
        let text = "加 关于用户：在做独立游戏\n- 加 习惯/作息：常熬夜，提过一次\n说明 习惯/作息：几点睡、几点起\n加 别的：随便\n我们聊得很开心\n加 在忙/搬家：无";
        assert_eq!(look_back(&mut s, text, TODAY), 3);
        assert_eq!(notes(&s), ["关于用户: 在做独立游戏", "习惯/作息: 常熬夜，提过一次"]);
        assert_eq!((s.state.notes[0].about.as_str(), s.state.notes[1].about.as_str()), ("用户是谁、做什么", "几点睡、几点起"));
        // By number: 1 is the first line, 2 the next.
        assert_eq!(look_back(&mut s, "改 2：常熬夜到两点\n加 习惯/作息：常熬夜到两点。\n加 关于用户：在做独立游戏", "2026-12-05"), 1);
        assert_eq!(notes(&s)[1], "习惯/作息: 常熬夜到两点");
        let was = &s.state.notes[1].before;
        assert_eq!((was.len(), was[0].text.as_str(), was[0].day.as_str()), (1, "常熬夜，提过一次", TODAY));
        // Forgetting first: what is said again in the same go stays; a note with nothing left goes.
        assert_eq!(look_back(&mut s, "删 1\n加 关于用户：在做手机游戏\n删 2", TODAY), 3);
        assert_eq!(notes(&s), ["关于用户: 在做手机游戏"]);
        // Numbers that are no line, and lines changed since it looked, are left alone.
        let (_, seen) = s.numbered(false);
        s.state.notes[0].lines[0].text = "改过了".into();
        assert_eq!(s.apply("改 1：别的\n删 1\n删 9\n改 0：x", &seen, TODAY, false), 0);
        assert_eq!(notes(&s), ["关于用户: 改过了"]);
        assert!(s.state.changes > 0 && s.state.fresh);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn the_chat_is_told_all_the_notes_while_they_are_few() {
        let mut s = store_in("told");
        assert_eq!(s.told(false), ("（还什么都没记下）".into(), false));
        let noted = "加 习惯/作息：常熬夜\n说明 习惯/作息：几点睡\n加 偏好：回答先给结论\n加 关于用户：在做独立游戏";
        look_back(&mut s, noted, "2026-12-01");
        // Who they are and how they want things done first; each line with its day.
        let all = "关于用户（用户是谁、做什么）：\n- 在做独立游戏（2026-12-01）\n偏好（用户希望你怎么说话、怎么做事）：\n\
                   - 回答先给结论（2026-12-01）\n习惯/作息（几点睡）：\n- 常熬夜（2026-12-01）";
        assert_eq!(s.told(false), (all.into(), false));
        // What was so before is there to be read, for a model that can.
        look_back(&mut s, "改 1：常熬夜到两点", "2026-12-02");
        let (told, more) = s.told(false);
        assert!(told.ends_with("习惯/作息（几点睡），另有 1 行以前的：\n- 常熬夜到两点（2026-12-02）") && more, "{told}");
        assert!(!s.told(true).0.contains("以前的"));
        // What it makes of the user goes before all of them.
        s.state.portrait = Portrait { text: "在做独立游戏的人。".into(), day: "2026-12-02".into(), mine: false };
        let told = s.told(false).0;
        assert!(told.starts_with("你眼里的用户（2026-12-02 整理笔记时写的，和笔记不一样时以笔记为准）：\n在做独立游戏的人。\n关于用户"));
        s.state.portrait.mine = true;
        assert!(s.told(false).0.starts_with("你眼里的用户（用户自己写的）：\n在做独立游戏的人。\n关于用户"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn what_the_chat_is_told_of_the_notes_has_a_limit() {
        let mut s = store_in("toldlimit");
        let many = |path: &str, n: usize| (0..n).map(|i| format!("加 {path}：第 {i} 件")).collect::<Vec<_>>().join("\n");
        look_back(&mut s, &many("关于用户", TOLD_LINES_MAX + 5), TODAY);
        // The latest of those told word for word, and the rest to read.
        let (told, more) = s.told(false);
        assert!(more && told.contains("，另有 5 行更早的：\n- 第 5 件（") && !told.contains("第 4 件"), "{told}");
        // All of them for a model without tools, as far as a request can hold.
        assert!(s.told(true).0.contains("- 第 0 件"));
        for i in 0..60 {
            let lines: Vec<String> = (0..30).map(|j| format!("加 习惯/杂{i}：{i}-{j}{}", "长".repeat(60))).collect();
            look_back(&mut s, &lines.join("\n"), TODAY);
        }
        let whole = s.told(true).0;
        assert!(whole.chars().count() <= WHOLE_HARD_MAX + 100 && whole.starts_with("关于用户"), "{}", whole.chars().count());
        assert!(whole.ends_with("条笔记，太长没有列出）"), "{whole}");
        // Who they are and their wishes, however long, both get told by their latest lines.
        let long = |path: &str| (0..200).map(|i| format!("加 {path}：{i}{}", "长".repeat(90))).collect::<Vec<_>>().join("\n");
        look_back(&mut s, &long("关于用户"), TODAY);
        look_back(&mut s, &long("偏好"), TODAY);
        let whole = s.told(true).0;
        assert!(whole.chars().count() <= WHOLE_HARD_MAX + 100, "{}", whole.chars().count());
        for path in ["关于用户（", "偏好（"] {
            let note = &whole[whole.find(path).unwrap()..];
            assert!(note.split_once('：').unwrap().0.contains("行更早的") && note.contains("- 199长"), "{whole}");
        }
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn a_note_with_only_what_was_before_has_to_fit_too() {
        let empty = Note { path: "在忙/搬家".into(), before: vec![Line::new("在找房子", TODAY)], ..Note::default() };
        let head = latest_within(&empty, usize::MAX).unwrap();
        assert_eq!(head, "在忙/搬家：\n");
        assert_eq!(latest_within(&empty, head.chars().count()), Some(head.clone()));
        assert_eq!(latest_within(&empty, head.chars().count() - 1), None);
        // Near the limit, after a note that took almost all the room: no more is told than fits.
        let mut s = store_in("toldempty");
        let lines: Vec<String> = (0..400).map(|i| format!("加 习惯/杂：{i}{}", "长".repeat(40))).collect();
        look_back(&mut s, &lines.join("\n"), TODAY);
        for i in 0..20 {
            s.state.notes.push(Note { path: format!("在忙/旧事{i}"), ..empty.clone() });
        }
        let whole = s.told(true).0;
        assert!(whole.chars().count() <= WHOLE_HARD_MAX + 100, "{}", whole.chars().count());
        assert!(whole.ends_with("条笔记，太长没有列出）"), "{whole}");
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn with_many_notes_the_chat_is_told_the_rest_by_name() {
        let mut s = store_in("toldmany");
        let many: Vec<String> = (0..50).map(|i| format!("加 习惯/杂：{i}{}", "长".repeat(90))).collect();
        let noted = "加 关于用户：在做独立游戏\n加 偏好：回答先给结论\n加 习惯/作息：常熬夜\n说明 习惯/作息：几点睡\n";
        look_back(&mut s, &(noted.to_owned() + &many.join("\n")), "2026-12-01");
        let (_, seen) = s.numbered(true);
        s.tidy("无", &seen, "2026-12-02").unwrap();
        // Noted the day they were put in order, after it: new all the same.
        look_back(&mut s, "加 人/妈妈：住在老家", "2026-12-02");
        let (told, more) = s.told(false);
        assert!(more && told.contains("- 在做独立游戏（2026-12-01）\n") && told.contains("- 回答先给结论（2026-12-01）\n"));
        assert!(told.contains("- 习惯/作息（几点睡），1 行\n- 习惯/杂，50 行\n") && !told.contains("常熬夜"), "{told}");
        // What was noted since the notes were last put in order, word for word.
        assert!(told.ends_with("上次整理以后新记的：\n- [人/妈妈] 住在老家"), "{told}");
        // Without tools to read them with, all of them.
        let whole = s.told(true).0;
        assert!(whole.contains("习惯/作息（几点睡）：\n- 常熬夜") && !whole.contains("memory_read") && !whole.contains("新记的"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn old_cards_become_notes() {
        let mut s = store_in("migrate");
        let card = |kind: &str, text: &str, due: &str| OldCard { kind: kind.into(), text: text.into(), day: TODAY.into(), due: due.into() };
        s.state.cards = vec![
            card("rule", "要命令时：只给命令", ""),
            card("about", "养了只猫", ""),
            card("plan", "面试", "2026-12-08"),
            card("recent", "在加班", ""),
            card("us", "一起熬过夜", ""),
        ];
        s.migrate();
        assert!(s.state.cards.is_empty());
        assert_eq!(notes(&s), ["偏好: 要命令时：只给命令", "关于用户: 养了只猫", "在忙/近况: 12-08 面试 | 在加班", "我们: 一起熬过夜"]);
        // The chat was told all of them already: none is new to it.
        assert!(s.state.notes.iter().all(|n| !n.about.is_empty() && n.lines.iter().all(|l| l.day == TODAY && !l.fresh)));
        // Written down as notes, and nothing of the cards.
        written(&mut s);
        let saved = std::fs::read_to_string(s.dir.join("state.json")).unwrap();
        assert!(saved.contains("在加班") && !saved.contains("\"cards\""));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn what_a_change_deletes_is_marked_once_a_note() {
        let mut s = store_in("dropmade");
        look_back(&mut s, "加 习惯/吃：爱喝茶\n加 习惯/吃：不吃辣\n加 习惯/吃：爱吃甜", TODAY);
        let (_, seen) = s.numbered(false);
        let made = s.make_change("删 1 2", &seen, TODAY);
        assert_eq!(made, Made { dropped: 2, notes: vec!["习惯/吃".into()], ..Made::default() });
        assert_eq!(notes(&s), ["习惯/吃: 爱吃甜"]);
        // Undone, and once it is, not again.
        assert!(s.unchange());
        assert!(!s.unchange());
        assert_eq!(notes(&s), ["习惯/吃: 爱喝茶 | 不吃辣 | 爱吃甜"]);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn what_the_user_asks_for_in_the_settings_is_theirs() {
        let mut s = store_in("change");
        look_back(&mut s, "加 习惯/吃：爱喝茶\n加 习惯/吃：不吃辣", TODAY);
        let (_, seen) = s.numbered(false);
        let made = s.make_change("改 1：爱喝绿茶\n加 人/妈妈：住在老家\n说明 人/妈妈：妈妈的事", &seen, TODAY);
        let strings = |l: &[&str]| l.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let (notes_made, lines_made) = (strings(&["习惯/吃", "人/妈妈"]), strings(&["爱喝绿茶", "住在老家"]));
        assert_eq!(made, Made { added: 1, changed: 1, about: 1, notes: notes_made, lines: lines_made, ..Made::default() });
        let lines: Vec<(&str, bool)> = s.state.notes.iter().flat_map(|n| n.lines.iter().map(|l| (l.text.as_str(), l.mine))).collect();
        assert_eq!(lines, [("爱喝绿茶", true), ("不吃辣", false), ("住在老家", true)]);
        // Misread, it can be undone, what it forgot too; but not what was asked since.
        let ask = |text: &str, about: &str| Ask { text: text.into(), day: TODAY.into(), about: about.into() };
        s.state.portrait.text = "爱喝茶的人。".into();
        s.state.asks = vec![ask("还吃辣吗？", "不吃辣"), ask("妈妈好吗？", "住在老家")];
        let before = s.state.notes.clone();
        let (_, seen) = s.numbered(false);
        assert_eq!(s.make_change("删 1\n删 2", &seen, TODAY).dropped, 2);
        assert!(s.state.notes.len() == 1 && s.state.portrait.text.is_empty() && s.state.asks.len() == 1);
        s.state.asks.clear();
        s.state.asked = vec![ask("妈妈好吗？", "住在老家")];
        let forgot = s.forgot;
        assert!(s.unchange());
        assert!(s.state.notes == before && s.state.portrait.text == "爱喝茶的人。" && s.forgot > forgot);
        let asks: Vec<&str> = s.state.asks.iter().map(|a| a.text.as_str()).collect();
        assert_eq!((asks, s.state.asked.len()), (vec!["还吃辣吗？"], 1));
        // Not once something else changed the notes since.
        // (3 is what 1 said before, under 以前.)
        let (_, seen) = s.numbered(false);
        assert_eq!(s.make_change("删 4", &seen, TODAY).dropped, 1);
        look_back(&mut s, "加 我们：一起熬过夜", TODAY);
        assert!(!s.unchange());
        assert_eq!(notes(&s), ["习惯/吃: 爱喝绿茶 | 不吃辣", "我们: 一起熬过夜"]);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn forgetting_a_line_forgets_all_that_is_kept_of_it() {
        let mut s = store_in("forget");
        let noted = "加 习惯/作息：常熬夜\n加 习惯/作息：午睡\n加 关于用户：在做独立游戏\n加 我们：一起修过 bug\n加 我们：一起熬过夜";
        look_back(&mut s, noted, "2026-12-01");
        look_back(&mut s, "改 1：常熬夜到一点", "2026-12-02");
        // Moved to another note, then put together with a line there, and asked about.
        let (_, seen) = s.numbered(true);
        s.tidy("移 1 → 关于用户", &seen, "2026-12-03").unwrap();
        let (_, seen) = s.numbered(true);
        let text = "并 2 3：在做独立游戏，常熬夜到一点\n== 画像\n做游戏、常熬夜的人。\n问 3：最近还熬夜吗？\n问 2：游戏做得怎样？";
        s.tidy(text, &seen, "2026-12-04").unwrap();
        assert_eq!(s.topic("2026-12-05", false).as_deref(), Some("最近还熬夜吗？"));
        assert_eq!(notes(&s)[1], "关于用户: 在做独立游戏，常熬夜到一点");
        // Forgotten: what it said before goes, in the note it was moved from too, and so do
        // what was asked about it, what is to be, and what was made of the user.
        // Numbered with what is under 以前: 2 is "常熬夜", 3 the line it became part of.
        let forgot = s.forgot;
        assert_eq!(look_back(&mut s, "删 3", "2026-12-06"), 1);
        assert_eq!(notes(&s), ["习惯/作息: 午睡", "我们: 一起修过 bug | 一起熬过夜"]);
        // So a tidy asked for before it is not taken.
        assert!(s.forgot > forgot);
        let st = &s.state;
        assert!(st.notes.iter().all(|n| n.before.is_empty()) && st.asks.is_empty() && st.asked.is_empty() && st.portrait.text.is_empty());
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn putting_lines_together_as_one_of_them_keeps_it() {
        let mut s = store_in("merge");
        look_back(&mut s, "加 习惯/作息：常熬夜\n加 习惯/作息：早上起不来\n加 习惯/作息：常熬夜到两点", "2026-12-01");
        let (_, seen) = s.numbered(true);
        s.tidy("并 1 3：常熬夜到两点", &seen, TODAY).unwrap();
        assert_eq!(notes(&s), ["习惯/作息: 常熬夜到两点 | 早上起不来"]);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn days_from_a_clock_set_ahead_are_let_go() {
        let mut s = store_in("ahead");
        let st = &mut s.state;
        (st.bond.last_day, st.last_dream, st.wonder.day) = ("2099-01-01".into(), "2099-01-01".into(), TODAY.into());
        st.pending.insert("2099-01-01".into(), Day { rough: 1, ..Day::default() });
        s.migrate();
        let st = &s.state;
        assert!(st.bond.last_day.is_empty() && st.last_dream.is_empty() && st.pending.is_empty() && s.dirty);
        // A day that may be today somewhere stays.
        assert_eq!(st.wonder.day, TODAY);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn counts_of_days_long_past_go() {
        let mut s = store_in("expire");
        s.state.pending.insert(TODAY.into(), Day { rough: 1, ..Day::default() });
        s.expire("2026-12-18");
        assert_eq!(s.state.pending.len(), 1);
        s.expire("2026-12-19");
        assert!(s.state.pending.is_empty());
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn it_asks_less_when_nobody_answers_and_stops_once_it_knows() {
        let mut s = store_in("wonder");
        let asked = |s: &mut Store, day: &str| s.topic(day, true).is_some();
        assert!(asked(&mut s, "2026-12-01") && !asked(&mut s, "2026-12-03") && asked(&mut s, "2026-12-04"));
        // Twice unanswered: twice as long; three times: two weeks.
        assert!(!asked(&mut s, "2026-12-07") && asked(&mut s, "2026-12-10"));
        assert!(!asked(&mut s, "2026-12-20") && asked(&mut s, "2026-12-24"));
        let things: Vec<String> = (0..KNOWS_FEW).map(|i| format!("加 习惯/杂：第 {i} 件")).collect();
        look_back(&mut s, &things.join("\n"), TODAY);
        assert!(!asked(&mut s, "2027-01-30"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn putting_notes_in_order_adds_nothing_new() {
        let mut s = store_in("tidy");
        let noted = "加 关于用户：在做独立游戏\n加 关于用户：用 Godot\n加 在忙/近况：12-01 面试\n加 在忙/近况：不吃香菜\n\
                     加 在忙/搬家：月底搬家\n加 我们：一起熬过夜\n加 我们：一起修过 bug";
        look_back(&mut s, noted, "2026-12-01");
        let (_, seen) = s.numbered(true);
        let text = "并 1 2：在用 Godot 做独立游戏\n旧 3\n移 4 → 习惯/吃\n== 画像\n在做独立游戏的人。\n问 5：搬家顺利吗？\n问 1：a\n问 2：b";
        s.tidy(text, &seen, TODAY).unwrap();
        let tidied = [
            "关于用户: 在用 Godot 做独立游戏",
            "在忙/近况: ",
            "在忙/搬家: 月底搬家",
            "我们: 一起熬过夜 | 一起修过 bug",
            "习惯/吃: 不吃香菜",
        ];
        assert_eq!(notes(&s), tidied);
        // Put away as over, its only line is kept under 以前, and the note with it.
        let recent = s.note("在忙/近况").unwrap();
        assert_eq!(recent.before.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["12-01 面试"]);
        // Moved and put together, as noted on the day they were.
        assert!(s.state.notes.iter().all(|n| n.lines.iter().all(|l| l.day == "2026-12-01")));
        assert_eq!((s.state.portrait.text.as_str(), s.state.portrait.day.as_str()), ("在做独立游戏的人。", TODAY));
        let asks: Vec<&str> = s.state.asks.iter().map(|a| a.text.as_str()).collect();
        assert_eq!(asks, ["搬家顺利吗？", "a"]);
        // A line named twice is taken once; lines of different notes aren't put together; one
        // changed meanwhile stays as it is now. What to ask is picked anew, not what was asked.
        assert_eq!(s.topic("2026-12-05", false).as_deref(), Some("搬家顺利吗？"));
        let (_, seen) = s.numbered(true);
        s.state.notes[4].lines[0].text = "改过了".into();
        s.tidy("并 1 2：x\n旧 1\n旧 5\n问 2：搬家顺利吗？\n问 3：熬夜还多吗？", &seen, TODAY).unwrap();
        assert_eq!(notes(&s)[..4], tidied[..4]);
        assert_eq!(notes(&s)[4], "习惯/吃: 改过了");
        let asks: Vec<&str> = s.state.asks.iter().map(|a| a.text.as_str()).collect();
        assert!(s.state.portrait.text == "在做独立游戏的人。" && asks == ["熬夜还多吗？"]);
        // Most of it moved is a misunderstanding.
        let (_, seen) = s.numbered(true);
        let before = notes(&s);
        assert!(s.tidy("旧 1\n旧 2\n移 3 → 习惯/玩", &seen, TODAY).is_err());
        assert_eq!(notes(&s), before);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn notes_are_put_in_order_when_changed_or_every_few_days() {
        let mut s = store_in("untidy");
        assert!(!s.untidy(TODAY));
        look_back(&mut s, "加 我们：一起熬过夜", "2026-12-01");
        assert!(s.untidy(TODAY));
        (s.state.changes, s.state.last_dream) = (0, "2026-12-03".into());
        assert!(!s.untidy(TODAY) && !s.untidy("2026-12-05") && s.untidy("2026-12-06"));
        s.state.changes = 1;
        assert!(!s.untidy("2026-12-03") && s.untidy(TODAY));
        // Turned down: not asked again the next day for nothing new.
        (s.state.changes, s.state.last_dream, s.state.last_try) = (0, "2026-11-20".into(), TODAY.into());
        assert!(!s.untidy("2026-12-05") && s.untidy("2026-12-07"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn it_asks_what_it_picked_while_that_is_fresh() {
        let mut s = store_in("asks");
        let ask = |text: &str| Ask { text: text.into(), day: "2026-12-01".into(), about: text.into() };
        s.state.asks = vec![ask("a"), ask("b"), ask("c")];
        assert_eq!(s.topic("2026-12-02", false).as_deref(), Some("a"));
        // A day apart; and a few days on, it is over.
        assert_eq!(s.topic("2026-12-02", false), None);
        assert_eq!(s.topic("2026-12-03", false).as_deref(), Some("b"));
        assert_eq!(s.topic(TODAY, false), None);
        assert!(s.state.asks.is_empty() && !s.state.wondered);
        // Kept as asked, not to be picked again.
        let asked: Vec<(&str, &str)> = s.state.asked.iter().map(|a| (a.about.as_str(), a.day.as_str())).collect();
        assert_eq!(asked, [("a", "2026-12-02"), ("b", "2026-12-03")]);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }
}
