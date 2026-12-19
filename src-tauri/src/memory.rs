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

mod chat;
mod edit;
mod events;
mod notes;
mod parse;
mod run;

pub use chat::{for_chat, read, ForChat};
pub use edit::{edit, snapshot, topic, Edit};
pub use events::{day_number, event, Reply};
pub use notes::{Bond, Day, Line, Made, Note};
pub use run::{change, dream, reflect, unchange, ChatLog, Why};

use events::*;
use notes::*;
use parse::*;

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
    use super::run::*;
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
