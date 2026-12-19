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
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{AppHandle, Emitter};

mod chat;
mod edit;
mod events;
mod notes;
mod parse;
mod run;
#[cfg(test)]
mod testing;

pub use chat::{for_chat, read};
pub use edit::{edit, snapshot, topic, Edit};
pub use events::{day_number, event, Reply};
pub use notes::Made;
pub use run::{change, dream, reflect, unchange, ChatLog, Why};

use notes::{Open, Store};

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
/// Lines of a note told word for word, the latest, at most: those about the user and their
/// wishes go into every chat however many the notes are. The rest are read with `memory_read`.
const TOLD_LINES_MAX: usize = 40;
/// What a model without tools is told of the notes, at most, in characters: it can't read the
/// rest, but every request carries all of it.
const WHOLE_HARD_MAX: usize = 12_000;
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
/// themselves in its place (settings-memory.js says so as they write): it goes at the start of every
/// chat, as the notes do, so it can't be as long as they like.
const PORTRAIT_MAX: usize = 400;
const PORTRAIT_MINE_MAX: usize = 2000;
/// Things to ask about picked at once, at most; days they are good for; and as long as one is.
const ASKS_MAX: usize = 2;
const ASK_DAYS: i64 = 3;
const ASK_MAX: usize = 60;
/// Things asked about that are kept, so as not to be picked again.
const ASKED_MAX: usize = 30;

static STORE: Mutex<Option<Store>> = Mutex::new(None);
/// Writes state.json out of the store's lock.
static SAVER: store::Saver = store::Saver::new();
/// Something saved under the store's lock is to be written once it is let go (`with`).
static SAVE_NOW: AtomicBool = AtomicBool::new(false);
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

/// A dream is under way, whatever started it: another (the night's and the one to catch up
/// on, as the pet starts in its sleep window) waits for the next time, and doesn't pay for the
/// same tidying twice, nor puts its own over what the first one did.
static DREAMING: AtomicBool = AtomicBool::new(false);

/// Holds a flag (`MANUAL`, `DREAMING`) for as long as it lives.
struct Hold(&'static AtomicBool);

impl Hold {
    /// None if it is held already.
    fn take(flag: &'static AtomicBool) -> Option<Hold> {
        (!flag.swap(true, Ordering::SeqCst)).then_some(Hold(flag))
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn cfg() -> Config {
    CONFIG.get().map(|c| c.locked().clone()).unwrap_or_default()
}

/// Whether the pet remembers anything.
pub fn on(cfg: &Config) -> bool {
    cfg.ai.enabled && cfg.memory.enabled
}

/// Runs `f` on the store, and writes it after letting go of the lock if `f` saved it.
fn with<R>(f: impl FnOnce(&mut Store) -> R) -> Option<R> {
    let r = STORE.locked().as_mut().map(f);
    if SAVE_NOW.swap(false, Ordering::SeqCst) {
        flush();
    }
    r
}

/// Reads what was remembered, at startup.
pub fn load(dir: PathBuf, config: Arc<Mutex<Config>>) {
    let _ = CONFIG.set(config);
    let mut s = Store { state: store::load(&dir.join("state.json")), dir, dirty: false, dropped: None, forgot: 0, unchange: None };
    s.migrate();
    // What migrate saved is written by the next round of saving, not by whichever `with` comes
    // first (a command on the main thread, likely).
    SAVE_NOW.store(false, Ordering::SeqCst);
    *STORE.locked() = Some(s);
}

/// Writes the state if it changed, after letting go of the store's lock. Called every couple
/// of seconds and on quitting, and at once for a change saved (`Store::save`). Kept to be
/// written again if it doesn't go through (a virus scanner holding the file).
pub fn flush() {
    let Some((path, n, text)) = STORE.locked().as_mut().and_then(Store::take_text) else { return };
    SAVER.write(n, &path, &text, || {
        if let Some(s) = STORE.locked().as_mut() {
            s.dirty = true;
        }
    });
}

/// As the pet quits: a write under way is waited for (`store::Saver::settle`), then whatever
/// is still to be written is.
pub fn settle() {
    // Waits again after: the saving thread may have taken the data between the first wait
    // and the flush, which then finds nothing to write.
    SAVER.settle();
    flush();
    SAVER.settle();
}

/// Tells the settings page to show the memory again.
fn changed(app: &AppHandle) {
    app.emit_to("settings", "memory", ()).or_log("emit memory");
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
pub fn memory_reflect(chat: u64, history: Vec<ai::Turn>, log: ChatLog, day: String, app: AppHandle) {
    // Now, before another chat's turns come in.
    let last = ai::last_of(chat);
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
