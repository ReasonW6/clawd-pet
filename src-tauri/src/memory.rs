//! What the pet remembers, with both the AI chat and memory turned on. All of it lives in
//! `~/.clawd-pet/memory/state.json`: notes on topics, the way Claude keeps its memory (who the
//! user is, how they want it to talk and do things, their habits and tastes, what they are
//! busy with, the people around them, and the two of them), every line something the user
//! said; how long they have known each other (`Bond`); and what happened lately, as counts by
//! day (`pending`).
//!
//! The chat is told all of the notes while they are few. With more of them, those about the
//! user and their wishes in full, and the rest by what each is about, to read when it needs
//! them (`read`, the chat's `memory_read`); a model without tools is told all of them either
//! way. Once a chat closes, it is gone over once for what to
//! remember (`reflect`): asked where the chat left off, with the chat's own start that the
//! provider has cached; or, where the chat looked at the screen or went online, with only what
//! the user said, so that nothing read there is taken for something they said. The model
//! answers with changes to make by line number, not with the notes written again.
//!
//! Asleep, the pet goes over all of them now and then (`dream`): what says one thing is put
//! together and what is over put away, nothing new added; then it picks what to ask about in
//! the days to come (`topic`), and writes what it makes of the user in a paragraph, which the
//! chat is told first (`Portrait`), unless the user wrote that themselves.
//!
//! Nothing of a conversation is stored as it was said, and events only carry counts,
//! durations and project folder names. Days start at 05:00 (a night's work belongs to
//! the day before); the front end works the day out, as "YYYY-MM-DD", and sends it along.

use crate::ai;
use crate::config::Config;
use crate::lock::Locked;
use crate::log::OrLog;
use crate::store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{AppHandle, Emitter};

/// Milestones in how long they have known each other: (days, id, what the pet says).
const MILESTONES: &[(i64, &str, &str)] = &[
    (7, "week", "我们认识一周啦～"),
    (30, "month", "认识一个月啦！以后也请多关照～"),
    (100, "day100", "今天是我们认识的第 100 天！🎉"),
    (365, "year", "我们认识一整年啦！🎂"),
];

/// The kinds of note that are one note each: who the user is, how they want the pet to talk
/// and do things, and the two of them.
const SINGLE: [&str; 3] = ["关于用户", "偏好", "我们"];
/// The kinds that are many notes, one per thing after the slash: "习惯/作息".
const MANY: [&str; 3] = ["习惯", "在忙", "人"];
/// The notes the chat is told word for word however many there are; the rest it reads when it
/// needs them.
const TOLD_WHOLE: [&str; 2] = ["关于用户", "偏好"];
/// It is told all of them word for word while together they are no more than this, in
/// characters: reading one takes it another request, with the whole chat in it again.
const WHOLE_MAX: usize = 4000;
/// What the settings page calls what the pet makes of the user, where notes go by their path.
const PORTRAIT: &str = "#portrait";

/// How long a line is, at most, in characters, and a note's name after the slash.
const LINE_MAX: usize = 100;
const NAME_MAX: usize = 12;
/// Lines kept under a note's 以前, the latest.
const BEFORE_MAX: usize = 20;
/// Lines noted since the last tidying that the chat is told word for word, the latest.
const FRESH_MAX: usize = 30;
/// Days the counts of a day are kept.
const RECENT_DAYS: i64 = 14;

/// What the pet asks while it knows little about the user, in this order, each once.
const QUESTIONS: &[&str] = &[
    "你写代码的时候听歌吗？",
    "你最近在忙什么大事呀？",
    "你是咖啡派还是茶派？",
    "你家里养小动物吗？",
    "周末你喜欢怎么过？",
    "你几点的时候最有精神？",
    "有什么吃的你绝对不碰？",
    "你平时玩什么游戏？",
    "你最喜欢哪个季节？",
    "最近看的剧或者书，哪个最好看？",
];
/// It asks while it knows fewer things than this about the user and their habits.
const KNOWS_FEW: usize = 8;

/// Days between putting the notes in order with nothing changed: what came due is picked to
/// ask about then.
const DREAM_EVERY: i64 = 3;
/// What the pet makes of the user, at most, in characters; and what the user writes of
/// themselves in its place (settings.js says so as they write): it goes at the start of every
/// chat, as the notes do, so it can't be as long as they like.
const PORTRAIT_MAX: usize = 400;
const PORTRAIT_MINE_MAX: usize = 2000;
/// Things to ask about picked at once, at most; days they are good for; and as long as one is.
const ASKS_MAX: usize = 2;
const ASK_DAYS: i64 = 3;
const ASK_MAX: usize = 60;
/// Things asked about that are kept, so as not to be picked again.
const ASKED_MAX: usize = 30;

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
    text: String,
    day: String,
    /// Noted since the notes were last put in order: the chat is told it word for word.
    #[serde(skip_serializing_if = "is_false")]
    fresh: bool,
    /// Written by the user in the settings: not changed, put together, moved or put away by
    /// itself; only forgotten when the user says so.
    #[serde(skip_serializing_if = "is_false")]
    mine: bool,
    /// Under 以前: the line that took its place, if one did, so that forgetting that one
    /// forgets this too.
    #[serde(skip_serializing_if = "String::is_empty")]
    became: String,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Line {
    /// Just noted down on `day`.
    fn new(text: &str, day: &str) -> Self {
        Line { text: text.to_owned(), day: day.to_owned(), fresh: true, ..Line::default() }
    }
}

/// A note on one topic: `path` is one of `SINGLE`, or one of `MANY` with a name after a
/// slash.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    path: String,
    /// What it is about, in a sentence: all the chat is told of most notes.
    about: String,
    lines: Vec<Line>,
    /// Lines that were so once: changed since, or put away as over.
    before: Vec<Line>,
    /// The day it last changed.
    updated: String,
}

impl Note {
    /// Nothing in it, and nothing under 以前 either: a note put away as over keeps what it
    /// said there.
    fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.before.is_empty()
    }
}

/// What the pet makes of the user, in a paragraph, and the day it was written. `mine`: by the
/// user, in the settings; only they change it from then on.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Portrait {
    #[serde(rename = "portrait")]
    text: String,
    #[serde(rename = "portraitDay")]
    day: String,
    #[serde(rename = "portraitMine", skip_serializing_if = "is_false")]
    mine: bool,
}

/// A card of the versions before notes, read once to turn into lines (`Store::migrate`).
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct OldCard {
    kind: String,
    text: String,
    day: String,
    due: String,
}

/// Something the pet asks about by itself: when it last did, and how often in a row nobody
/// answered since.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Asked {
    day: String,
    ignored: u32,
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

    fn asked(&mut self, day: &str) {
        self.day = day.to_owned();
        self.ignored += 1;
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct State {
    bond: Bond,
    /// What happened lately, by day.
    pending: BTreeMap<String, Day>,
    notes: Vec<Note>,
    /// Kept by versions before notes: turned into notes when read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cards: Vec<OldCard>,
    /// Changes to the notes since they were last put in order.
    changes: u32,
    /// Something new since it last dreamed.
    fresh: bool,
    /// The day the notes were last put in order.
    last_dream: String,
    /// The day they were last asked to be, whatever came of it.
    last_try: String,
    /// When they were last put in order, in ms since the epoch (0: not since this was kept).
    last_tidied: u64,
    /// Why remembering or putting in order failed the last time, until it works.
    last_error: String,
    /// Written when the notes are put in order, or by the user.
    #[serde(flatten)]
    portrait: Portrait,
    /// What it means to ask about by itself, picked when the notes are put in order.
    asks: Vec<Ask>,
    /// Those it asked lately, the latest last, with the day it did.
    asked: Vec<Ask>,
    follow_up: Asked,
    wonder: Asked,
    /// The last thing it asked was one of `QUESTIONS`, not one of `asks`.
    wondered: bool,
    /// `QUESTIONS` asked so far.
    questions: usize,
}

/// Something to ask about by itself (`topic`), the day it was picked, and the line it is
/// about.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Ask {
    text: String,
    day: String,
    about: String,
}

struct Store {
    dir: PathBuf,
    state: State,
    /// Something changed since it was last written.
    dirty: bool,
    /// What was last deleted in the settings, to bring back.
    dropped: Option<Dropped>,
    /// Lines forgotten since it was loaded: what was asked for with one of them still there
    /// isn't taken.
    forgot: u64,
    /// What the last change the user asked for in words (`change`) touched, as it was before
    /// and after it: to undo it while nothing else has changed the notes since.
    unchange: Option<(Kept, Kept)>,
}

/// Something deleted in the settings.
enum Dropped {
    Note(Note),
    Portrait(Portrait),
}

impl Dropped {
    /// What the settings page knows it by.
    fn path(&self) -> &str {
        match self {
            Dropped::Note(n) => &n.path,
            Dropped::Portrait(_) => PORTRAIT,
        }
    }
}

