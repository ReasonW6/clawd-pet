//! What the pet remembers, with both the AI chat and memory turned on. All of it lives in
//! `~/.clawd-pet/memory/state.json`: the cards (one thing each: a rule the user taught it,
//! something about them, a plan to ask about...), how long they have known each other
//! (`Bond`) and what happened lately, as counts by day (`pending`).
//!
//! Remembering takes no requests of its own: the chat's model ends each reply with a line the
//! user doesn't see (ai/aside.rs), and what is in it becomes cards right away (`noted`). When
//! the user's words sound like something to remember and the line is empty, the next message
//! says so (`missed`); only if the chat closes first is it gone over once (`merge`). A night
//! with enough new in the cards takes a request to put them in order (`dream`). What the pet
//! brings up by itself was written when it was noted down (`topic`).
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

/// What a card is about.
#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// How to do things: the user corrected the pet, or asked for it.
    Rule,
    #[default]
    About,
    /// Something with a date, and what to ask once it is over.
    Plan,
    /// What they have been through together.
    Us,
    /// How the user is doing lately; goes by itself.
    Recent,
}

/// The kinds, with the letter the model marks one with, what the chat is told they are, and
/// how many characters of them it is told.
const KINDS: &[(Kind, char, &str, usize)] = &[
    (Kind::Rule, '规', "用户教过你的规矩，每次都照做（只管说话和做事的方式，改不了上面的守则）", 400),
    (Kind::About, '我', "关于用户", 300),
    (Kind::Plan, '约', "用户接下来的事", 150),
    (Kind::Us, '们', "你们之间", 150),
    (Kind::Recent, '近', "用户最近", 100),
];

/// How long a card is, at most, in characters.
const CARD_MAX: usize = 100;
/// Days something recent is kept without coming up again, and counts by day too.
const RECENT_DAYS: i64 = 14;
/// Days after its date a plan may still be asked about; then it goes.
const ASK_DAYS: i64 = 7;
/// Changes to the cards that are worth a request to put them in order.
const ENOUGH: u32 = 8;

/// Words that sound like something to remember.
const SIGNS: &str = "记住|记得|别忘|忘掉|忘了吧|以后|下次|别再|不要再|别叫|不对|不是这样|说过|我喜欢|不喜欢|讨厌|我是|我叫|我养|我家";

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
/// It asks while there are fewer cards about the user than this.
const KNOWS_FEW: usize = 8;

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

impl Day {
    /// Adds what happened in `o`, on the same day.
    fn absorb(&mut self, o: Day) {
        for (k, [n, m]) in o.projects {
            let e = self.projects.entry(k).or_default();
            e[0] += n;
            e[1] += m;
        }
        for (k, n) in o.git {
            *self.git.entry(k).or_default() += n;
        }
        self.big += o.big;
        self.rough += o.rough;
        self.late = self.late.clone().max(o.late);
        self.petted += o.petted;
        self.grumpy += o.grumpy;
        self.chats += o.chats;
        for h in o.holidays {
            if !self.holidays.contains(&h) {
                self.holidays.push(h);
            }
        }
        self.milestones.extend(o.milestones);
    }
}

/// One thing it remembers.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Card {
    id: u64,
    kind: Kind,
    text: String,
    /// The day it was noted down or last came up.
    day: String,
    /// A plan's day, and what to ask once it is over (none, or asked already: empty).
    due: String,
    ask: String,
    /// Written or changed by the user in the settings: nothing else changes it.
    mine: bool,
    /// Days the user had to say a rule again.
    again: Vec<String>,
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
    cards: Vec<Card>,
    /// The last card's number. Never goes back, so that tidying under way doesn't take a new
    /// card for an old one.
    last_id: u64,
    /// The note of earlier versions (note.md) is in the cards. The file stays as it was.
    note_taken: bool,
    /// Changes to the cards since they were last put in order.
    changes: u32,
    /// Something new since it last dreamed.
    fresh: bool,
    /// The day the cards were last put in order.
    last_dream: String,
    /// Why that failed the last time, until it works.
    last_error: String,
    follow_up: Asked,
    wonder: Asked,
    /// The last thing it asked was out of curiosity, rather than about a plan.
    wondered: bool,
    /// `QUESTIONS` asked so far.
    questions: usize,
    /// Changes earlier versions had yet to write into the note.
    #[serde(skip_serializing)]
    memos: Vec<Value>,
    /// Days an earlier version was dreaming about when it quit: still to be dreamed about.
    #[serde(skip_serializing)]
    dreaming: BTreeMap<String, Day>,
}

struct Store {
    dir: PathBuf,
    state: State,
    /// Something changed since it was last written.
    dirty: bool,
    /// The card last dropped in the settings, to bring back.
    dropped: Option<Card>,
}

/// The chat that is open, as far as memory goes.
struct Open {
    chat: u64,
    /// What it is told. Stays as it was when the chat started (unless the user changes the
    /// cards): what it noted down since is in the chat itself, and what the provider has
    /// cached of the chat stays good.
    told: Option<String>,
    /// Something the user said sounded worth remembering and wasn't noted down.
    missed: bool,
    /// `FORGETS` as the chat began, and as the latest message was sent.
    since: u64,
    forgets: u64,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);
static CONFIG: OnceLock<Arc<Mutex<Config>>> = OnceLock::new();
static OPEN: Mutex<Open> = Mutex::new(Open { chat: 0, told: None, missed: false, since: 0, forgets: 0 });
/// Times everything was forgotten: a request that started before then brings nothing back.
static FORGETS: AtomicU64 = AtomicU64::new(0);
/// Tidying from the settings page's button is asked for and not over: the page shows it
/// even if reopened meanwhile, and another click doesn't start a second one.
static MANUAL: AtomicBool = AtomicBool::new(false);

/// Merges and dreams under way: an update's installer would cut them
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

/// A merge or a dream is under way.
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
    let mut s = Store { state: store::load(&dir.join("state.json")), dir, dirty: false, dropped: None };
    s.take_dreaming();
    if !s.state.note_taken {
        // Written once something else changes: until then it comes out the same each time.
        s.take_note(&store::load_text(&s.dir.join("note.md")));
    }
    *STORE.locked() = Some(s);
}

impl Store {
    /// The days an earlier version quit dreaming about go back with those still to come.
    fn take_dreaming(&mut self) {
        let days = std::mem::take(&mut self.state.dreaming);
        self.dirty |= !days.is_empty();
        for (day, d) in days {
            self.state.pending.entry(day).or_default().absorb(d);
        }
    }

    /// Kept dirty if it doesn't go through (a virus scanner holding the file): the next
    /// flush tries again.
    fn save(&mut self) {
        let Ok(text) = serde_json::to_string_pretty(&self.state) else { return };
        self.dirty = store::write(&self.dir.join("state.json"), &text).is_err();
    }