/// What a change can touch, as it was at one time.
struct Kept {
    notes: Vec<Note>,
    portrait: Portrait,
    asks: Vec<Ask>,
    asked: Vec<Ask>,
}

/// What a look back at a chat, or a change asked for in words, made, by kind; and where, for
/// the settings page to mark: the notes it touched, in the order it did, and the lines it
/// wrote.
#[derive(Clone, Default, Debug, PartialEq, Serialize)]
pub struct Made {
    added: u32,
    changed: u32,
    dropped: u32,
    /// What notes are about.
    about: u32,
    notes: Vec<String>,
    lines: Vec<String>,
}

impl Made {
    fn total(&self) -> u32 {
        self.added + self.changed + self.dropped + self.about
    }

    /// Counts a change to the note at `path` that `done` says was made, writing `line`.
    fn note(&mut self, done: bool, path: &str, line: Option<&str>) -> u32 {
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
struct Open {
    chat: u64,
    /// What it is told. Stays as it was when the chat started (unless everything is
    /// forgotten), so that what the provider has cached of the chat stays good.
    told: Option<ForChat>,
    /// `FORGETS` as the chat began.
    since: u64,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);
static CONFIG: OnceLock<Arc<Mutex<Config>>> = OnceLock::new();
static OPEN: Mutex<Open> = Mutex::new(Open { chat: 0, told: None, since: 0 });
/// Times everything was forgotten: a request that started before then brings nothing back.
static FORGETS: AtomicU64 = AtomicU64::new(0);
/// Tidying from the settings page's button is asked for and not over: the page shows it
/// even if reopened meanwhile, and another click doesn't start a second one.
static MANUAL: AtomicBool = AtomicBool::new(false);

/// Chats gone over and dreams under way: an update's installer would cut them
/// off (update.rs).
static RUNNING: AtomicUsize = AtomicUsize::new(0);

/// Counts in `RUNNING` for as long as it lives.
struct Running;

impl Running {
    fn new() -> Self {
        RUNNING.fetch_add(1, Ordering::SeqCst);
        Running
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A chat being gone over or a dream is under way.
pub fn busy() -> bool {
    RUNNING.load(Ordering::SeqCst) > 0
}

/// Holds `MANUAL` for as long as it lives.
struct Manual;

impl Drop for Manual {
    fn drop(&mut self) {
        MANUAL.store(false, Ordering::SeqCst);
    }
}

fn cfg() -> Config {
    CONFIG.get().map(|c| c.locked().clone()).unwrap_or_default()
}

/// Whether the pet remembers anything.
pub fn on(cfg: &Config) -> bool {
    cfg.ai.enabled && cfg.memory.enabled
}

fn with<R>(f: impl FnOnce(&mut Store) -> R) -> Option<R> {
    STORE.locked().as_mut().map(f)
}

/// Reads what was remembered, at startup.
pub fn load(dir: PathBuf, config: Arc<Mutex<Config>>) {
    let _ = CONFIG.set(config);
    let mut s = Store { state: store::load(&dir.join("state.json")), dir, dirty: false, dropped: None, forgot: 0, unchange: None };
    s.migrate();
    *STORE.locked() = Some(s);
}

impl Store {
    /// Kept dirty if it doesn't go through (a virus scanner holding the file): the next
    /// flush tries again.
    fn save(&mut self) {
        let Ok(text) = serde_json::to_string_pretty(&self.state) else { return };
        self.dirty = store::write(&self.dir.join("state.json"), &text).is_err();
    }

    /// Turns the cards of the versions before notes into lines: rules into how the user wants
    /// things done, plans and how they are doing lately into one note of what is going on.
    /// What landed in the wrong note goes where it belongs when they are next put in order.
    fn migrate(&mut self) {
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

    fn note(&self, path: &str) -> Option<&Note> {
        self.state.notes.iter().find(|n| n.path == path)
    }

    fn note_mut(&mut self, path: &str) -> Option<&mut Note> {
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
    fn forget_line(&mut self, text: &str) {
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

    fn changed(&mut self, n: u32) {
        if n > 0 {
            self.state.changes += n;
            self.state.fresh = true;
            self.dirty = true;
        }
        // A note with nothing left in it is gone; one with only 以前 left keeps it.
        self.state.notes.retain(|n| !n.is_empty());
    }

    /// Counts of days long past go.
    fn expire(&mut self, day: &str) {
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
    fn told(&self, whole: bool) -> (String, bool) {
        let st = &self.state;
        let mut out = Vec::new();
        if !st.portrait.text.is_empty() {
            let part = ai::inner(if st.portrait.mine { "portraitMine" } else { "portrait" });
            out.push(ai::fill(part, &[("{日子}", &st.portrait.day), ("{画像}", &st.portrait.text)]));
        }
        let in_full = |n: &Note| {
            let more = if whole || n.before.is_empty() { String::new() } else { format!("，另有 {} 行以前的", n.before.len()) };
            format!("{}{}{more}：\n{}", n.path, about(n), dated(&n.lines))
        };
        let first: Vec<&Note> = TOLD_WHOLE.iter().filter_map(|p| self.note(p)).collect();
        let others: Vec<&Note> = st.notes.iter().filter(|n| !TOLD_WHOLE.contains(&n.path.as_str())).collect();
        let all: Vec<String> = first.iter().chain(&others).map(|n| in_full(n)).collect();
        let fits = whole || all.iter().map(|n| n.chars().count()).sum::<usize>() <= WHOLE_MAX;
        if fits {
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
        (text, !fits || st.notes.iter().any(|n| !n.before.is_empty()))
    }

    /// All the lines, numbered from 1, for a model to say what to change by number: the text,
    /// and what each number is (path, text). To put them in order (`tidy`), each with the day
    /// it was noted; to look back at a chat, with what is kept under 以前 too, to be forgotten
    /// if the user asks.
    fn numbered(&self, tidy: bool) -> (String, Vec<(String, String)>) {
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
    fn apply(&mut self, text: &str, seen: &[(String, String)], day: &str, mine: bool) -> u32 {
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
    fn make_change(&mut self, reply: &str, seen: &[(String, String)], day: &str) -> Made {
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
    fn unchange(&mut self) -> bool {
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
    fn kept(&self) -> Kept {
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
    fn topic(&mut self, day: &str, wonder: bool) -> Option<String> {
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
    fn untidy(&self, day: &str) -> bool {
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
    fn tidy(&mut self, text: &str, seen: &[(String, String)], day: &str) -> Result<(), String> {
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
    fn put_away(&mut self, path: &str, old: &str, day: &str) {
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

    fn forget(&mut self) {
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

/// What a note is about, after its name: "（…）", or nothing.
fn about(n: &Note) -> String {
    if n.about.is_empty() {
        String::new()
    } else {
        format!("（{}）", n.about)
    }
}

/// Lines as the chat gets them, one under another, each with the day it was noted.
fn dated(lines: &[Line]) -> String {
    let day = |l: &Line| if l.day.is_empty() { String::new() } else { format!("（{}）", l.day) };
    lines.iter().map(|l| format!("- {}{}", l.text, day(l))).collect::<Vec<_>>().join("\n")
}

/// What the notes that are one of a kind are about, unless a model says otherwise.
fn default_about(path: &str) -> &'static str {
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
fn put_before(note: &mut Note, line: Line) {
    note.before.push(line);
    let over = note.before.len().saturating_sub(BEFORE_MAX);
    note.before.drain(..over);
}

/// Writes the state if it changed. Called every couple of seconds and on quitting.
pub fn flush() {
    with(|s| {
        if s.dirty {
            s.save();
        }
    });
}

/// Tells the settings page to show the memory again.
fn changed(app: &AppHandle) {
    app.emit_to("settings", "memory", ()).or_log("emit memory");
}

// ---------------------------------------------------------------- reading what the model says

/// What a text says, without punctuation and the words that only colour it.
fn plain(s: &str) -> String {
    const LEFT_OUT: &str = "，。、；：！？…～“”‘’,;:!?~\"'了呀啊呢吧哦啦的";
    s.to_lowercase().chars().filter(|c| !c.is_whitespace() && !LEFT_OUT.contains(*c)).collect()
}

/// The note a path a model wrote stands for, if it is one of the kinds: a kind that is one
/// note keeps no name after it; one of many without a name is "其他".
fn note_path(raw: &str) -> Option<String> {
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
fn one_line(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if ["无", "没有", "空"].contains(&text.as_str()) {
        return String::new();
    }
    text.chars().take(LINE_MAX).collect()
}

/// A line's number as a model wrote it: "3", "3.", "#3", "第 3 行".
fn number(s: &str) -> Option<usize> {
    let s = s.trim().trim_start_matches(['#', '第', ' ']).trim_end_matches(['.', '。', '条', '行', '号', ' ']);
    s.trim().parse().ok()
}

/// A change to the notes a model asked for.
#[derive(Debug, PartialEq)]
enum Op {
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
fn ops(text: &str) -> Vec<Op> {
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
fn understood(text: &str) -> bool {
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
fn numbers(s: &str) -> Option<Vec<usize>> {
    let ids: Option<Vec<usize>> = s.split([' ', ',', '，', '、', '和']).filter(|x| !x.trim().is_empty()).map(number).collect();
    ids.filter(|ids| !ids.is_empty())
}

/// A step in putting the notes in order that a model asked for.
#[derive(Debug, PartialEq)]
enum Step {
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
fn dream_steps(text: &str) -> (Vec<Step>, Option<String>) {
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

// ---------------------------------------------------------------- dates

/// Days since 1970-01-01 for "YYYY-MM-DD" (Howard Hinnant's days_from_civil).
pub fn day_number(day: &str) -> Option<i64> {
    let mut it = day.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

/// Which day of knowing each other `day` is, counting the first as 1.
fn known(bond: &Bond, day: &str) -> i64 {
    match (day_number(&bond.first_met), day_number(day)) {
        (Some(a), Some(b)) => (b - a + 1).max(1),
        _ => 1,
    }
}

// ---------------------------------------------------------------- events

/// What an event leaves the front end to do.
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    /// Milestones just reached, as what the pet says about them.
    pub celebrate: Vec<String>,
    /// A new day began with the notes to put in order (the pet didn't sleep on them).
    #[serde(skip)]
    pub catch_up: bool,
}

/// Counts something that happened on `day`. Kinds: "day" (just seen), "task" ({ project,
/// minutes }), "rough", "git" (the command's name), "late" ("HH:MM"), "petted",
/// "grumpy", "chat", "holiday" (its name); "answered" when what it brought up got the user
/// to talk.
pub fn event(kind: &str, detail: &Value, day: &str) -> Reply {
    let mut reply = Reply::default();
    if !on(&cfg()) || day_number(day).is_none() {
        return reply;
    }
    with(|s| {
        let st = &mut s.state;
        if st.bond.first_met.is_empty() {
            st.bond.first_met = day.to_owned();
            s.dirty = true;
        }
        if day > st.bond.last_day.as_str() {
            st.bond.last_day = day.to_owned();
            st.bond.days += 1;
            let n = known(&st.bond, day);
            for (at, id, say) in MILESTONES {
                if n >= *at && !st.bond.milestones.contains_key(*id) {
                    st.bond.milestones.insert(id.to_string(), day.to_owned());
                    st.pending.entry(day.to_owned()).or_default().milestones.push(format!("认识满 {at} 天"));
                    reply.celebrate.push(say.to_string());
                }
            }
            s.dirty = true;
            s.expire(day);
            reply.catch_up = s.untidy(day);
        }
        let st = &mut s.state;
        if kind == "answered" {
            let asked = if st.wondered { &mut st.wonder } else { &mut st.follow_up };
            asked.ignored = 0;
            s.dirty = true;
            return;
        }
        // "day" is only the pet starting: nothing to count.
        if !matches!(kind, "task" | "rough" | "git" | "late" | "petted" | "grumpy" | "chat" | "holiday") {
            return;
        }
        st.fresh = true;
        let d = st.pending.entry(day.to_owned()).or_default();
        match kind {
            "task" => {
                let project = detail["project"].as_str().unwrap_or("").trim();
                let minutes = detail["minutes"].as_u64().unwrap_or(0) as u32;
                let e = d.projects.entry(if project.is_empty() { "?".into() } else { project.chars().take(40).collect() }).or_default();
                e[0] += 1;
                e[1] += minutes;
                if minutes >= 5 {
                    d.big += 1;
                }
                st.bond.tasks += 1;
            }
            "rough" => d.rough += 1,
            "git" => *d.git.entry(detail.as_str().unwrap_or("?").chars().take(20).collect()).or_default() += 1,
            "late" => {
                let at = detail.as_str().unwrap_or("");
                if at.len() == 5 && at < "05:00" && at > d.late.as_str() {
                    d.late = at.to_owned();
                }
            }
            "petted" => d.petted += 1,
            "grumpy" => d.grumpy += 1,
            "chat" => {
                d.chats += 1;
                st.bond.chats += 1;
                if st.bond.chats == 1 {
                    st.bond.milestones.insert("first-chat".into(), day.to_owned());
                    d.milestones.push("第一次聊天".into());
                }
            }
            "holiday" => {
                let name = detail.as_str().unwrap_or("").to_owned();
                if !name.is_empty() && !d.holidays.contains(&name) {
                    d.holidays.push(name);
                }
            }
            _ => {}
        }
        s.dirty = true;
    });
    reply
}

/// One day in plain words, for the model; empty for nothing.
fn describe(d: &Day) -> String {
    let mut parts: Vec<String> = Vec::new();
    let turns: u32 = d.projects.values().map(|p| p[0]).sum();
    if turns > 0 {
        let minutes: u32 = d.projects.values().map(|p| p[1]).sum();
        let mut by: Vec<(&String, &[u32; 2])> = d.projects.iter().collect();
        by.sort_by(|a, b| b.1[1].cmp(&a.1[1]).then(b.1[0].cmp(&a.1[0])));
        // "?": not in a project folder of its own (a scratch session, say).
        let names: Vec<String> =
            by.iter().take(4).map(|(k, v)| format!("{} {} 个", if *k == "?" { "零散的" } else { k.as_str() }, v[0])).collect();
        let mut s = format!("用户用 Claude Code 完成了 {turns} 个任务（{}，共约 {minutes} 分钟）", names.join("、"));
        if d.big > 0 {
            s += &format!("，其中 {} 个跑了 5 分钟以上", d.big);
        }
        parts.push(s);
    }
    if d.rough > 0 {
        parts.push(format!("有 {} 个任务不太顺利（报错多或出错中断）", d.rough));
    }
    if !d.git.is_empty() {
        let git: Vec<String> = d.git.iter().map(|(k, n)| format!("{k} {n} 次")).collect();
        parts.push(format!("git {}", git.join("、")));
    }
    if !d.late.is_empty() {
        parts.push(format!("忙到凌晨 {}", d.late));
    }
    if d.chats > 0 {
        parts.push(format!("和你聊了 {} 次天", d.chats));
    }
    if d.petted > 0 {
        parts.push(format!("摸了摸你 {} 次", d.petted));
    }
    if d.grumpy > 0 {
        parts.push(format!("连点惹你生气 {} 次", d.grumpy));
    }
    if !d.holidays.is_empty() {
        parts.push(format!("过了{}", d.holidays.join("、")));
    }
    if !d.milestones.is_empty() {
        parts.push(format!("你们的里程碑：{}", d.milestones.join("、")));
    }
    parts.join("；")
}

// ---------------------------------------------------------------- the chat

/// What a chat is told of memory: what it remembers (with the rest of what stays the same from
/// one chat to the next), how long they have known each other, and the day so far (with what
/// is the chat's own; ai/prompts.rs puts them where they go).
#[derive(Clone, Default)]
pub struct ForChat {
    /// The notes, or a list of them where they are many (`Store::told`); empty with memory off.
    pub notes: String,
    /// There is more to them than that, to read with `memory_read`.
    pub more: bool,
    /// All of them in full, for a model without tools.
    pub whole: String,
    /// Which day of knowing each other it is, and which chat this is.
    pub known: Option<(i64, u32)>,
    /// What happened today, in words; empty for nothing yet.
    pub today: String,
}

/// What chat number `chat` is told of memory, all as it was when the chat started: changes in
/// the settings meanwhile go to the next chat. Nothing with memory off, or with the part of
/// the prompt about it emptied.
pub fn for_chat(chat: u64, day: &str) -> ForChat {
    let cfg = cfg();
    // Emptied (blank counts) is memory left out of the chat.
    if !on(&cfg) || ai::part(&cfg.ai.prompts, "memory").trim().is_empty() {
        return ForChat::default();
    }
    let mut open = OPEN.locked();
    if open.chat != chat {
        *open = Open { chat, told: None, since: FORGETS.load(Ordering::SeqCst) };
    }
    open.told
        .get_or_insert_with(|| {
            with(|s| {
                let st = &s.state;
                // The chat that is starting is counted already: it isn't something that happened
                // today.
                let mut today = st.pending.get(day).cloned().unwrap_or_default();
                today.chats = today.chats.saturating_sub(1);
                let (notes, more) = s.told(false);
                let known = Some((known(&st.bond, day), st.bond.chats.max(1)));
                ForChat { notes, more, whole: s.told(true).0, known, today: describe(&today) }
            })
            .unwrap_or_default()
        })
        .clone()
}

/// The notes called `names`, in full, with what was so before: what the chat's
/// `memory_read` gives back.
pub fn read(names: &[&str]) -> String {
    if !on(&cfg()) {
        return "记忆已经关掉了".into();
    }
    let all = with(|s| {
        let read: Vec<String> = names
            .iter()
            .map(|name| {
                let path = note_path(name).unwrap_or_else(|| name.trim().to_owned());
                match s.note(&path) {
                    Some(n) if n.before.is_empty() => format!("== {}{}\n{}", n.path, about(n), dated(&n.lines)),
                    Some(n) => format!("== {}{}\n{}\n以前：\n{}", n.path, about(n), dated(&n.lines), dated(&n.before)),
                    None => {
                        let have: Vec<&str> = s.state.notes.iter().map(|n| n.path.as_str()).collect();
                        format!("== {name}\n没有这条笔记。有的是：{}", if have.is_empty() { "（还没有）".into() } else { have.join("、") })
                    }
                }
            })
            .collect();
        read.join("\n\n")
    });
    all.unwrap_or_else(|| "现在读不了记忆".into())
}

// ---------------------------------------------------------------- going over a chat

/// A chat, for memory to go over once it closes.
#[derive(Deserialize)]
pub struct ChatLog {
    /// All of it, as it was said.
    pub turns: Vec<ai::Turn>,
    /// The chat looked at the screen or went online, as the front end saw it.
    #[serde(default)]
    pub private: bool,
    /// What the pet said to start the chat, if it did.
    #[serde(default)]
    pub opener: String,
    /// The day, in words.
    #[serde(default)]
    pub today: String,
}

/// What a look back is told about private things, as the user set it.
fn private_rule(cfg: &Config) -> &'static str {
    if cfg.memory.sensitive {
        "健康、信仰这类私事，用户说了就记。"
    } else {
        "健康、信仰、政治、性取向这类私事不记。"
    }
}

const REFUSED_LOOK_BACK: &str = "模型不肯回顾这次聊天";

/// Chat number `chat` closed on `day`: it is gone over once for what to remember. Where it
/// left off, as `last` (its latest turn) went out, with `history` (the chat as it was sent
/// along, ending with a reply): all of that the provider has cached. A chat that looked at
/// the screen or went online is gone over with only what the user said (`log`), so that
/// nothing on a page or the screen is taken for their words. Not if everything was forgotten
/// during it. Failing, it tries once more a minute later.
pub async fn reflect(app: AppHandle, chat: u64, history: Vec<ai::Turn>, log: ChatLog, day: String, last: Option<ai::Last>) {
    let config = cfg();
    if !on(&config) || !config.memory.learn || ai::part(&config.ai.prompts, "memory").trim().is_empty() {
        return;
    }
    if !log.turns.iter().any(|t| t.role == "user" && !t.text.trim().is_empty()) {
        return;
    }
    let forgets = FORGETS.load(Ordering::SeqCst);
    {
        let open = OPEN.locked();
        if open.chat == chat && open.since != forgets {
            return;
        }
    }
    let _running = Running::new();
    let outside = log.private || last.as_ref().is_none_or(|l| l.outside);
    let answered = history.last().is_some_and(|t| t.role == "assistant");
    for again in [false, true] {
        if again {
            let wait = tauri::async_runtime::spawn_blocking(|| std::thread::sleep(std::time::Duration::from_secs(60)));
            wait.await.or_log("wait to go over a chat again");
            if !on(&cfg()) || FORGETS.load(Ordering::SeqCst) != forgets {
                return;
            }
        }
        let Some((listing, seen)) = with(|s| s.numbered(false)) else { return };
        let ask = ai::fill(ai::inner("reflect"), &[("{私事}", private_rule(&config)), ("{笔记}", &listing)]);
        let system = ai::fill(ai::inner("reflectAlone"), &[("{日期}", &log.today), ("{回顾}", &ask)]);
        let answer = match &last {
            Some(last) if !outside && answered => match ai::ask_after(&config.ai, last, &history, &ask).await {
                // Not in the form asked for: the user's instructions or the persona may have
                // won over it. Asked again apart from the chat, with only the user's words.
                Ok(text) if !understood(&text) => ai::complete(&config.ai, &system, &chat_text(&log), REFUSED_LOOK_BACK).await,
                other => other,
            },
            _ => ai::complete(&config.ai, &system, &chat_text(&log), REFUSED_LOOK_BACK).await,
        };
        // Turned off meanwhile.
        if !on(&cfg()) {
            return;
        }
        // Nothing of the reply goes into the error: it is shown, and logged.
        let answer =
            answer.and_then(|text| if understood(&text) { Ok(text) } else { Err("回顾的回复不是要的格式，这次没记下".into()) });
        match answer {
            Ok(text) => {
                // Under the store's lock, as forgetting is.
                with(|s| {
                    if FORGETS.load(Ordering::SeqCst) == forgets {
                        s.state.last_error.clear();
                        s.apply(&text, &seen, &day, false);
                        s.save();
                    }
                });
                changed(&app);
                return;
            }
            Err(e) => fail(&app, e),
        }
    }
}

/// What the user asked for on the memory page, in their own words (`text`): the model writes
/// it as the changes a look back makes, and the lines it writes are the user's. `open`: the
/// note they had open; `today`, the date with its weekday, as the chat is told it, for what
/// they say of days; `day`, the day as memory counts it, for the lines. What it did can be
/// undone (`unchange`) while nothing else has changed the notes since: the model may
/// have misread it, and what it deletes is forgotten. Gives back what it made; nothing of the
/// reply goes into an error, which is shown.
pub async fn change(app: AppHandle, text: String, open: Option<String>, today: String, day: String) -> Result<Made, String> {
    let config = cfg();
    if !on(&config) {
        return Err("记忆没有打开".into());
    }
    let text = text.trim();
    if text.is_empty() {
        return Ok(Made::default());
    }
    let forgets = FORGETS.load(Ordering::SeqCst);
    let _running = Running::new();
    let Some((listing, seen)) = with(|s| s.numbered(false)) else { return Err("记忆还没读进来".into()) };
    let open = open.as_deref().unwrap_or("全部笔记");
    let system = ai::fill(ai::inner("change"), &[("{日期}", &today), ("{打开的}", open), ("{笔记}", &listing)]);
    let reply = ai::complete(&config.ai, &system, text, "模型不肯照这句话改记忆").await?;
    if !understood(&reply) {
        return Err("没看懂要怎么改，换个说法试试".into());
    }
    // Under the store's lock, as forgetting is.
    let made = with(|s| {
        if !on(&cfg()) {
            return Err("记忆关掉了，这次没改".to_owned());
        }
        if FORGETS.load(Ordering::SeqCst) != forgets {
            return Err("期间全部忘掉了，这次没改".to_owned());
        }
        let made = s.make_change(&reply, &seen, &day);
        s.save();
        Ok(made)
    })
    .unwrap_or(Ok(Made::default()))?;
    changed(&app);
    Ok(made)
}

/// Undoes the last change asked for in words (`change`); whether it did: not once something
/// else changed the notes since, or with memory off.
pub fn unchange(app: &AppHandle) -> bool {
    if !on(&cfg()) {
        return false;
    }
    let done = with(|s| {
        let done = s.unchange();
        if done {
            s.save();
        }
        done
    })
    .unwrap_or(false);
    if done {
        changed(app);
    }
    done
}

fn fail(app: &AppHandle, e: String) {
    crate::log::error(format_args!("memory: {}", crate::log::outside(&e)));
    with(|s| {
        s.state.last_error = e;
        s.dirty = true;
    });
    changed(app);
}

/// What of one message of the user's goes into going over a chat, in characters: its start
/// and its end, where what it is about is said. A long text pasted in is material, not
/// something to remember word for word.
const SAID_HEAD: usize = 1000;
const SAID_TAIL: usize = 300;
/// All of a chat that goes, in characters: the latest of it.
const CHAT_CHARS: usize = 12_000;

/// `text`, its middle left out if it is long.
fn ends_of(text: &str) -> String {
    let n = text.chars().count();
    if n <= SAID_HEAD + SAID_TAIL {
        return text.to_owned();
    }
    let head: String = text.chars().take(SAID_HEAD).collect();
    let tail: String = text.chars().skip(n - SAID_TAIL).collect();
    format!("{head}……（中间略去 {} 字）……{tail}", n - SAID_HEAD - SAID_TAIL)
}

/// What the user said in a chat, in lines (the ends of long ones), after what the pet opened
/// it with; the latest `CHAT_CHARS` of it. The pet's replies stay out: they may tell what was
/// on the screen or a page.
fn chat_text(log: &ChatLog) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !log.opener.trim().is_empty() {
        lines.push(format!("你（先开的口）：{}", log.opener.trim()));
    }
    for t in log.turns.iter().filter(|t| t.role == "user") {
        let text = t.text.trim();
        if !text.is_empty() {
            lines.push(format!("用户：{}", ends_of(text)));
        }
    }
    // From the last line back, the first that no longer fits and all before it go.
    let mut room = CHAT_CHARS;
    let too_much = lines.iter().rposition(|l| {
        let n = l.chars().count() + 1;
        let over = n > room;
        room = room.saturating_sub(n);
        over
    });
    lines[too_much.map_or(0, |i| i + 1)..].join("\n")
}

// ---------------------------------------------------------------- dreaming

/// What set a dream off.
#[derive(Clone, Copy, PartialEq)]
pub enum Why {
    /// The first sleep of a night window.
    Night,
    /// The first sleep of a nap window: it only dreams.
    Nap,
    /// A new day began with the notes to put in order (the pet wasn't asleep that night).
    CatchUp,
    /// The settings page's button: goes ahead even with little new.
    Manual,
}

impl Why {
    pub fn parse(s: &str) -> Why {
        match s {
            "nap" => Why::Nap,
            "manual" => Why::Manual,
            _ => Why::Night,
        }
    }
}

/// Tells the main window it starts (or is done) dreaming, for the dream animations.
fn dreaming(app: &AppHandle, on: bool) {
    app.emit_to("main", "dream", on).or_log("emit dream");
}

/// The pet sleeps on the day: with something new to dream about it dreams, and once a day at
/// most the notes are put in order if they need it (`Store::untidy`).
pub async fn dream(app: AppHandle, day: String, why: Why) {
    let config = cfg();
    if !on(&config) {
        return;
    }
    let _running = Running::new();
    let manual = if why == Why::Manual {
        if MANUAL.swap(true, Ordering::SeqCst) {
            return;
        }
        Some(Manual)
    } else {
        None
    };
    let (fresh, ask) = with(|s| {
        s.expire(&day);
        let ask = match why {
            Why::Manual => !s.state.notes.is_empty(),
            Why::Nap => false,
            Why::Night | Why::CatchUp => s.untidy(&day),
        };
        s.dirty |= s.state.fresh;
        (std::mem::take(&mut s.state.fresh), ask)
    })
    .unwrap_or_default();
    if !fresh && !ask {
        return;
    }
    dreaming(&app, true);
    let result = if ask { tidy(&config, &day).await } else { Ok(()) };
    dreaming(&app, false);
    // Before the page hears of it.
    drop(manual);
    match result {
        Err(e) if !e.is_empty() => fail(&app, e),
        _ => changed(&app),
    }
}

/// Has the model go over all the notes once, the way Claude's memory is gone over: lines that
/// say one thing put together, those that are over put away, those in the wrong note moved,
/// nothing new added. It says what to change by line number rather than writing them all
/// again. Then what to ask about in the days to come, and what it makes of the user, unless
/// they wrote that.
async fn tidy(config: &Config, day: &str) -> Result<(), String> {
    let forgets = FORGETS.load(Ordering::SeqCst);
    let Some((listing, seen, portrait, days, forgot)) = with(|s| {
        let (listing, seen) = s.numbered(true);
        (listing, seen, s.state.portrait.clone(), known(&s.state.bond, day), s.forgot)
    }) else {
        return Err(String::new());
    };
    let last = if portrait.text.is_empty() { "（还没写过）" } else { &portrait.text };
    let write = if portrait.mine { String::new() } else { ai::fill(ai::inner("dreamPortrait"), &[("{上次}", last)]) };
    let system = ai::fill(ai::inner("dream"), &[("{日期}", day), ("{天数}", &days.to_string()), ("{画像}", &write)]);
    let text = ai::complete(&config.ai, &system, &listing, "模型不肯做这次整理").await?;
    // Turned off meanwhile.
    if !on(&cfg()) {
        return Err(String::new());
    }
    with(|s| {
        // Something forgotten meanwhile: what it made of the user and would ask about may tell
        // of it. Asked again later, as that is a change.
        if FORGETS.load(Ordering::SeqCst) != forgets || s.forgot != forgot {
            return Err(String::new());
        }
        // Not asked again until something else changes or a few days pass, either way.
        s.state.changes = 0;
        s.state.last_try = day.to_owned();
        s.dirty = true;
        s.tidy(&text, &seen, day)?;
        let st = &mut s.state;
        st.last_dream = day.to_owned();
        st.last_tidied = crate::tray::epoch_ms();
        st.last_error.clear();
        s.save();
        Ok(())
    })
    .unwrap_or(Err(String::new()))
}

// ---------------------------------------------------------------- topics and settings

/// Something to bring up by itself on `day`: what it picked to ask about the last time it put
/// the notes in order, or, with `wonder`, a question about the user while it knows little.
pub fn topic(day: &str, wonder: bool) -> Option<String> {
    let config = cfg();
    if !on(&config) || !config.memory.proactive {
        return None;
    }
    with(|s| s.topic(day, wonder)).flatten()
}

/// Everything the settings page shows.
pub fn snapshot(day: &str) -> Value {
    with(|s| {
        let st = &s.state;
        let mut milestones: Vec<(&String, &String)> = st.bond.milestones.iter().collect();
        milestones.sort_by(|a, b| a.1.cmp(b.1));
        let names: Vec<Value> = milestones
            .iter()
            .map(|(id, day)| {
                let name = match id.as_str() {
                    "first-chat" => "第一次聊天".to_string(),
                    id => MILESTONES.iter().find(|m| m.1 == id).map_or(id.to_string(), |m| format!("认识满 {} 天", m.0)),
                };
                json!({ "name": name, "day": day })
            })
            .collect();
        json!({
            "notes": st.notes,
            "met": !st.bond.first_met.is_empty(),
            "known": known(&st.bond, day),
            "days": st.bond.days,
            "chats": st.bond.chats,
            "tasks": st.bond.tasks,
            "milestones": names,
            "lastDream": st.last_dream,
            "lastTidied": st.last_tidied,
            "lastError": st.last_error,
            "portrait": st.portrait.text,
            "portraitDay": st.portrait.day,
            "portraitMine": st.portrait.mine,
            "dreaming": MANUAL.load(Ordering::SeqCst),
            // What was deleted in the settings that "undo" brings back.
            "undo": s.dropped.as_ref().map(Dropped::path),
            // The last change asked for in words can still be undone.
            "unchange": s.unchange.as_ref().is_some_and(|(_, after)| after.notes == st.notes),
        })
    })
    .unwrap_or(Value::Null)
}

/// What the settings page does to the notes.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Edit {
    /// The note at `path` written over, a thing a line, by the user who saw it say `was`:
    /// lines as they were keep their day, the rest get `day`; lines noted since stay.
    Write {
        path: String,
        lines: Vec<String>,
        #[serde(default)]
        was: Vec<String>,
        day: String,
    },
    /// The note at `path` deleted.
    Drop { path: String },
    /// What the note at `path` said before (以前) forgotten.
    Clear { path: String },
    /// What the pet makes of the user, written by the user on `day`: theirs from then on. Empty,
    /// it is deleted, for the pet to write the next time it puts the notes in order.
    Portrait { text: String, day: String },
    /// Brings back the last one deleted.
    Undo,
    /// Forgets everything: the notes, the bond, the days.
    Forget,
}

pub fn edit(app: &AppHandle, edit: Edit) {
    let forget = matches!(edit, Edit::Forget);
    // Forgetting goes with memory off, too.
    if !on(&cfg()) && !forget {
        return;
    }
    with(|s| {
        if forget {
            FORGETS.fetch_add(1, Ordering::SeqCst);
        }
        s.edit(edit);
    });
    // A change goes to the next chat: the one open goes on with what it was told, and what the
    // provider has cached of it stays good. Forgetting everything is for now, though.
    if forget {
        OPEN.locked().told = None;
    }
    changed(app);
}

impl Store {
    fn edit(&mut self, edit: Edit) {
        match edit {
            Edit::Write { path, lines, was, day } => {
                // One not there yet is started, if it is one of the kinds: one with nothing
                // in it, written in the settings or under a name of the user's.
                if self.note(&path).is_none() {
                    let Some(path) = note_path(&path) else { return };
                    // Not lines there when the user began and gone since (forgotten in a chat
                    // meanwhile, and the note with them): left as the chat left them.
                    let texts: Vec<String> = lines.iter().map(|l| one_line(l)).filter(|l| !l.is_empty() && !was.contains(l)).collect();
                    // Named as one that is there (with spaces or marks around the name): what
                    // was written goes after what it has.
                    if let Some(note) = self.note(&path) {
                        let mut all: Vec<String> = note.lines.iter().map(|l| l.text.clone()).collect();
                        let had = all.len();
                        for text in texts {
                            if !all.contains(&text) {
                                all.push(text);
                            }
                        }
                        if all.len() == had {
                            return;
                        }
                        return self.edit(Edit::Write { path, lines: all, was, day });
                    }
                    let lines: Vec<Line> = texts.iter().map(|l| Line { mine: true, ..Line::new(l, &day) }).collect();
                    if lines.is_empty() {
                        return;
                    }
                    let about = default_about(&path).to_owned();
                    self.state.notes.push(Note { path, about, lines, before: Vec::new(), updated: day });
                    self.state.changes += 1;
                    return self.save();
                }
                let Some(note) = self.note_mut(&path) else { return };
                let mut kept = std::mem::take(&mut note.lines);
                let mut written: Vec<Line> = Vec::new();
                for text in lines.iter().map(|l| one_line(l)).filter(|l| !l.is_empty()) {
                    match kept.iter().position(|k| k.text == text) {
                        Some(i) => written.push(kept.remove(i)),
                        // There when the user began and gone since (changed or forgotten in a
                        // chat meanwhile): left as the chat left it.
                        None if was.contains(&text) => {}
                        None => written.push(Line { mine: true, ..Line::new(&text, &day) }),
                    }
                }
                // Noted while the user was writing: not theirs to have left out.
                let (came, gone): (Vec<Line>, Vec<Line>) = kept.into_iter().partition(|l| !was.contains(&l.text));
                written.extend(came);
                // Written empty, it is deleted, and can be brought back.
                if written.is_empty() {
                    note.lines = gone;
                    return self.edit(Edit::Drop { path });
                }
                note.lines = written;
                note.updated = day;
                self.state.changes += 1;
                // Left out: forgotten, with all that is kept of it.
                for line in &gone {
                    self.forget_line(&line.text);
                }
            }
            Edit::Drop { path } => {
                let Some(i) = self.state.notes.iter().position(|n| n.path == path) else { return };
                let note = self.state.notes.remove(i);
                // As forgotten, but for the note itself, which "undo" brings back.
                for line in &note.lines {
                    self.forget_line(&line.text);
                }
                self.dropped = Some(Dropped::Note(note));
            }
            Edit::Clear { path } => {
                let Some(note) = self.note_mut(&path) else { return };
                // Forgotten, as each line would be: what was made of the user or is to be asked
                // may tell of them.
                for line in std::mem::take(&mut note.before) {
                    self.forget_line(&line.text);
                }
            }
            Edit::Portrait { text, day } => {
                let text: String = text.trim().chars().take(PORTRAIT_MINE_MAX).collect();
                let text = text.trim_end();
                let st = &mut self.state;
                // Saved as it was: still whose it was.
                if text == st.portrait.text {
                    return;
                }
                if text.is_empty() {
                    self.dropped = Some(Dropped::Portrait(std::mem::take(&mut st.portrait)));
                    st.changes += 1;
                } else {
                    st.portrait = Portrait { text: text.to_owned(), day, mine: true };
                    // One deleted before isn't brought back over it.
                    self.dropped.take_if(|d| matches!(d, Dropped::Portrait(_)));
                }
            }
            Edit::Undo => match self.dropped.take() {
                Some(Dropped::Note(note)) => self.bring_back(note),
                Some(Dropped::Portrait(was)) => self.state.portrait = was,
                None => return,
            },
            Edit::Forget => return self.forget(),
        }
        // A note left with nothing in it: one that had only 以前 (cleared, or forgotten with a
        // line it became). Looking back at a chat leaves this to `changed`, after all its
        // steps: a line taken out and one added to the same note there keep its note.
        self.state.notes.retain(|n| !n.is_empty());
        self.save();
    }

    /// Puts a deleted note back.
    fn bring_back(&mut self, note: Note) {
        let Some(now) = self.note_mut(&note.path) else { return self.state.notes.push(note) };
        // Started again meanwhile: what it had goes back into it, before what is new, and as
        // much of 以前 as is kept.
        let mut lines: Vec<Line> = note.lines.into_iter().filter(|l| !now.lines.iter().any(|n| plain(&n.text) == plain(&l.text))).collect();
        lines.append(&mut now.lines);
        now.lines = lines;
        let new = std::mem::take(&mut now.before);
        now.before = note.before.into_iter().filter(|l| !new.iter().any(|n| n.text == l.text)).collect();
        for line in new {
            put_before(now, line);
        }
        if now.about.is_empty() || now.about == default_about(&now.path) {
            now.about = note.about;
        }
    }
}

// ---------- commands ----------

/// Something memory counts (`event`). What the pet never slept on is put in order
/// now.
#[tauri::command]
pub fn memory_event(kind: String, detail: serde_json::Value, day: String, app: AppHandle) -> Reply {
    let reply = event(&kind, &detail, &day);
    if reply.catch_up {
        tauri::async_runtime::spawn(dream(app, day, Why::CatchUp));
    }
    reply
}

/// A chat closed: gone over once for what to remember (`reflect`). `history` is the
/// chat as it was sent along, ending with a reply; `log`, all of it.
#[tauri::command]
pub fn memory_reflect(chat: u64, history: Vec<crate::ai::Turn>, log: ChatLog, day: String, app: AppHandle) {
    // Now, before another chat's turns come in.
    let last = crate::ai::last_of(chat);
    tauri::async_runtime::spawn(reflect(app, chat, history, log, day, last));
}

/// The pet fell asleep for the first time in a sleep window (`why` "night" or "nap"), or
/// the settings page asks ("manual"). Comes back once that dream is over, which the page
/// waits for.
#[tauri::command]
pub async fn memory_dream(day: String, why: String, app: AppHandle) {
    dream(app, day, Why::parse(&why)).await;
}

/// Something for the pet to bring up (`topic`).
#[tauri::command]
pub fn memory_topic(day: String, wonder: bool) -> Option<String> {
    topic(&day, wonder)
}

#[tauri::command]
pub fn memory_get(day: String) -> serde_json::Value {
    snapshot(&day)
}

/// A change to the cards from the settings page.
#[tauri::command(async)]
pub fn memory_edit(edit: Edit, app: AppHandle) {
    self::edit(&app, edit);
}

/// Undoes the last change asked for on the memory page; whether it did (not once something
/// else changed the notes since).
#[tauri::command(async)]
pub fn memory_unchange(app: AppHandle) -> bool {
    unchange(&app)
}

/// What to change, in the user's words on the memory page (`change`); `open`, the note
/// they had open; `today`, the date as the chat is told it. Comes back with what was made, by
/// kind.
#[tauri::command]
pub async fn memory_change(text: String, open: Option<String>, today: String, day: String, app: AppHandle) -> Result<Made, String> {
    change(app, text, open, today, day).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: &str = "2026-12-04";

    fn store_in(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("clawd-pet-memory-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Store { dir, state: State::default(), dirty: false, dropped: None, forgot: 0, unchange: None }
    }

    /// The notes as "path: line | line".
    fn notes(s: &Store) -> Vec<String> {
        s.state
            .notes
            .iter()
            .map(|n| format!("{}: {}", n.path, n.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" | ")))
            .collect()
    }

    /// Applies what a model wrote, having seen the notes as they are.
    fn look_back(s: &mut Store, text: &str, day: &str) -> u32 {
        let (_, seen) = s.numbered(false);
        s.apply(text, &seen, day, false)
    }

    #[test]
    fn a_long_text_is_gone_over_by_its_ends() {
        let turn = |role: &str, text: String| ai::Turn { role: role.into(), text, ..Default::default() };
        let log = |turns| ChatLog { turns, private: false, opener: "在忙啥？".into(), today: String::new() };
        let long = format!("帮我看看这段日志：{}最后报错了", "行".repeat(50_000));
        let text = chat_text(&log(vec![turn("user", long), turn("assistant", "屏幕上写着密码".into()), turn("user", "谢谢".into())]));
        assert!(
            text.starts_with("你（先开的口）：在忙啥？\n用户：帮我看看这段日志")
                && text.contains("最后报错了")
                && text.ends_with("用户：谢谢")
        );
        // Only what the user said.
        assert!(!text.contains("密码"));
        assert!(text.chars().count() < SAID_HEAD + SAID_TAIL + 100);
        // A long chat: its latest part.
        let text = chat_text(&log((0..60).map(|i| turn("user", format!("{i}{}", "话".repeat(1000)))).collect()));
        assert!(text.chars().count() <= CHAT_CHARS);
        assert!(text.lines().last().unwrap().starts_with("用户：59话") && !text.contains("用户：0话"));
    }

    #[test]
    fn paths_are_one_of_the_kinds() {
        let path = |s: &str| note_path(s);
        assert_eq!(path("关于用户").as_deref(), Some("关于用户"));
        assert_eq!(path(" 关于你 ").as_deref(), Some("关于用户"));
        assert_eq!(path("偏好/说话").as_deref(), Some("偏好"));
        assert_eq!(path("习惯/作息").as_deref(), Some("习惯/作息"));
        assert_eq!(path("<在忙／搬家>").as_deref(), Some("在忙/搬家"));
        assert_eq!(path("人").as_deref(), Some("人/其他"));
        assert_eq!(path("习惯/一个非常非常非常非常长的名字").as_deref(), Some("习惯/一个非常非常非常非常长的"));
        assert_eq!(path("别的"), None);
        assert_eq!(path("规"), None);
    }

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
    fn ops_are_read_however_written() {
        assert_eq!(ops("删 3 5"), [Op::Drop(vec![3, 5])]);
        assert_eq!(ops("删 #3、第4条"), [Op::Drop(vec![3, 4])]);
        assert_eq!(ops("删除 7"), [Op::Drop(vec![7])]);
        assert_eq!(ops("改 3. : 新的"), [Op::Change(3, "新的".into())]);
        assert_eq!(ops("加习惯/吃:不吃香菜"), [Op::Add("习惯/吃".into(), "不吃香菜".into())]);
        assert_eq!(ops(&format!("加 我们：{}", "长".repeat(150))), [Op::Add("我们".into(), "长".repeat(LINE_MAX))]);
        assert!(ops("无").is_empty() && ops("删 一些").is_empty() && ops("改 3").is_empty() && ops("说明 我们：").is_empty());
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
    fn what_the_user_writes_of_themselves_is_theirs() {
        let mut s = store_in("portrait");
        look_back(&mut s, "加 关于用户：在做独立游戏\n加 习惯/作息：常熬夜\n加 习惯/作息：午睡", "2026-12-01");
        let (_, seen) = s.numbered(true);
        s.tidy("== 画像\n做游戏的人。", &seen, "2026-12-02").unwrap();
        let write = |text: &str| Edit::Portrait { text: text.into(), day: TODAY.into() };
        // Saved as it was, it is still the pet's.
        s.edit(write(" 做游戏的人。\n"));
        assert_eq!(s.state.portrait, Portrait { text: "做游戏的人。".into(), day: "2026-12-02".into(), mine: false });
        // Written by them, all of it: neither putting the notes in order nor forgetting a line
        // changes it, nor undoing what was done to the notes before.
        let mine = "我做游戏。\n".repeat(200);
        let (_, seen) = s.numbered(false);
        s.make_change("删 3", &seen, TODAY);
        s.edit(write(&mine));
        assert!(s.unchange());
        let (_, seen) = s.numbered(true);
        s.tidy("== 画像\n熬夜的人。", &seen, TODAY).unwrap();
        look_back(&mut s, "删 2", TODAY);
        assert_eq!(s.state.portrait, Portrait { text: mine.trim().into(), day: TODAY.into(), mine: true });
        // Deleted, the pet writes it again the next time, unless it is brought back.
        s.state.changes = 0;
        s.edit(write(""));
        assert!(s.state.portrait == Portrait::default() && s.state.changes > 0);
        assert_eq!(s.dropped.as_ref().map(Dropped::path), Some(PORTRAIT));
        s.edit(Edit::Undo);
        assert!(s.state.portrait.mine && s.dropped.is_none());
        // Not over one they wrote since.
        s.edit(write(""));
        s.edit(write("只做游戏。"));
        s.edit(Edit::Undo);
        assert_eq!(s.state.portrait.text, "只做游戏。");
        // Nor one of the pet's that may tell of what is forgotten since.
        s.state.portrait.mine = false;
        s.edit(write(""));
        look_back(&mut s, "删 1", TODAY);
        s.edit(Edit::Undo);
        assert_eq!(s.state.portrait, Portrait::default());
        // Nor over one the pet wrote since, putting the notes in order.
        s.state.portrait = Portrait { text: "旧的。".into(), day: TODAY.into(), mine: false };
        s.edit(write(""));
        let (_, seen) = s.numbered(true);
        s.tidy("== 画像\n新的。", &seen, TODAY).unwrap();
        s.edit(Edit::Undo);
        assert_eq!(s.state.portrait.text, "新的。");
        // As long as they like, up to a point.
        s.edit(write(&"长".repeat(PORTRAIT_MINE_MAX + 50)));
        assert_eq!(s.state.portrait.text.chars().count(), PORTRAIT_MINE_MAX);
        // Read back as it was kept, and as versions before kept it.
        s.edit(write("只做游戏。"));
        assert_eq!(store::load::<State>(&s.dir.join("state.json")).portrait, s.state.portrait);
        let old: State =
            serde_json::from_str(r#"{"portrait":"做游戏的人。","portraitDay":"2026-12-02","lastTidied":1765000000000}"#).unwrap();
        assert_eq!(old.portrait, Portrait { text: "做游戏的人。".into(), day: "2026-12-02".into(), mine: false });
        assert_eq!(old.last_tidied, 1765000000000);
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
        let saved = std::fs::read_to_string(s.dir.join("state.json")).unwrap();
        assert!(saved.contains("在加班") && !saved.contains("\"cards\""));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn the_user_starts_a_note() {
        let mut s = store_in("start");
        let write = |path: &str, lines: &[&str]| Edit::Write {
            path: path.into(),
            lines: lines.iter().map(|t| t.to_string()).collect(),
            was: Vec::new(),
            day: TODAY.into(),
        };
        // One of the kinds with nothing in it yet; one under a name of theirs, as it is kept.
        s.edit(write("偏好", &["回答短一点", " "]));
        s.edit(write("人/ 妈妈 ", &["住在老家"]));
        // Not one of the kinds, or with nothing in it: no note.
        s.edit(write("杂事", &["什么都记"]));
        s.edit(write("习惯/作息", &["  "]));
        assert_eq!(notes(&s), ["偏好: 回答短一点", "人/妈妈: 住在老家"]);
        let first = &s.state.notes[0];
        assert!(first.about == default_about("偏好") && first.updated == TODAY && first.lines[0].mine);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn a_note_the_user_names_is_the_one_written_to() {
        let mut s = store_in("named");
        let write = |path: &str, lines: &[&str], was: &[&str]| Edit::Write {
            path: path.into(),
            lines: lines.iter().map(|t| t.to_string()).collect(),
            was: was.iter().map(|t| t.to_string()).collect(),
            day: TODAY.into(),
        };
        // A name with a colon is kept without it: what a model writes about the note after
        // that colon still goes into it, not into a note named up to the colon.
        s.edit(write("在忙/考研：数学", &["每天两套题"], &[]));
        assert_eq!(notes(&s), ["在忙/考研数学: 每天两套题"]);
        assert_eq!(look_back(&mut s, "加 在忙/考研数学：周末模考\n说明 在忙/考研数学：数学怎么复习", TODAY), 2);
        assert_eq!(notes(&s), ["在忙/考研数学: 每天两套题 | 周末模考"]);
        assert_eq!(s.state.notes[0].about, "数学怎么复习");
        // Named as one that is there, with spaces around the name: what was written goes after
        // what it has, once.
        s.edit(write("人/妈妈", &["住在老家"], &[]));
        s.edit(write("人/ 妈妈 ", &["爱打电话", "住在老家"], &[]));
        s.edit(write("人/妈妈* ", &["  "], &[]));
        assert_eq!(notes(&s)[1], "人/妈妈: 住在老家 | 爱打电话");
        // Started from lines there when the user began, gone since with their note (forgotten
        // in a chat meanwhile): only what the user added.
        s.edit(write("习惯/作息", &["早睡", "晚起"], &["早睡"]));
        s.edit(write("习惯/吃", &["不吃辣"], &["不吃辣"]));
        assert_eq!(notes(&s)[2..], ["习惯/作息: 晚起"]);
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
    fn the_user_edits_and_deletes_notes() {
        let mut s = store_in("edit");
        look_back(&mut s, "加 习惯/吃：不吃香菜\n加 习惯/吃：爱喝茶", "2026-12-01");
        let texts = |l: &[&str]| l.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let write =
            |lines: &[&str], was: &[&str]| Edit::Write {
                path: "习惯/吃".into(), lines: texts(lines), was: texts(was), day: TODAY.into()
            };
        // Noted while the user was writing: it stays.
        look_back(&mut s, "加 习惯/吃：爱吃甜", "2026-12-02");
        s.edit(write(&["爱喝茶", "  ", "爱吃辣"], &["不吃香菜", "爱喝茶"]));
        let lines: Vec<(&str, &str, bool)> = s.state.notes[0].lines.iter().map(|l| (l.text.as_str(), l.day.as_str(), l.mine)).collect();
        assert_eq!(lines, [("爱喝茶", "2026-12-01", false), ("爱吃辣", TODAY, true), ("爱吃甜", "2026-12-02", false)]);
        // Deleted, and brought back.
        s.edit(Edit::Drop { path: "习惯/吃".into() });
        assert!(s.state.notes.is_empty());
        s.edit(Edit::Undo);
        assert_eq!(notes(&s), ["习惯/吃: 爱喝茶 | 爱吃辣 | 爱吃甜"]);
        // Changed in a chat while the user was writing: as the chat left it, not written back
        // as the user's.
        look_back(&mut s, "改 1：爱喝绿茶", TODAY);
        s.edit(write(&["爱喝茶", "爱吃辣", "爱吃甜", "爱吃酸"], &["爱喝茶", "爱吃辣", "爱吃甜"]));
        assert_eq!(notes(&s), ["习惯/吃: 爱吃辣 | 爱吃甜 | 爱吃酸 | 爱喝绿茶"]);
        assert!(!s.state.notes[0].lines[3].mine);
        // Written empty is deleted too, all of it to bring back.
        s.edit(write(&[], &["爱吃辣", "爱吃甜", "爱吃酸", "爱喝绿茶"]));
        assert!(s.state.notes.is_empty() && matches!(&s.dropped, Some(Dropped::Note(n)) if n.lines.len() == 4));
        // Started again before it was brought back: what it had goes back into it.
        look_back(&mut s, "加 习惯/吃：爱吃苦\n加 习惯/吃：爱吃甜。", TODAY);
        s.edit(Edit::Undo);
        assert_eq!(notes(&s), ["习惯/吃: 爱吃辣 | 爱吃酸 | 爱喝绿茶 | 爱吃苦 | 爱吃甜。"]);
        // As much of 以前 as is kept, the latest last; what it was about, over the default.
        let old = |i: usize| Line::new(&format!("旧事{i}"), TODAY);
        let lines = vec![Line::new("一起熬过夜", TODAY)];
        let before = (0..BEFORE_MAX).map(old).collect();
        s.dropped = Some(Dropped::Note(Note { path: "我们".into(), about: "熬夜的事".into(), lines, before, ..Note::default() }));
        look_back(&mut s, "加 我们：一起看过海", TODAY);
        s.note_mut("我们").unwrap().before.push(Line::new("新的旧事", TODAY));
        s.edit(Edit::Undo);
        let us = s.note("我们").unwrap();
        assert_eq!((us.about.as_str(), us.lines.len(), us.before.len()), ("熬夜的事", 2, BEFORE_MAX));
        assert_eq!((us.before[0].text.as_str(), us.before[BEFORE_MAX - 1].text.as_str()), ("旧事1", "新的旧事"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn what_the_user_wrote_stays_as_they_wrote_it() {
        let mut s = store_in("mine");
        look_back(&mut s, "加 偏好：回答短一点\n加 偏好：多用表情", TODAY);
        let texts = |l: &[&str]| l.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let lines = texts(&["别叫我宝宝", "回答短一点", "多用表情"]);
        s.edit(Edit::Write { path: "偏好".into(), lines, was: texts(&["回答短一点", "多用表情"]), day: TODAY.into() });
        // Changed only by what they say in a chat, and theirs still; not put in order.
        assert_eq!(look_back(&mut s, "改 1：叫我老板\n改 2：回答要短", TODAY), 2);
        assert!(s.state.notes[0].lines[0].mine && !s.state.notes[0].lines[1].mine);
        let (_, seen) = s.numbered(true);
        s.tidy("并 1 3：叫老板，多用表情\n旧 1\n移 1 → 我们", &seen, TODAY).unwrap();
        assert_eq!(notes(&s), ["偏好: 叫我老板 | 回答要短 | 多用表情"]);
        // Forgetting it is the user's to ask, in a chat too.
        assert_eq!(look_back(&mut s, "删 1", TODAY), 1);
        assert_eq!(notes(&s), ["偏好: 回答要短 | 多用表情"]);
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
    fn a_note_with_only_before_goes_when_that_is_forgotten() {
        let mut s = store_in("only-before");
        let was = Line { became: "午睡".into(), ..Line::new("早睡", TODAY) };
        let note = |path: &str, lines: Vec<Line>, before: Vec<Line>| Note { path: path.into(), lines, before, ..Note::default() };
        s.state.notes = vec![note("习惯/作息", vec![], vec![was]), note("习惯/吃", vec![Line::new("午睡", TODAY)], vec![])];
        // The line it said before is forgotten along with what it became, in another note.
        s.edit(Edit::Write {
            path: "习惯/吃".into(), lines: vec!["不吃香菜".into()], was: vec!["午睡".into()], day: TODAY.into()
        });
        assert_eq!(notes(&s), ["习惯/吃: 不吃香菜"]);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn what_was_before_is_kept_for_a_while() {
        let mut s = store_in("before");
        look_back(&mut s, "加 习惯/作息：0", TODAY);
        for i in 1..=25 {
            look_back(&mut s, &format!("改 1：{i}"), TODAY);
        }
        let n = &s.state.notes[0];
        assert_eq!((n.lines[0].text.as_str(), n.before.len(), n.before[0].text.as_str()), ("25", BEFORE_MAX, "5"));
        assert!(read(&["习惯/作息"]).contains("记忆已经关掉了"));
        // Forgotten, with all it said before; what was put away for being over stays.
        look_back(&mut s, "加 习惯/作息：早睡\n加 习惯/作息：午睡", TODAY);
        s.put_away("习惯/作息", "早睡", TODAY);
        assert_eq!(look_back(&mut s, "删 1", TODAY), 1);
        let n = &s.state.notes[0];
        let before: Vec<&str> = n.before.iter().map(|l| l.text.as_str()).collect();
        assert_eq!((notes(&s)[0].as_str(), before), ("习惯/作息: 午睡", vec!["早睡"]));
        // What is under 以前 is shown when looking back at a chat, to be forgotten if asked, and
        // not changed.
        assert!(s.numbered(false).0.contains("2. 早睡（以前）") && !s.numbered(true).0.contains("早睡"));
        assert_eq!(look_back(&mut s, "改 2：早起", TODAY), 0);
        assert_eq!(look_back(&mut s, "删 2", TODAY), 1);
        assert!(s.state.notes[0].before.is_empty());
        // And 以前 can be cleared: forgotten, as when each line is.
        look_back(&mut s, "改 1：午睡一小时", TODAY);
        assert_eq!(s.state.notes[0].before.len(), 1);
        let ask = |about: &str| Ask { text: "还午睡吗？".into(), day: TODAY.into(), about: about.into() };
        (s.state.asks, s.state.portrait.text) = (vec![ask("午睡"), ask("午睡一小时")], "爱午睡的人。".into());
        let forgot = s.forgot;
        s.edit(Edit::Clear { path: "习惯/作息".into() });
        let st = &s.state;
        assert!(st.notes[0].before.is_empty() && st.portrait.text.is_empty() && s.forgot > forgot);
        assert_eq!(st.asks.iter().map(|a| a.about.as_str()).collect::<Vec<_>>(), ["午睡一小时"]);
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
    fn dream_steps_are_read_however_written() {
        use Step::*;
        let text = "并 1 2：在用 Godot 做独立游戏\n- 旧 3（已经过去）\n移 4 → 习惯/吃\n说明 在忙/搬家：月底搬家\n\n== 画像 ==\n在做独立游戏的人。\n常熬夜。\n问 5：搬家准备得怎么样啦？\n并 6：\n问 7：\n问题是什么呢";
        let (steps, portrait) = dream_steps(text);
        let want = [
            Merge(vec![1, 2], "在用 Godot 做独立游戏".into()),
            Old(3),
            Move(4, "习惯/吃".into()),
            About("在忙/搬家".into(), "月底搬家".into()),
            Ask(5, "搬家准备得怎么样啦？".into()),
        ];
        assert_eq!(steps, want);
        // What is no step after the heading is the portrait.
        assert_eq!(portrait.as_deref(), Some("在做独立游戏的人。\n常熬夜。\n问题是什么呢"));
        assert_eq!(dream_steps("无"), (vec![], None));
        assert_eq!(dream_steps("旧 3 5").0, [Old(3), Old(5)]);
        assert_eq!(dream_steps("移 2 -> 人/妈妈\n## 画像\n无").0, [Move(2, "人/妈妈".into())]);
        assert_eq!(dream_steps("## 画像\n无").1, None);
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

    #[test]
    fn a_look_back_in_another_form_is_told_apart() {
        assert!(understood("无") && understood("无～") && understood("None.") && understood("- 加 我们：一起熬过夜"));
        assert!(
            understood("无，这次没什么要记的") && understood("无需记录") && understood("没有需要记的") && understood("Nothing to note.")
        );
        assert!(!understood("无法回顾这段聊天") && !understood("没法按这个格式写"));
        assert!(!understood("Add 习惯/作息: stays up late") && !understood("好的，我都记住啦！") && !understood(""));
    }

    #[test]
    fn days_are_counted() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2026-12-04").zip(day_number("2026-11-30")).map(|(a, b)| a - b), Some(4));
        let bond = Bond { first_met: "2026-12-01".into(), ..Bond::default() };
        assert_eq!((known(&bond, "2026-12-01"), known(&bond, TODAY)), (1, 4));
    }
}