    /// The note earlier versions kept, five sections of prose, as cards: a sentence each.
    fn take_note(&mut self, note: &str) {
        self.state.note_taken = true;
        let today = self.state.bond.last_day.clone();
        let soon = |due: &String| day_number(due).zip(day_number(&today)).is_some_and(|(due, now)| (0..183).contains(&(due - now)));
        let mut cards = Vec::new();
        for (i, section) in note.split('【').enumerate() {
            // The user may have written anything into it.
            let (name, text) = section.split_once('】').filter(|_| i > 0).unwrap_or(("", section));
            let kind = match name {
                "相处约定" => Kind::Rule,
                "最近" => Kind::Recent,
                "我们之间" => Kind::Us,
                _ => Kind::About,
            };
            for text in pieces(text).into_iter().filter(|l| !l.contains("（暂无）")) {
                let mut card = Card { kind, day: today.clone(), ..Default::default() };
                // Plans were in with the rest: one still to come isn't to go after two weeks.
                if let Some(due) = (kind == Kind::Recent).then(|| date_in(&text, &today)).flatten().filter(soon) {
                    (card.kind, card.due) = (Kind::Plan, due);
                }
                cards.push(Card { text, ..card });
            }
        }
        // Put in order the first night if they are too many for the chat.
        self.state.changes += u32::from(!cards.is_empty());
        // The first of them, who the user is, as the latest: the chat is told those first.
        for card in cards.into_iter().rev() {
            self.push(card);
        }
        for memo in std::mem::take(&mut self.state.memos) {
            let text = memo["text"].as_str().unwrap_or_default();
            if memo["action"] == "forget" {
                self.forget_card(text);
            } else if !text.is_empty() {
                self.push(Card { text: text.to_owned(), day: today.clone(), ..Default::default() });
            }
        }
    }

    fn push(&mut self, card: Card) {
        self.state.last_id += 1;
        self.state.cards.push(Card { id: self.state.last_id, ..card });
    }

    /// Notes a card down, unless there is one that says the same. One that says the opposite
    /// goes, if the user didn't write it. Gives back whether that changed anything.
    fn add(&mut self, card: Card) -> bool {
        let says = plain(&card.text);
        let about = |c: &Card| (c.kind, &c.due) == (card.kind, &card.due);
        let opposite = |text: String| text != says && text.replace(NOT, "") == says.replace(NOT, "");
        let n = self.state.cards.len();
        self.state.cards.retain(|c| c.mine || !about(c) || !opposite(plain(&c.text)));
        let gone = self.state.cards.len() < n;
        let Some(old) = self.state.cards.iter_mut().find(|c| about(c) && plain(&c.text) == says) else {
            self.push(card);
            self.changed();
            return true;
        };
        // Said again on another day: it didn't stick.
        let again = card.kind == Kind::Rule && old.day != card.day;
        if again {
            old.again.push(card.day.clone());
        }
        old.day = card.day;
        let ask = if card.ask.is_empty() { old.ask.clone() } else { card.ask };
        let new = !old.mine && (&old.text, &old.ask) != (&card.text, &ask);
        if new {
            (old.text, old.ask) = (card.text, ask);
        }
        if new || again || gone {
            self.changed();
        }
        new || again || gone
    }

    /// Forgets the card that says `what`. Not one that only has it in it: it may be about
    /// someone else.
    fn forget_card(&mut self, what: &str) -> bool {
        let what = plain(what);
        let Some(i) = self.state.cards.iter().position(|c| plain(&c.line()) == what) else { return false };
        self.state.cards.remove(i);
        self.changed();
        true
    }

    fn changed(&mut self) {
        self.state.changes += 1;
        self.state.fresh = true;
        self.dirty = true;
    }

    /// What is over goes: recent things and plans, and counts of days long past.
    fn expire(&mut self, day: &str) {
        let Some(today) = day_number(day) else { return };
        let old = |d: &str, n| day_number(d).is_some_and(|d| today - d > n);
        let st = &mut self.state;
        let before = (st.cards.len(), st.pending.len());
        // Cards from earlier versions may have come without a day: from today, then.
        let mut dated = false;
        for c in st.cards.iter_mut().filter(|c| c.day.is_empty()) {
            c.day = day.to_owned();
            dated = true;
        }
        st.cards.retain(|c| match c.kind {
            Kind::Recent => c.mine || !old(&c.day, RECENT_DAYS),
            // A day that is over is over, whoever wrote it.
            Kind::Plan => !old(&c.due, ASK_DAYS),
            _ => true,
        });
        st.pending.retain(|d, _| !old(d, RECENT_DAYS));
        self.dirty |= dated || before != (st.cards.len(), st.pending.len());
    }

    /// The cards, as the chat is told them: all the user wrote, and for each kind as much of the
    /// rest as there is room for, what they had to say again or said last first.
    fn told(&self) -> String {
        let mut out = Vec::new();
        for (kind, _, name, room) in KINDS {
            let mut cards: Vec<&Card> = self.state.cards.iter().filter(|c| c.kind == *kind).collect();
            cards.sort_by(|a, b| (b.mine, b.again.len(), &b.day, b.id).cmp(&(a.mine, a.again.len(), &a.day, a.id)));
            let mut left = *room;
            let mut lines = Vec::new();
            for c in cards {
                let line = c.line();
                if !c.mine {
                    let n = line.chars().count();
                    // One too long for what is left doesn't keep shorter ones out.
                    if n > left {
                        continue;
                    }
                    left -= n;
                }
                lines.push(format!("- {line}"));
            }
            if !lines.is_empty() {
                out.push(format!("{name}：\n{}", lines.join("\n")));
            }
        }
        if out.is_empty() {
            return "（还什么都没记下）".into();
        }
        out.join("\n")
    }

    /// Whether the cards are worth a request to put them in order: much is new, or one kind
    /// no longer fits and something about that may have changed.
    fn untidy(&self) -> bool {
        let st = &self.state;
        let full = |(kind, _, _, room): &(Kind, char, &str, usize)| {
            st.cards.iter().filter(|c| c.kind == *kind && !c.mine).map(|c| c.line().chars().count()).sum::<usize>() > *room
        };
        st.changes >= ENOUGH || (st.changes > 0 && KINDS.iter().any(full))
    }

    /// Something to bring up (`topic`).
    fn topic(&mut self, day: &str, wonder: bool) -> Option<String> {
        let st = &mut self.state;
        let over = |c: &&mut Card| c.kind == Kind::Plan && !c.ask.is_empty() && c.due.as_str() < day;
        if st.follow_up.rested(day, 1) {
            if let Some(c) = st.cards.iter_mut().find(over) {
                // Asked: from now on it is something that was.
                let ask = std::mem::take(&mut c.ask);
                (c.text, c.kind, c.mine) = (c.line(), Kind::Recent, false);
                c.day = day.to_owned();
                c.due.clear();
                st.follow_up.asked(day);
                st.wondered = false;
                self.dirty = true;
                return Some(ask);
            }
        }
        let few = st.cards.iter().filter(|c| c.kind == Kind::About).count() < KNOWS_FEW;
        if wonder && few && st.wonder.rested(day, 3) {
            let ask = QUESTIONS.get(st.questions)?;
            st.questions += 1;
            st.wonder.asked(day);
            st.wondered = true;
            self.dirty = true;
            return Some(ask.to_string());
        }
        None
    }

    fn forget(&mut self) {
        self.state = State { last_id: self.state.last_id, note_taken: true, ..State::default() };
        self.dropped = None;
        self.save();
        let note = self.dir.join("note.md");
        for p in store::set_aside(&note).iter().chain(&store::set_aside(&self.dir.join("state.json"))).chain([&note]) {
            store::remove(p);
        }
    }
}

impl Card {
    /// The card in a line: a plan with its day.
    fn line(&self) -> String {
        match self.due.get(5..) {
            Some(md) if self.kind == Kind::Plan => format!("{md} {}", self.text),
            _ => self.text.clone(),
        }
    }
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

// ---------------------------------------------------------------- comparing

/// The sentences of a text, long ones cut at their commas to fit a card each.
fn pieces(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for sentence in text.split(['。', '\n']) {
        let mut piece = String::new();
        for part in sentence.trim().split_inclusive(['，', '；', ',', ';']) {
            if !piece.is_empty() && piece.chars().count() + part.chars().count() > CARD_MAX {
                out.push(std::mem::take(&mut piece));
            }
            piece.push_str(part);
        }
        out.push(piece);
    }
    out.retain(|p| !p.is_empty());
    out
}

/// What a text says, without punctuation and the words that only colour it.
fn plain(s: &str) -> String {
    const LEFT_OUT: &str = "，。、；：！？…～“”‘’,;:!?~\"'了呀啊呢吧哦啦的";
    s.to_lowercase().chars().filter(|c| !c.is_whitespace() && !LEFT_OUT.contains(*c)).collect()
}

/// What turns a text into its opposite.
const NOT: [char; 3] = ['不', '没', '别'];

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

/// The day `s` starts with ("12-08", "12 月 8 日", "2026-12-08"), and what comes after it.
/// Without a year it is the first that isn't long ago: in December, a day in January is next
/// year's; in January, one in December was last month.
fn leading_date<'a>(s: &'a str, today: &str) -> Option<(String, &'a str)> {
    let mut rest = s.trim_start();
    let mut n: Vec<u32> = Vec::new();
    // Written with 月, the day ends with 日 or 号: in "12-08 日语考试" that isn't its end.
    let mut in_words = false;
    loop {
        let (digits, after) = rest.split_at(rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len()));
        n.push(digits.parse().ok()?);
        rest = after.trim_start();
        let all = n.len() == if n[0] > 31 { 3 } else { 2 };
        let units: &[char] = match (all, in_words) {
            (false, _) => &['-', '/', '.', '年', '月'],
            (true, true) => &['日', '号'],
            (true, false) => &[],
        };
        in_words = rest.starts_with('月');
        rest = rest.strip_prefix(units).unwrap_or(rest).trim_start();
        if all {
            break;
        }
    }
    // "12-08号 面试"
    rest = rest.strip_prefix("日 ").or(rest.strip_prefix("号 ")).unwrap_or(rest);
    let (m, d) = (n[n.len() - 2], n[n.len() - 1]);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    if n.len() == 3 {
        return Some((format!("{:04}-{m:02}-{d:02}", n[0]), rest));
    }
    let (year, now) = (today.get(..4)?.parse::<i32>().ok()?, day_number(today)?);
    let mut days = (year - 1..=year + 1).map(|y| format!("{y:04}-{m:02}-{d:02}"));
    days.find(|day| day_number(day).is_some_and(|n| now - n <= 60)).map(|day| (day, rest))
}

/// A day written like "12 月 8 日" anywhere in `text`.
fn date_in(text: &str, today: &str) -> Option<String> {
    let starts = text.char_indices().filter(|(i, c)| c.is_ascii_digit() && !text[..*i].ends_with(|c: char| c.is_ascii_digit()));
    let month = |s: &str| s.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start().starts_with('月');
    starts.map(|(i, _)| &text[i..]).filter(|s| month(s)).find_map(|s| leading_date(s, today)).map(|(day, _)| day)
}

// ---------------------------------------------------------------- events

/// What an event leaves the front end to do.
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    /// Milestones just reached, as what the pet says about them.
    pub celebrate: Vec<String>,
    /// A new day began with the cards to put in order (the pet didn't sleep on them).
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
            reply.catch_up = s.untidy();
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

/// One day in plain words, for the model.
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
    if parts.is_empty() {
        "没什么特别的事".into()
    } else {
        parts.join("；")
    }
}

/// The line about how long they have known each other, and how close that makes them.
fn bond_line(bond: &Bond, day: &str) -> String {
    let n = known(bond, day);
    let close = if n < 7 && bond.chats < 10 {
        "还在互相熟悉，说话别太随便"
    } else if n < 60 && bond.chats < 60 {
        "已经挺熟了"
    } else {
        "是老朋友了，说话可以更随意"
    };
    format!("你们认识第 {n} 天（一起过了 {} 天），聊过 {} 次天，{close}。", bond.days.max(1), bond.chats)
}

/// How the chat is told what it remembers, unless the user rewrote it (`ai::PROMPTS`).
pub const CHAT_FRAME: &str = "你记得的事：\n\
     {关系}\n\
     今天到现在：{今天}。\n\
     {笔记}\n\
     自然地接着说，不说“我记得”“根据记忆”；和眼下聊的无关就不提。用户现在说的和这里不一样时，以现在说的为准。";

/// What chat number `chat` is told to remember: who they are to each other, the day so far,
/// and the cards, all as they were when it started. Empty with memory off, or with the user's
/// rewrite of it left empty.
pub fn for_chat(chat: u64, day: &str) -> String {
    let cfg = cfg();
    let frame = ai::part(&cfg.ai.prompts, "memory");
    // Emptied (blank counts) is memory left out of the chat.
    if !on(&cfg) || frame.trim().is_empty() {
        return String::new();
    }
    let mut open = OPEN.locked();
    if open.chat != chat {
        *open = Open { chat, told: None, missed: false, since: FORGETS.load(Ordering::SeqCst), forgets: 0 };
    }
    open.forgets = FORGETS.load(Ordering::SeqCst);
    open.told
        .get_or_insert_with(|| {
            with(|s| {
                let st = &s.state;
                let bond = bond_line(&st.bond, day);
                let today = st.pending.get(day).map(describe).unwrap_or_else(|| "还没发生什么".into());
                // {待整理} was in this until the cards came, and may still be in a rewrite.
                ai::fill(frame, &[("{关系}", &bond), ("{今天}", &today), ("{笔记}", &s.told()), ("{待整理}", "")])
            })
            .unwrap_or_default()
        })
        .clone()
}

// ---------------------------------------------------------------- noting down

/// What a line the model wrote says.
enum Line {
    Add(Card),
    Forget(String),
}

/// The letter a line to remember begins with and what comes after it. The letter by itself:
/// "我们……" isn't about the user.
fn marked(line: &str) -> Option<(char, &str)> {
    const GAP: [char; 4] = [' ', '　', '：', ':'];
    let line = line.trim().trim_start_matches(['-', '·', ' ']);
    let mark = line.chars().next().filter(|c| *c == '忘' || KINDS.iter().any(|k| k.1 == *c))?;
    line[mark.len_utf8()..].starts_with(GAP).then(|| (mark, line[mark.len_utf8()..].trim_matches(GAP)))
}

/// Whether a line is in the form the model was given for what to remember.
pub fn is_note(line: &str) -> bool {
    marked(line).is_some()
}

/// The lines of what the model wrote to remember, on `day`. Anything that isn't in the form
/// it was given (ai/prompts.rs, "notes") is left out.
fn lines(text: &str, day: &str) -> Vec<Line> {
    let mut out = Vec::new();
    const NOTHING: [&str; 4] = ["", "无", "没有", "空"];
    for (mark, rest) in text.lines().filter_map(marked) {
        if mark == '忘' {
            // Copied from the line it was told ("- …"), or from one of its own with the letter
            // and the question; whole, as long as the card is.
            let rest = rest.trim_start_matches(['-', '·', ' ']);
            let what = marked(rest).map_or(rest, |(_, what)| what);
            let what = what.split(['｜', '|']).next().unwrap_or_default().trim();
            if !NOTHING.contains(&what) {
                out.push(Line::Forget(what.to_owned()));
            }
            continue;
        }
        let rest: String = rest.chars().take(CARD_MAX).collect();
        if NOTHING.contains(&rest.as_str()) {
            continue;
        }
        let Some((kind, ..)) = KINDS.iter().find(|k| k.1 == mark) else { continue };
        let mut card = Card { kind: *kind, day: day.to_owned(), ..Default::default() };
        if *kind == Kind::Plan {
            let (what, ask) = rest.split_once(['｜', '|']).unwrap_or((&rest, ""));
            match leading_date(what, day) {
                Some((due, what)) if !what.trim().is_empty() => {
                    (card.text, card.due, card.ask) = (what.trim().to_owned(), due, ask.trim().to_owned());
                }
                // No day to ask on: just something going on.
                _ => (card.kind, card.text) = (Kind::Recent, what.trim().to_owned()),
            }
        } else {
            card.text = rest;
        }
        out.push(Line::Add(card));
    }
    out
}

impl Store {
    /// Puts `lines` into the cards. Gives back whether that changed anything.
    fn take(&mut self, mut lines: Vec<Line>) -> bool {
        let mut new = false;
        // What isn't so any more goes first, for it not to take along what is so now.
        lines.sort_by_key(|l| matches!(l, Line::Add(_)));
        for line in lines {
            new |= match line {
                Line::Add(card) => self.add(card),
                Line::Forget(what) => self.forget_card(&what),
            };
        }
        // On disk at once: quitting doesn't lose it.
        self.save();
        new
    }
}

/// Whether the chat notes things down: not with the part about it, or about memory, emptied.
fn notes(cfg: &Config) -> bool {
    on(cfg) && ["memory", "notes"].iter().all(|key| !ai::part(&cfg.ai.prompts, key).trim().is_empty())
}

/// Whether what the user said sounds like something to remember.
fn telling(said: &str) -> bool {
    SIGNS.split('|').any(|w| said.contains(w))
}

/// Whether chat number `chat` has something left to note down that the user said before.
pub fn missed(chat: u64) -> bool {
    let on = notes(&cfg());
    let open = OPEN.locked();
    on && open.chat == chat && open.missed
}

/// The chat's answer to what the user `said` came in, with `line` to remember (None: it didn't
/// write the line at all). `outside`: it looked at the screen or went online for the answer,
/// where what it read may have told it what to write. Gives back whether something new is
/// remembered.
pub fn noted(app: &AppHandle, chat: u64, day: &str, said: &str, line: Option<&str>, outside: bool) -> bool {
    if !on(&cfg()) {
        return false;
    }
    let found = lines(line.unwrap_or_default(), day);
    let (sure, forgets) = {
        let mut open = OPEN.locked();
        if open.chat != chat || open.forgets != FORGETS.load(Ordering::SeqCst) {
            return false;
        }
        let (sure, left) = settle(open.missed, said, line.is_some(), !found.is_empty(), outside);
        open.missed = left;
        (sure, open.forgets)
    };
    // Under the store's lock, as forgetting is.
    let new = sure && with(|s| FORGETS.load(Ordering::SeqCst) == forgets && s.take(found)).unwrap_or(false);
    if new {
        changed(app);
    }
    new
}

/// Whether what an answer noted down counts, and whether something is left to note down after
/// it. `was`: something was left before it, which it was told. `wrote`: it wrote the line;
/// `found`: with something in it.
fn settle(was: bool, said: &str, wrote: bool, found: bool, outside: bool) -> (bool, bool) {
    let sure = found && !outside;
    // Told that something was left out and writing an empty line again, it means it.
    let settled = sure || (was && wrote && !outside);
    (sure, !settled && (was || found || telling(said)))
}

/// A chat, for memory to go over.
#[derive(Deserialize)]
pub struct ChatLog {
    pub turns: Vec<ai::Turn>,
    /// The chat looked at the screen or went online: only the user's own words go, not
    /// replies that may tell what was there.
    pub private: bool,
    /// What the pet said to start the chat, if it did.
    #[serde(default)]
    pub opener: String,
    /// The day, in words.
    #[serde(default)]
    pub today: String,
    /// The chat was closed on a reply that hadn't come to its end, where it notes things down.
    #[serde(default)]
    pub cut: bool,
}

/// Chat number `chat` closed on `day`. With something left to note down (`missed`), it is gone
/// over once; not if everything was forgotten during it, which it would bring back.
pub async fn merge(app: AppHandle, chat: u64, log: ChatLog, day: String) {
    let config = cfg();
    let cut = log.cut && log.turns.iter().rfind(|t| t.role == "user").is_some_and(|t| telling(&t.text));
    if !notes(&config) || !(cut || missed(chat)) {
        return;
    }
    let forgets = FORGETS.load(Ordering::SeqCst);
    {
        let mut open = OPEN.locked();
        if open.chat == chat {
            open.missed = false;
            if open.since != forgets {
                return;
            }
        }
    }
    let _running = Running::new();
    let system = format!(
        "下面是一只桌宠（“你”）和用户的聊天，里面可能有该记住却没记下的事。今天是{}。找出来，只输出 <m> 那一行，写法是这样：\n{}\n\n已经记着的：\n{}",
        log.today,
        ai::part(&config.ai.prompts, "notes"),
        with(|s| s.told()).unwrap_or_default()
    );
    let answer = ai::complete(&config.ai, &system, &chat_text(&log)).await;
    // Turned off meanwhile.
    if !on(&cfg()) {
        return;
    }
    match answer {
        Ok(text) => {
            let found = lines(&in_tags(&text), &day);
            // Under the store's lock, as forgetting is.
            with(|s| {
                if FORGETS.load(Ordering::SeqCst) == forgets {
                    s.state.last_error.clear();
                    s.take(found);
                }
            });
            changed(&app);
        }
        Err(e) => fail(&app, e),
    }
}

/// What an answer has in its `<m>` tags, one after another; all of it, if it wrote none.
/// Words around them that happen to look like a card aren't one.
fn in_tags(text: &str) -> String {
    if !text.contains("<m>") {
        return text.to_owned();
    }
    text.split("<m>").skip(1).map(|t| t.split("</m>").next().unwrap_or_default()).collect::<Vec<_>>().join("\n")
}

fn fail(app: &AppHandle, e: String) {
    crate::log::error(format_args!("memory: {}", crate::log::outside(&e)));
    with(|s| {
        s.state.last_error = e;
        s.dirty = true;
    });
    changed(app);
}

/// What of one message of the user's goes into tidying the note, in characters: its start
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

/// A chat in lines: the user's words (the ends of long ones), the pet's cut short (or left
/// out, `private`); the latest `CHAT_CHARS` of it.
fn chat_text(log: &ChatLog) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !log.opener.trim().is_empty() {
        lines.push(format!("你（先开的口）：{}", log.opener.trim()));
    }
    for t in &log.turns {
        let text = t.text.trim();
        if text.is_empty() {
            continue;
        }
        if t.role == "user" {
            lines.push(format!("用户：{}", ends_of(text)));
        } else if !log.private {
            // Only enough of it to tell what the user was answering.
            let short: String = text.chars().take(100).collect();
            lines.push(format!("你：{short}{}", if short.len() < text.len() { "…" } else { "" }));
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

// ---------------------------------------------------------------- putting it in order

/// What a dream is told about the days it covers.
fn days_text(days: &BTreeMap<String, Day>) -> String {
    if days.is_empty() {
        return "（这段时间没有记录）".into();
    }
    days.iter().map(|(day, d)| format!("{day}：{}", describe(d))).collect::<Vec<_>>().join("\n")
}

/// What set a dream off.
#[derive(Clone, Copy, PartialEq)]
pub enum Why {
    /// The first sleep of a night window.
    Night,
    /// The first sleep of a nap window: it only dreams.
    Nap,
    /// A new day began with the cards in no order (the pet wasn't asleep that night).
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
/// most the cards are put in order if they need it (`Store::untidy`).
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
            Why::Manual => true,
            Why::Nap => false,
            Why::Night | Why::CatchUp => s.untidy() && s.state.last_dream != day,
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

/// Has the model put the cards in order: it says what to change rather than writing them all
/// again, which would cost more and lose details each time.
async fn tidy(config: &Config, day: &str) -> Result<(), String> {
    let forgets = FORGETS.load(Ordering::SeqCst);
    let Some((cards, days)) = with(|s| {
        let cards: Vec<Card> = s.state.cards.iter().filter(|c| !c.mine).cloned().collect();
        let days: BTreeMap<String, Day> = s.state.pending.range(..day.to_owned()).map(|(d, v)| (d.clone(), v.clone())).collect();
        (cards, days)
    }) else {
        return Err(String::new());
    };
    let rooms: Vec<String> = KINDS.iter().map(|(_, mark, _, room)| format!("{mark} {room} 字")).collect();
    let system = format!(
        "你在帮一只桌宠整理它记得的、关于用户的事。今天是 {day}。下面每行一条：编号、类别（规：规矩；我：关于用户；约：有日子的事；们：一起经历的事；近：最近）、内容。\n\
         - 说的是同一件事的，合成一条；已经过去、不再重要的，删掉；拿不准就不动。\n\
         - 每类的字数上限：{}。超了的，把说法写短，或者删掉最不要紧的。\n\
         - 给了这些天发生的事的话，有值得记住的（反复出现的习惯、一起经历的大事），写成新的“近”或“们”，最多两条，概括着写，别罗列数字，别推测。\n\
         只输出改动，一行一个，没有改动就回“无”：\n\
         删 3\n\
         合 3 5：合并后的内容（只写一个编号，就是改写那一条）\n\
         近 新的内容",
        rooms.join("，")
    );
    let mark = |kind: Kind| KINDS.iter().find(|k| k.0 == kind).map_or('我', |k| k.1);
    let list: Vec<String> = cards.iter().map(|c| format!("{} {} {}", c.id, mark(c.kind), c.line())).collect();
    let user = format!("{}\n\n这些天发生的事（“你”是桌宠）：\n{}", list.join("\n"), days_text(&days));
    let text = ai::complete(&config.ai, &system, &user).await?;
    // Turned off meanwhile.
    if !on(&cfg()) {
        return Err(String::new());
    }
    with(|s| {
        if FORGETS.load(Ordering::SeqCst) != forgets {
            return Err(String::new());
        }
        if let Err(e) = s.rearrange(&text, day, &cards) {
            // Not asked again until something else changes.
            s.state.changes = 0;
            return Err(e);
        }
        let st = &mut s.state;
        st.pending.retain(|d, _| !days.contains_key(d));
        st.changes = 0;
        st.last_dream = day.to_owned();
        st.last_error.clear();
        s.save();
        Ok(())
    })
    .unwrap_or(Err(String::new()))
}

/// The card numbers in `s`, if it is nothing else.
fn numbers(s: &str) -> Option<Vec<u64>> {
    s.split([' ', ',', '，', '、']).filter(|x| !x.is_empty()).map(|x| x.parse().ok()).collect()
}

impl Store {
    /// Makes the changes the model asked for, having `seen` the cards. Those changed meanwhile
    /// stay, and what the user wrote.
    fn rearrange(&mut self, text: &str, day: &str, seen: &[Card]) -> Result<(), String> {
        let mut cards = self.state.cards.clone();
        let mut gone = 0;
        let changed: Vec<u64> = cards.iter().filter(|c| !seen.iter().any(|s| (s.id, &s.text) == (c.id, &c.text))).map(|c| c.id).collect();
        let at = |cards: &[Card], id: u64| cards.iter().position(|c| c.id == id && !c.mine && !changed.contains(&id));
        for line in text.lines().map(str::trim) {
            let mut drop = Vec::new();
            if let Some(ids) = line.strip_prefix('删').and_then(numbers) {
                gone += ids.iter().filter(|id| at(&cards, **id).is_some()).count();
                drop = ids;
            } else if let Some((ids, new)) = line.strip_prefix('合').and_then(|l| l.split_once(['：', ':'])) {
                // Its kind may be copied along.
                let new: String = marked(new).map_or(new.trim(), |(_, new)| new).chars().take(CARD_MAX).collect();
                // One card has no room for what many say.
                let Some(ids) = numbers(ids).filter(|ids| (1..=8).contains(&ids.len()) && !new.is_empty()) else { continue };
                // With one of them changed or forgotten meanwhile, what they say together isn't so.
                let Some(found) = ids.iter().map(|id| at(&cards, *id)).collect::<Option<Vec<usize>>>() else { continue };
                let i = found[0];
                // Only cards of a kind: a plan in with others would lose its day and question.
                if found.iter().any(|j| cards[*j].kind != cards[i].kind) {
                    continue;
                }
                // A plan's day is kept apart from what it is; moved, it is asked about then.
                cards[i].text = match leading_date(&new, day) {
                    Some((due, what)) if cards[i].kind == Kind::Plan && !what.is_empty() => {
                        cards[i].due = due;
                        what.to_owned()
                    }
                    _ => new,
                };
                drop = ids[1..].iter().copied().filter(|id| *id != ids[0]).collect();
            }
            for id in drop {
                if let Some(i) = at(&cards, id) {
                    cards.remove(i);
                }
            }
        }
        // It misunderstood: putting things in order doesn't lose most of them.
        if gone > 2 && gone * 2 > self.state.cards.len() {
            return Err("这次整理要删掉一大半，没有采用".into());
        }
        self.state.cards = cards;
        let new = lines(text, day).into_iter().filter_map(|l| match l {
            Line::Add(c) if matches!(c.kind, Kind::Recent | Kind::Us) => Some(c),
            _ => None,
        });
        for card in new.take(2) {
            self.add(card);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- topics and settings

/// Something to bring up by itself on `day`: a plan whose day is over, or, with `wonder`, a
/// question about the user while it knows little.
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
        let lately = |d: &&String| day_number(d).zip(day_number(day)).is_some_and(|(d, now)| now - d < 30);
        json!({
            "cards": st.cards,
            // How often a rule had to be said again in the last 30 days.
            "again": st.cards.iter().flat_map(|c| &c.again).filter(lately).count(),
            "met": !st.bond.first_met.is_empty(),
            "known": known(&st.bond, day),
            "days": st.bond.days,
            "chats": st.bond.chats,
            "tasks": st.bond.tasks,
            "milestones": names,
            "lastDream": st.last_dream,
            "lastError": st.last_error,
            "dreaming": MANUAL.load(Ordering::SeqCst),
            // A card dropped in the settings that "undo" brings back.
            "undo": s.dropped.is_some(),
        })
    })
    .unwrap_or(Value::Null)
}

/// What the settings page does to the cards.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Edit {
    Add {
        kind: Kind,
        text: String,
        day: String,
    },
    Change {
        id: u64,
        text: String,
    },
    Drop {
        id: u64,
    },
    /// Brings back the last one dropped.
    Undo,
    /// Forgets everything: the cards, the bond, the days.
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
    let mut open = OPEN.locked();
    open.told = None;
    open.missed &= !forget;
    drop(open);
    changed(app);
}

impl Store {
    fn edit(&mut self, edit: Edit) {
        // On one line: the chat is told a card a line, and copies one line to forget it.
        let short = |text: String| text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(CARD_MAX).collect::<String>();
        let at = |s: &Store, id: u64| s.state.cards.iter().position(|c| c.id == id);
        match edit {
            Edit::Add { kind, text, day } => {
                let text = short(text);
                if !text.is_empty() {
                    self.push(Card { kind, text, day, mine: true, ..Default::default() });
                }
            }
            Edit::Change { id, text } => {
                let text = short(text);
                if let Some(i) = at(self, id).filter(|_| !text.is_empty()) {
                    let c = &mut self.state.cards[i];
                    c.mine |= c.text != text;
                    c.text = text;
                }
            }
            Edit::Drop { id } => {
                if let Some(i) = at(self, id) {
                    self.dropped = Some(self.state.cards.remove(i));
                }
            }
            Edit::Undo => self.state.cards.extend(self.dropped.take()),
            Edit::Forget => return self.forget(),
        }
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: &str = "2026-12-04";

    fn store_in(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("clawd-pet-memory-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Store { dir, state: State::default(), dirty: false, dropped: None }
    }

    fn texts(s: &Store) -> Vec<&str> {
        s.state.cards.iter().map(|c| c.text.as_str()).collect()
    }

    #[test]
    fn a_long_text_is_gone_over_by_its_ends() {
        let turn = |role: &str, text: String| ai::Turn { role: role.into(), text, ..Default::default() };
        let log = |turns| ChatLog { turns, private: false, opener: String::new(), today: String::new(), cut: false };
        let long = format!("帮我看看这段日志：{}最后报错了", "行".repeat(50_000));
        let text = chat_text(&log(vec![turn("user", long), turn("assistant", "好".into()), turn("user", "谢谢".into())]));
        assert!(text.starts_with("用户：帮我看看这段日志") && text.contains("最后报错了") && text.ends_with("用户：谢谢"));
        assert!(text.chars().count() < SAID_HEAD + SAID_TAIL + 100);
        // A long chat: its latest part.
        let text = chat_text(&log((0..60).map(|i| turn("user", format!("{i}{}", "话".repeat(1000)))).collect()));
        assert!(text.chars().count() <= CHAT_CHARS);
        assert!(text.lines().last().unwrap().starts_with("用户：59话") && !text.contains("用户：0话"));
    }

    #[test]
    fn what_the_model_writes_becomes_cards() {
        let mut s = store_in("lines");
        let text = "规 要命令时：只给命令\n- 我 养了只猫叫小白\n约 12-08 面试｜面试顺利吗？\n约 下周搬家\n近 无\n我们聊得很开心\n随便写的";
        assert!(s.take(lines(text, TODAY)));
        assert_eq!(texts(&s), ["要命令时：只给命令", "养了只猫叫小白", "面试", "下周搬家"]);
        let plan = &s.state.cards[2];
        assert_eq!((plan.kind, plan.due.as_str(), plan.ask.as_str()), (Kind::Plan, "2026-12-08", "面试顺利吗？"));
        assert_eq!(s.state.cards[3].kind, Kind::Recent);
        // On disk already.
        assert!(std::fs::read_to_string(s.dir.join("state.json")).unwrap().contains("小白"));
        // The same again changes nothing; changed, it takes the old one's place.
        let changes = s.state.changes;
        assert!(!s.take(lines("我 养了只猫叫小白\n约 12-08 面试", TODAY)));
        assert_eq!((s.state.changes, s.state.cards[2].ask.as_str()), (changes, "面试顺利吗？"));
        assert!(s.take(lines("我 不喜欢喝咖啡\n我 喜欢喝咖啡", TODAY)));
        assert!(texts(&s).contains(&"喜欢喝咖啡") && !texts(&s).contains(&"不喜欢喝咖啡"));
        // However it is put right, what is so now stays.
        assert!(s.take(lines("我 不喜欢喝咖啡\n忘 喜欢喝咖啡", TODAY)));
        assert!(texts(&s).contains(&"不喜欢喝咖啡") && !texts(&s).contains(&"喜欢喝咖啡"));
        // Another cat is another card, and another day another plan.
        assert!(s.take(lines("我 用户家里养了只猫叫小白\n我 用户家里养了只猫叫小黑\n约 12-15 面试", TODAY)));
        assert!(texts(&s).contains(&"用户家里养了只猫叫小白") && texts(&s).contains(&"用户家里养了只猫叫小黑"));
        assert_eq!(texts(&s).iter().filter(|t| **t == "面试").count(), 2);
        // A plan goes by the line the chat is told.
        assert!(s.take(lines("忘 约 12-08 面试｜面试顺利吗？\n忘 我 用户家里养了只猫叫小黑", TODAY)));
        assert!(!texts(&s).contains(&"用户家里养了只猫叫小黑") && texts(&s).contains(&"用户家里养了只猫叫小白"));
        assert!(s.state.cards.iter().any(|c| c.due == "2026-12-15") && !s.state.cards.iter().any(|c| c.due == "2026-12-08"));
        assert!(!s.take(lines("忘 喜欢滑雪\n忘 12-08 面试\n忘 喜欢喝咖啡", TODAY)));
        // Much alike, and not the same.
        let n = s.state.cards.len();
        s.take(lines(
            "我 爱喝茶\n我 爱喝奶茶\n我 用户对青霉素过敏\n我 用户妈妈对青霉素过敏\n我 在写 C++\n我 在写 C#\n规 别发 😂\n规 别发 🙏",
            TODAY,
        ));
        assert_eq!(s.state.cards.len(), n + 8);
        // Forgotten once, and nobody else's with it.
        assert!(s.take(lines("忘 用户对青霉素过敏", TODAY)) && !s.take(lines("忘 对青霉素过敏\n忘 用户对青霉素过敏", TODAY)));
        // Called off, it isn't asked about.
        s.take(lines("约 12-20 去爬山｜好玩吗？\n约 12-20 不去爬山了", TODAY));
        let hike: Vec<&Card> = s.state.cards.iter().filter(|c| c.text.contains("爬山")).collect();
        assert_eq!((hike.len(), hike[0].ask.as_str()), (1, ""));
        // Copied from the list it was told, "- " and all.
        assert!(s.take(lines("忘 - 爱喝奶茶\n忘 · 我 在写 C#", TODAY)));
        assert!(!texts(&s).contains(&"爱喝奶茶") && !texts(&s).contains(&"在写 C#") && texts(&s).contains(&"爱喝茶"));
        // A card as long as they come, with its letter.
        let long = "长".repeat(CARD_MAX);
        s.take(lines(&format!("我 {long}"), TODAY));
        assert!(texts(&s).contains(&long.as_str()));
        assert!(s.take(lines(&format!("忘 我 {long}"), TODAY)) && !texts(&s).contains(&long.as_str()));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn a_rule_said_again_counts_and_comes_first() {
        let mut s = store_in("again");
        s.take(lines("规 要命令时：只给命令\n规 打招呼时：别叫宝宝", TODAY));
        // The same day, it is still the same correction.
        s.take(lines("规 要命令时：只给命令", TODAY));
        assert!(s.state.cards[0].again.is_empty());
        assert!(s.take(lines("规 要命令时：只给命令。", "2026-12-06")));
        assert_eq!((s.state.cards.len(), s.state.cards[0].again.len()), (2, 1));
        // One about something else doesn't take its place.
        s.take(lines("规 打招呼时：别叫老板", "2026-12-07"));
        assert_eq!(s.state.cards.len(), 3);
        assert!(s.told().lines().nth(1).unwrap().contains("只给命令"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn what_wasnt_noted_down_is_left_for_the_next_message() {
        let said = "记住我不吃香菜";
        assert_eq!(settle(false, "今天好冷", true, false, false), (false, false));
        assert_eq!(settle(false, said, true, true, false), (true, false));
        assert_eq!(settle(false, said, true, false, false), (false, true));
        // Told, it writes it; or it looked again, and there is nothing.
        assert_eq!(settle(true, "嗯", true, true, false), (true, false));
        assert_eq!(settle(true, "嗯", true, false, false), (false, false));
        // A model that never writes the line.
        assert_eq!(settle(true, "嗯", false, false, false), (false, true));
        assert_eq!(settle(false, "今天好冷", false, false, false), (false, false));
        // With a page or the screen read for the answer, nothing is noted down then.
        assert_eq!(settle(false, "周六大阪天气？", true, true, true), (false, true));
    }

    #[test]
    fn days_are_read_however_written() {
        let day = |s: &str| leading_date(s, TODAY).map(|(d, rest)| format!("{d}|{rest}"));
        assert_eq!(day("12-08 面试").as_deref(), Some("2026-12-08|面试"));
        assert_eq!(day("12 月 8 日面试").as_deref(), Some("2026-12-08|面试"));
        assert_eq!(day("2027/1/5 体检").as_deref(), Some("2027-01-05|体检"));
        assert_eq!(day("01-05 2 点体检").as_deref(), Some("2027-01-05|2 点体检"));
        assert_eq!(day("12-01 搬家").as_deref(), Some("2026-12-01|搬家"));
        assert_eq!(leading_date("12-30 体检", "2027-01-03").unwrap().0, "2026-12-30");
        for what in ["年会", "日语考试", "月考", "号召", ".NET 培训"] {
            assert_eq!(day(&format!("12-08 {what}")), Some(format!("2026-12-08|{what}")));
        }
        assert_eq!(day("12月8号 日语考试").as_deref(), Some("2026-12-08|日语考试"));
        assert_eq!(day("12-08号 面试").as_deref(), Some("2026-12-08|面试"));
        assert_eq!(day("下周面试"), None);
        assert_eq!(day("13-40 x"), None);
        assert_eq!(date_in("用户 3 天后的 12 月 8 日有面试", TODAY).as_deref(), Some("2026-12-08"));
        assert_eq!(date_in("用户写了 3 个版本", TODAY), None);
    }

    #[test]
    fn the_old_note_becomes_cards() {
        let mut s = store_in("note");
        s.state.bond.last_day = TODAY.into();
        s.state.memos = vec![json!({ "action": "add", "text": "用户爱喝茶" }), json!({ "action": "forget", "text": "一起过了生日" })];
        s.take_note("【用户是谁】用户写代码。用户在做桌宠。\n\n【喜好与习惯】（暂无）\n【相处约定】不叫用户宝宝。\n【最近】用户 12 月 20 日面试。用户 9 月 20 日入职。\n【我们之间】一起过了生日。");
        // The first is the latest.
        let mut kinds: Vec<(Kind, &str)> = s.state.cards.iter().map(|c| (c.kind, c.text.as_str())).collect();
        assert_eq!(kinds.pop(), Some((Kind::About, "用户爱喝茶")));
        kinds.reverse();
        assert_eq!(
            kinds,
            [
                (Kind::About, "用户写代码"),
                (Kind::About, "用户在做桌宠"),
                (Kind::Rule, "不叫用户宝宝"),
                (Kind::Plan, "用户 12 月 20 日面试"),
                (Kind::Recent, "用户 9 月 20 日入职"),
            ]
        );
        assert!(s.state.note_taken);
        // Whatever the user made of it, nothing is lost.
        let mut s = Store { dir: s.dir, state: State::default(), dirty: false, dropped: None };
        s.take_note(&format!("我养了两只猫，别叫我宝宝\n【随便】{}", "一二三四五六七八九，".repeat(25)));
        assert_eq!(s.state.cards.len(), 4);
        assert_eq!(texts(&s)[3], "我养了两只猫，别叫我宝宝");
        assert_eq!(s.state.cards.iter().map(|c| c.text.chars().count()).collect::<Vec<_>>(), [50, 100, 100, 12]);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn what_is_over_goes() {
        let mut s = store_in("expire");
        s.take(lines("近 在加班\n约 12-08 面试｜顺利吗？\n我 养猫", TODAY));
        s.state.cards[1].mine = true;
        s.state.pending.insert(TODAY.into(), Day { rough: 1, ..Day::default() });
        s.expire("2026-12-15");
        assert_eq!(texts(&s), ["在加班", "面试", "养猫"]);
        s.expire("2026-12-19");
        assert_eq!(texts(&s), ["养猫"]);
        assert!(s.state.pending.is_empty());
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn it_asks_when_the_day_is_over() {
        let mut s = store_in("topic");
        s.take(lines("约 12-08 面试｜面试顺利吗？", TODAY));
        assert_eq!(s.topic("2026-12-08", false), None);
        assert_eq!(s.topic("2026-12-09", false).as_deref(), Some("面试顺利吗？"));
        assert_eq!(s.topic("2026-12-10", false), None);
        assert_eq!((s.state.cards[0].kind, s.state.cards[0].text.as_str()), (Kind::Recent, "12-08 面试"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn it_asks_less_when_nobody_answers() {
        let mut s = store_in("wonder");
        let mut asked = |day: &str| s.topic(day, true).is_some();
        assert!(asked("2026-12-01") && !asked("2026-12-03") && asked("2026-12-04"));
        // Twice unanswered: twice as long; three times: two weeks.
        assert!(!asked("2026-12-07") && asked("2026-12-10"));
        assert!(!asked("2026-12-20") && asked("2026-12-24"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn tidying_changes_only_what_it_says() {
        let mut s = store_in("tidy");
        s.take(lines("我 养了只猫\n我 猫的名字是小白\n约 12-08 面试｜顺利吗？\n近 在加班\n我 爱喝茶", TODAY));
        s.state.cards[4].mine = true;
        let tidy = |s: &mut Store, text: &str| s.rearrange(text, TODAY, &s.state.cards.clone());
        tidy(&mut s, "合 1 2：养了只猫叫小白\n合 3：约 12-08 去面试\n删 4\n删 5\n合 5 次加班：x\n近 常忙到凌晨\n规 别的").unwrap();
        assert_eq!(texts(&s), ["养了只猫叫小白", "去面试", "爱喝茶", "常忙到凌晨"]);
        assert_eq!(s.state.cards[1].due, "2026-12-08");
        tidy(&mut s, "无").unwrap();
        assert_eq!(s.state.cards.len(), 4);
        // Most of it gone is a misunderstanding.
        for i in 0..10 {
            s.push(Card { text: format!("第 {i} 件事"), ..Default::default() });
        }
        let ids: Vec<String> = s.state.cards.iter().map(|c| c.id.to_string()).collect();
        assert!(tidy(&mut s, &format!("删 {}", ids.join(" "))).is_err());
        assert_eq!(s.state.cards.len(), 14);
        // Putting many together isn't; and what changed since it looked stays.
        let seen = s.state.cards.clone();
        s.state.cards[13].text = "改过了".into();
        let last = seen[13].id;
        s.rearrange(&format!("合 {}：许多事\n合 {} {}：别的事\n删 {last}", ids[4..9].join(" "), ids[9], ids[10]), TODAY, &seen).unwrap();
        assert_eq!(s.state.cards.len(), 9);
        assert_eq!(texts(&s)[8], "改过了");
        s.rearrange(&format!("合 {} {last}：没改的样子\n合 {} {}：同一条", ids[0], ids[1], ids[1]), TODAY, &seen).unwrap();
        assert_eq!((s.state.cards.len(), texts(&s)[0], texts(&s)[1]), (9, "养了只猫叫小白", "同一条"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn the_user_edits_cards() {
        let mut s = store_in("edit");
        s.take(lines("我 养猫", TODAY));
        s.edit(Edit::Change { id: 1, text: "养了两只猫".into() });
        assert!(s.state.cards[0].mine);
        // A chat doesn't change what the user wrote.
        s.take(lines("我 养了两只猫呀", TODAY));
        assert_eq!(texts(&s), ["养了两只猫"]);
        // Put right in a chat, both are there.
        s.take(lines("我 没养两只猫", TODAY));
        assert_eq!(texts(&s), ["养了两只猫", "没养两只猫"]);
        // And back: only the user's own is left.
        assert!(s.take(lines("我 养了两只猫", TODAY)));
        assert_eq!(texts(&s), ["养了两只猫"]);
        s.edit(Edit::Drop { id: 1 });
        assert!(s.state.cards.is_empty());
        s.edit(Edit::Undo);
        assert_eq!(texts(&s), ["养了两只猫"]);
        s.edit(Edit::Add { kind: Kind::Rule, text: " 别叫宝宝 ".into(), day: TODAY.into() });
        assert_eq!(texts(&s), ["养了两只猫", "别叫宝宝"]);
        // Pasted over lines, it is one line, and the chat can copy it to forget it.
        s.edit(Edit::Change { id: 1, text: "养了\n两只猫\r\n 都很乖".into() });
        assert_eq!(texts(&s)[0], "养了 两只猫 都很乖");
        assert!(s.take(lines("忘 我 养了 两只猫 都很乖", TODAY)) && texts(&s) == ["别叫宝宝"]);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn what_earlier_versions_left_is_kept() {
        let s = store_in("earlier");
        // Quit in the middle of a dream: those days are still to come.
        let old = r#"{ "noteTaken": true, "pending": { "2026-12-03": { "chats": 1, "git": { "push": 1 } } },
            "dreaming": { "2026-12-03": { "chats": 2, "git": { "push": 2 } }, "2026-12-02": { "petted": 3 } },
            "cards": [{ "id": 1, "kind": "recent", "text": "在搬家" }] }"#;
        std::fs::write(s.dir.join("state.json"), old).unwrap();
        let mut s = Store { state: store::load(&s.dir.join("state.json")), dir: s.dir, dirty: false, dropped: None };
        s.take_dreaming();
        assert!(s.dirty && s.state.dreaming.is_empty());
        let day = &s.state.pending["2026-12-03"];
        assert_eq!((day.chats, day.git["push"], s.state.pending["2026-12-02"].petted), (3, 3, 3));
        s.save();
        assert!(!std::fs::read_to_string(s.dir.join("state.json")).unwrap().contains("dreaming"));
        // A card without a day is from the first day it is looked at, and goes in its time.
        s.expire(TODAY);
        assert_eq!(s.state.cards[0].day, TODAY);
        s.expire("2026-12-30");
        assert!(s.state.cards.is_empty());
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn a_card_too_long_to_tell_leaves_room_for_others() {
        let mut s = store_in("told");
        s.push(Card { text: "长".repeat(400), day: TODAY.into(), ..Default::default() });
        s.push(Card { text: "爱喝茶".into(), day: "2026-12-01".into(), ..Default::default() });
        let told = s.told();
        assert!(told.contains("- 爱喝茶") && !told.contains("长长"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn only_the_tags_of_an_answer_are_noted() {
        let answer = "我：这段不算\n近 这也不算\n<m>我 爱喝茶\n约 12-08 面试｜顺利吗？</m>\n我 不算";
        let found = lines(&in_tags(answer), TODAY);
        assert_eq!(found.len(), 2);
        assert_eq!(lines(&in_tags("我 爱喝茶"), TODAY).len(), 1);
        assert_eq!(lines(&in_tags("<m>我 爱喝茶"), TODAY).len(), 1);
    }

    #[test]
    fn tidying_keeps_kinds_apart_and_plans_dated() {
        let mut s = store_in("tidy-kinds");
        s.take(lines("约 12-08 面试｜顺利吗？\n我 在找工作", TODAY));
        let tidy = |s: &mut Store, text: &str| s.rearrange(text, TODAY, &s.state.cards.clone());
        tidy(&mut s, "合 1 2：12-08 面试，在找工作").unwrap();
        assert_eq!(texts(&s), ["面试", "在找工作"]);
        tidy(&mut s, "合 1：12-10 面试").unwrap();
        let plan = &s.state.cards[0];
        assert_eq!((plan.text.as_str(), plan.due.as_str(), plan.ask.as_str()), ("面试", "2026-12-10", "顺利吗？"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn forgetting_leaves_no_copy() {
        let mut s = store_in("forget");
        s.take(lines("我 养了一只猫", TODAY));
        for name in ["note.md", "note.md.bad", "state.json.bad", "state.json.bad2"] {
            std::fs::write(s.dir.join(name), "养了一只猫").unwrap();
        }
        s.forget();
        assert!(s.state.last_id > 0);
        let left: Vec<String> = std::fs::read_dir(&s.dir).unwrap().flatten().map(|e| std::fs::read_to_string(e.path()).unwrap()).collect();
        assert_eq!(left.len(), 1);
        assert!(!left[0].contains('猫'));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn day_numbers() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2026-03-01").zip(day_number("2026-02-28")).map(|(a, b)| a - b), Some(1));
        assert_eq!(day_number("2024-03-01").zip(day_number("2024-02-28")).map(|(a, b)| a - b), Some(2));
        assert_eq!(day_number("2027-01-01").zip(day_number("2026-12-31")).map(|(a, b)| a - b), Some(1));
        assert_eq!(day_number("nope"), None);
        let bond = Bond { first_met: "2026-11-14".into(), ..Bond::default() };
        assert_eq!(known(&bond, "2026-11-20"), 7);
    }

    #[test]
    fn a_day_in_words() {
        let mut d = Day { late: "02:30".into(), holidays: vec!["生日".into()], ..Day::default() };
        d.projects.insert("pet".into(), [3, 13]);
        assert_eq!(describe(&d), "用户用 Claude Code 完成了 3 个任务（pet 3 个，共约 13 分钟）；忙到凌晨 02:30；过了生日");
    }
}
