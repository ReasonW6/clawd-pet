//! Chatting with an AI model in bubbles above the pet. The front end keeps the
//! conversation, as plain text, only while the chat is open, and sends all of it with
//! each message; the conversation itself is written nowhere (with memory on,
//! memory.rs keeps what is worth remembering). Replies stream back as `ai`
//! events `{ id, kind, text }`: kind is "text" (more of the reply), "unsay" (what came
//! last was thinking: text is the whole reply without it), what it does on the way, each
//! where it comes in the text: "look" (taking a screenshot; "look-shot" once it is there, with
//! its number for the page to show it by, "look-fail" if that failed, "blind" when the model
//! can't take images), "web-start" then "web-done" or "web-fail"
//! for each time it goes online (`Speaker::web`; speaker.rs tells what they carry), "sources"
//! (the pages it found or read, by the numbers the reply points at them with: `exa::Source`;
//! sent just before the "web-done" of the search or the reading they are from),
//! "recall" (text is the notes it reads), "setting" (text says what changed), "file" (the name
//! of the one it reads; "file-fail" if that failed), "claude-ask" (where to open Claude is up to
//! the user, text has what for: `answer_claude`), "claude" (it is open, where is in `end`;
//! "claude-no" when the user wouldn't, "claude-fail" when it couldn't, with `why`; `bare` in
//! each: it was only to be opened, no work went to it), and "round"
//! once the tools of a round have run: what it says from there on is about what they gave;
//! "retry" (a request went wrong and is sent again after a moment, going on from what it had
//! said: `Again`, `Going`);
//! "asked-tail" (what goes after the question from then on, once a search turned down took
//! the line about links out; `Turn::tail`), "shorten" (the chat is too long for the model;
//! shorten.rs) then, once that got an answer, "short" (text is the chat to go on with),
//! "done" (text "refused" when the model declined) or "error".
//!
//! Two wire formats cover the providers: OpenAI's chat completions, which most of them
//! speak, and Anthropic's messages. When the user allows it, the model gets a tool that
//! takes a screenshot of the pet's monitor (screen.rs) and decides itself when to use it.
//! A screenshot only lives for the turn it was taken in. For going online the user picks
//! the provider's own web search, where it has one that the model calls when it wants
//! (`Search`), or a search tool the pet runs itself through Exa (`exa_search`), with
//! one for reading the pages it found (`exa_fetch`). Files the user gives go along with their
//! message (files.rs); work on the user's files goes to Claude Code (handoff.rs).

mod brief;
mod exa;
mod fail;
pub mod files;
pub mod icons;
mod office;
pub mod pictures;
mod prompts;
mod providers;
mod shorten;
mod speaker;
mod target;
mod tools;
pub mod usage;
mod wire;
use crate::config::AiConfig;
use crate::handoff::{self, End, Way};
use crate::lock::Locked;
use crate::log::OrLog;
use crate::screen;
use base64::Engine;
use exa::{
    exa_fetch, exa_search, links_in, norm, seen_add, seen_has, seen_open, Ask, WebFail, ENOUGH, EXA_CALLS_FREE, EXA_CALLS_KEY, EXA_KEY_URL,
    MAX_DEEP, MAX_PAGES, PAGE_CHARS, SEARCH_CHARS, TURN_CHARS, TURN_FLOOR,
};
use fail::{describe, explain, net, passing, refuses_tools, rejects_images, rejects_search, status, too_long, Fail};
pub use prompts::{fill, inner, part, persona_prompt, prompts, Persona, PromptPart, System, PERSONAS};
use prompts::{system_prompt, Facts, Sight, Web};
pub use providers::{Provider, PROVIDERS};
use providers::{Search, Wire};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use shorten::{halve_results, shorten};
use speaker::Speaker;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
pub use target::key_address;
use target::{client, target, Target};
use tauri::{AppHandle, Emitter, Manager};
use tools::{has_link, opens_pages, Kit, CLAUDE_TOOL, FETCH_TOOL, FILE_TOOL, MAX_NOTES, MEMORY_TOOL, SEARCH_TOOL, SETTING_TOOL, TOOL};
use wire::{send, Round};

/// Settings one turn may change.
const MAX_SETTINGS: usize = 3;

/// Times a chat is put shorter for one turn.
const MAX_SHORTENED: usize = 3;

/// Rounds of tool calls in one turn, and screenshots among them.
const MAX_ROUNDS: usize = 8;
const MAX_SHOTS: usize = 2;

/// One message of the conversation so far.
#[derive(Clone, Default, Deserialize, Serialize)]
pub struct Turn {
    pub(crate) role: String,
    pub(crate) text: String,
    /// Put shorter by the model (shorten.rs): not all of it is in the user's words.
    #[serde(default)]
    pub(crate) short: bool,
    /// What goes to the model after it and the user doesn't see: the reminder after the
    /// user's (brief.rs).
    #[serde(default)]
    pub(crate) tail: String,
    /// The files the user gave with it, by number (files.rs).
    #[serde(default)]
    pub(crate) files: Vec<u64>,
    /// Words from the chat that the user's message is about, picked there and quoted. Not the
    /// user's own: a link in them isn't one the user gave, and memory doesn't take them for
    /// something the user said.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) quotes: Vec<String>,
}

impl Turn {
    /// What it quotes, as Markdown has it, with a blank line after; empty with nothing quoted.
    fn quoted(&self) -> String {
        let quote = |q: &String| q.lines().map(|l| format!("> {l}").trim_end().to_owned() + "\n").collect::<String>() + "\n";
        self.quotes.iter().filter(|q| !q.trim().is_empty()).map(quote).collect()
    }
}

/// Whether the user gave any files in the chat: like a screenshot, not something to let out.
fn gave_files(history: &[Turn]) -> bool {
    history.iter().any(|h| !h.files.is_empty())
}

/// Has the words in the pictures the user gave ready, for a model that takes none
/// (`files::recognise`).
async fn recognise(history: &[Turn]) {
    let ids: Vec<u64> = history.iter().flat_map(|h| h.files.iter().copied()).collect();
    if !ids.is_empty() {
        tauri::async_runtime::spawn_blocking(move || files::recognise(&ids)).await.or_log("recognise words");
    }
}

/// Where the pet is, for taking a screenshot of its monitor without it.
pub struct Eye {
    pub hwnd: isize,
    pub x: i32,
    pub y: i32,
}

/// The chat whose events still go out; anything else has been closed.
static CURRENT: AtomicU64 = AtomicU64::new(0);

/// Models that turned the screenshot tool down, as "address model": asked without it
/// from then on, until the pet restarts.
static NO_TOOLS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Models that turned a screenshot down, same keys: asked without the screenshot
/// tool from then on, until the pet restarts.
static NO_IMAGES: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Models that turned the provider's web search down (a provider may have it for some
/// of its models only), same keys: asked without it from then on, until the pet restarts.
static NO_SEARCH: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Models that have searched, same keys: one that turns a request down later did so for
/// something else, and keeps its search.
static SEARCHED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Models that were seen to write their thinking into the text with nothing but its end marked
/// (`Thoughts`), same keys: what one of them said before it broke off may be that, so it
/// starts over rather than going on from there (`Going::half`).
static THINKS_ALOUD: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// The task answering the current chat, aborted when another starts or the chat
/// closes, so that a reply nobody will see stops streaming (and billing).
static TASK: Mutex<Option<tauri::async_runtime::JoinHandle<()>>> = Mutex::new(None);

/// Whether models take being asked for the usage, same keys: one that turned it down is asked
/// without it from then on, until the pet restarts.
static COUNTS: Mutex<BTreeMap<String, bool>> = Mutex::new(BTreeMap::new());

fn knows(set: &Mutex<BTreeSet<String>>, key: &str) -> bool {
    set.lock().is_ok_and(|m| m.contains(key))
}

fn remember(set: &Mutex<BTreeSet<String>>, key: String) {
    if let Ok(mut m) = set.lock() {
        m.insert(key);
    }
}

fn stopped(id: u64) -> bool {
    CURRENT.load(Ordering::SeqCst) != id
}

fn emit(app: &AppHandle, id: u64, kind: &str, text: impl Serialize) {
    if !stopped(id) {
        app.emit_to("main", "ai", json!({ "id": id, "kind": kind, "text": text })).or_log("emit ai");
    }
}

async fn look(eye: &Eye) -> Result<String, String> {
    let (hwnd, x, y) = (eye.hwnd, eye.x, eye.y);
    let jpeg = tauri::async_runtime::spawn_blocking(move || screen::capture(hwnd, x, y)).await.map_err(|e| e.to_string())??;
    Ok(base64::engine::general_purpose::STANDARD.encode(jpeg))
}

const SHOT_SENT: &str = "截好了，图在下一条消息里。";
const BLIND: &str = "图发不过去：现在用的模型不支持看图，换个能看图的模型才行。";
/// In place of a screenshot when the turn is too long for the model with it in.
const TOO_BIG: &str = "图加上前面的内容太多，模型装不下，这次没看成。";
/// A turn too long for the model once its tools have run (see `converse`).
const TOO_MUCH: &str = "聊天加上这一轮工具拿到的东西太多了，模型装不下。开个新聊天再问，或者换个上下文更长的模型";

/// Takes the screenshots out of `msgs` (where `push_results` noted them), saying `instead`
/// where each was. In place: what the tools gave stays as it was put shorter.
fn drop_shots(slots: &mut Vec<Slot>, msgs: &mut Vec<Value>, instead: &str) {
    // From the back, so that a dropped message doesn't move the rest.
    slots.sort_by_key(|s| s.at);
    for slot in slots.drain(..).rev() {
        if !slot.keep {
            msgs.remove(slot.at);
            continue;
        }
        let m = &mut msgs[slot.at];
        if m["role"] == "tool" {
            m["content"] = instead.into();
        }
        // An Anthropic shot is a result with blocks in it; the rest are text.
        for b in m["content"].as_array_mut().into_iter().flatten().filter(|b| b["type"] == "tool_result" && b["content"].is_array()) {
            b["content"] = instead.into();
            b["is_error"] = true.into();
        }
    }
}

/// What ends a turn too long once tools have run: not a chat to put shorter.
fn no_restart(f: Fail) -> Fail {
    if too_long(&f) {
        Fail::Other(TOO_MUCH.into())
    } else {
        f
    }
}

/// What a tool gave back.
enum Output {
    /// A screenshot, as base64 JPEG.
    Shot(String),
    /// Pictures in a file, the same, and what to say of them.
    Pictures(String, Vec<String>),
    /// Text for the model, such as search results.
    Text(String),
}

/// A picture as a block of a message.
fn picture(wire: Wire, jpeg: &str) -> Value {
    match wire {
        Wire::OpenAi => json!({ "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{jpeg}") } }),
        Wire::Anthropic => json!({ "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": jpeg } }),
    }
}

/// Where a screenshot (or pictures in a file) went in the messages (see `drop_shots`).
struct Slot {
    at: usize,
    /// The message has more in it than the shot: what the shot was gets words instead.
    /// Otherwise the message is only the shot, and goes.
    keep: bool,
}

/// Adds the results of a round's tool calls. Returns where screenshots went.
fn push_results(wire: Wire, msgs: &mut Vec<Value>, results: Vec<(String, Result<Output, String>)>) -> Vec<Slot> {
    let mut slots = Vec::new();
    match wire {
        Wire::OpenAi => {
            // Tool messages can't carry images; they follow as the user's.
            // Blind, the tool message says so itself and the images go: some providers
            // (Mistral's) want nothing between the tool results and the next reply.
            let mut after = Vec::new();
            for (id, r) in results {
                let (content, caption, jpegs) = match r {
                    Ok(Output::Shot(jpeg)) => (SHOT_SENT.to_owned(), "（刚截的屏幕）".to_owned(), vec![jpeg]),
                    Ok(Output::Pictures(said, jpegs)) => (format!("{said}\n图在下一条消息里。"), format!("（{said}）"), jpegs),
                    Ok(Output::Text(s)) | Err(s) => (s, String::new(), Vec::new()),
                };
                if !jpegs.is_empty() {
                    slots.push(Slot { at: msgs.len(), keep: true });
                    after.push(json!({ "type": "text", "text": caption }));
                    after.extend(jpegs.iter().map(|jpeg| picture(wire, jpeg)));
                }
                msgs.push(json!({ "role": "tool", "tool_call_id": id, "content": content }));
            }
            if !after.is_empty() {
                slots.push(Slot { at: msgs.len(), keep: false });
                msgs.push(json!({ "role": "user", "content": after }));
            }
        }
        Wire::Anthropic => {
            let result = |id: &str, content: Value| json!({ "type": "tool_result", "tool_use_id": id, "content": content });
            let mut pictured = false;
            let mut content = Vec::new();
            for (id, r) in &results {
                content.push(match r {
                    Ok(Output::Shot(jpeg)) => {
                        pictured = true;
                        result(id, json!([picture(wire, jpeg)]))
                    }
                    Ok(Output::Pictures(said, jpegs)) => {
                        pictured = true;
                        let mut blocks = vec![json!({ "type": "text", "text": said })];
                        blocks.extend(jpegs.iter().map(|jpeg| picture(wire, jpeg)));
                        result(id, blocks.into())
                    }
                    Ok(Output::Text(s)) => result(id, s.as_str().into()),
                    Err(e) => {
                        let mut failed = result(id, e.as_str().into());
                        failed["is_error"] = true.into();
                        failed
                    }
                });
            }
            if pictured {
                slots.push(Slot { at: msgs.len(), keep: true });
            }
            msgs.push(json!({ "role": "user", "content": content }));
        }
    }
    slots
}

/// How long to wait before sending what went wrong again, the first time, the second...
const WAITS: &[u64] = &[1000, 3000, 8000, 15000];

/// The most times in a row, whatever the settings say.
const MAX_RETRIES: u32 = 10;

/// Sending a request that went wrong in passing (`passing`) again by itself.
struct Again<'a> {
    app: &'a AppHandle,
    id: u64,
    /// Times in a row, at most (`AiConfig::retries`), and so far.
    most: u32,
    done: u32,
}

impl<'a> Again<'a> {
    fn new(app: &'a AppHandle, id: u64, most: u32) -> Self {
        Self { app, id, most: most.min(MAX_RETRIES), done: 0 }
    }

    fn left(&self) -> bool {
        self.done < self.most && !stopped(self.id)
    }

    /// Tells the front end ("retry": which time it is, of how many, what went wrong, and how
    /// many seconds the request `took` to), and waits for the moment to send it again. False
    /// when the chat was stopped, closed or moved on to a new message meanwhile: then nothing
    /// is sent again.
    async fn wait(&mut self, why: &str, took: Duration) -> bool {
        let ms = WAITS[WAITS.len().min(self.done as usize + 1) - 1];
        self.done += 1;
        let secs = took.as_secs();
        crate::log::error(format_args!("chat, trying again ({}/{}) after {secs} s: {}", self.done, self.most, crate::log::outside(why)));
        emit(self.app, self.id, "retry", json!({ "n": self.done, "of": self.most, "why": why, "secs": secs }));
        let ms = if cfg!(test) { ms / 100 } else { ms };
        let nap = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(Duration::from_millis(ms)));
        nap.await.or_log("wait to ask again");
        !stopped(self.id)
    }
}

/// A turn as far as it got: what goes to the model next, and what it used of its limits. Kept
/// when the turn goes wrong (`HALF`), for going on from there once the user says so.
#[derive(Default)]
struct Going {
    msgs: Vec<Value>,
    /// How many of them are the chat's; the rest are this turn's tool calls and results.
    chat_len: usize,
    /// The user's own messages have pictures in them.
    pictured: bool,
    /// Where screenshots are.
    slots: Vec<Slot>,
    shots: usize,
    /// The web tools: searches and pages read together, deep searches, pages, and the
    /// characters they gave the model.
    calls: u32,
    deeps: u32,
    pages: u32,
    used: usize,
    settings: usize,
    /// Characters of files read, and whether work went to Claude, or would have.
    read: usize,
    handed: bool,
    /// A request with a screenshot in it went through: the model does take images.
    seen: bool,
    /// Our own tools have run. Not the same as a round after the first: a provider search
    /// that ran out of steps (`paused`) starts another round with nothing of ours run, and a
    /// turn like that can still be started over put shorter.
    ran: bool,
    /// The round it is at.
    round: usize,
    /// What this round said before it broke off: it stays on the screen, and the model goes on
    /// from there (`go_on`).
    half: String,
    /// What it said may come from outside, where nothing else here would tell: the provider
    /// searched before it broke off, or (gone on from what it said alone) how it got there
    /// isn't known.
    outside: bool,
    /// All the turn said, as the front end has it.
    said: String,
}

impl Going {
    /// A turn about to start with the chat as `msgs`; or, with `half`, one to go on from what
    /// it had said, with nothing else left of how it got there.
    fn new(msgs: Vec<Value>, half: &str) -> Self {
        let pictured = msgs.iter().any(|m| m["content"].is_array());
        let outside = !half.trim().is_empty();
        Self { chat_len: msgs.len(), pictured, msgs, half: half.to_owned(), said: half.to_owned(), outside, ..Self::default() }
    }

    /// Whether there is anything to go on from.
    fn started(&self) -> bool {
        self.ran || !self.half.trim().is_empty()
    }
}

/// The latest turn that went wrong after it had started: the chat it was in, the model it went
/// to (`Target::key`; another may not take its messages), and how far it got.
static HALF: Mutex<Option<(u64, String, Going)>> = Mutex::new(None);

/// What a reply said before it broke off, as the chat's next two messages: its own, and the
/// word to go on from there. Not the reply alone for the model to add to: many turn down a
/// request that ends with their own message.
fn go_on(half: &str) -> Vec<Value> {
    // Broken off between paragraphs, it goes on with a new one.
    let half = half.trim_start();
    if half.trim_end().is_empty() {
        return Vec::new();
    }
    vec![json!({ "role": "assistant", "content": half }), json!({ "role": "user", "content": inner("carryOn") })]
}

/// `send` for a round of the chat's turn, again by itself while what goes wrong may pass. A
/// round that said nothing at all and called no tool counts as gone wrong. Only the round goes
/// out again: what tools ran before it stays done, and what it had said goes into `half`, for
/// the model to go on from.
#[allow(clippy::too_many_arguments)]
async fn send_again(
    app: &AppHandle,
    retries: u32,
    t: &Target,
    system: &System,
    msgs: &[Value],
    kit: Kit,
    last: bool,
    out: &mut Speaker<'_>,
    half: &mut String,
) -> Result<Round, Fail> {
    let mut again = Again::new(app, out.id, retries);
    loop {
        let started = Instant::now();
        let more = go_on(half);
        let sent = if more.is_empty() {
            send(t, system, msgs, kit, last, out).await
        } else {
            send(t, system, &[msgs, &more].concat(), kit, last, out).await
        };
        if out.thinks_aloud {
            remember(&THINKS_ALOUD, t.key());
        }
        // What was kept of it went back with the thinking found in it (`Speaker::say`).
        if std::mem::take(&mut out.dropped) {
            half.clear();
        }
        // What this round said, not the turn: "let me look" before a tool, then nothing. Asked
        // to go on from where it broke off, a model with no more to say was done.
        let said = out.said.len() > out.mark.0 || !more.is_empty();
        let why = match &sent {
            Err(f) if passing(f) => Some(describe(f.clone())),
            Ok(r) if r.calls.is_empty() && !said && !r.refused && !r.paused => Some("模型什么都没回".into()),
            Ok(_) => return sent,
            Err(_) => None,
        };
        let aloud = knows(&THINKS_ALOUD, &t.key());
        if !aloud && sent.as_ref().is_err_and(|f| !too_long(f)) {
            half.push_str(out.keep());
        }
        let Some(why) = why.filter(|_| again.left()) else {
            // What may be thinking doesn't stay as what it said.
            if aloud {
                out.unsay();
            }
            return sent;
        };
        out.over();
        if !again.wait(&why, started.elapsed()).await {
            return Err(Fail::Stopped);
        }
    }
}

/// How a turn ended.
struct Ended {
    /// The model declined, and what it said shouldn't go back as context.
    refused: bool,
    /// It looked at the screen, went online or was given files for the answer.
    outside: bool,
}

/// Answers one turn.
/// `exa` is the Exa key when the pet's own search is on (empty: the free way); `chat`,
/// the number of the chat, whose pages it may open (`SEEN`); `looked`, that the chat
/// looked at the screen in an earlier turn, or has files in it.
/// `links`: the provider may open links this turn (see `Kit::links`).
/// `memory`: it gets the tool for reading what it remembers. `basic`: see `Kit::basic`.
/// `retries`: how many times in a row a request is sent again (`send_again`).
/// `going`: how far it got before it went wrong, and from then on how far it gets; from the
/// start with none, after what it said already (`carry`), if anything. `out` has said that.
#[allow(clippy::too_many_arguments)]
async fn converse(
    app: &AppHandle,
    id: u64,
    chat: u64,
    t: &Target,
    system: &System,
    history: &[Turn],
    eye: Option<&Eye>,
    looked: bool,
    exa: Option<&str>,
    search: bool,
    links: bool,
    memory: bool,
    basic: bool,
    retries: u32,
    going: &mut Option<Going>,
    carry: &str,
    out: &mut Speaker<'_>,
) -> Result<Ended, Fail> {
    let mut sees = !knows(&NO_IMAGES, &t.key());
    if !sees {
        recognise(history).await;
    }
    let Going {
        msgs,
        chat_len,
        pictured,
        slots,
        shots,
        calls,
        deeps,
        pages,
        used,
        settings,
        read,
        handed,
        seen,
        ran,
        round: at,
        half,
        outside: earlier,
        ..
    } = going.get_or_insert_with(|| Going::new(chat_messages(t.wire, history, sees), carry));
    let chat_len = *chat_len;
    let max_calls = if exa.is_some_and(str::is_empty) { EXA_CALLS_FREE } else { EXA_CALLS_KEY };
    // The chat's first request, as its usage is counted: nothing of this chat is cached yet.
    let first = !history.iter().any(|h| h.role == "assistant");
    out.kind = if first && *at == 0 { usage::Kind::First } else { usage::Kind::Chat };
    let deep = exa.is_some_and(|k| !k.is_empty());
    let mut kit = Kit { shot: eye.is_some(), exa: exa.is_some(), deep, search, links: search && links, basic, memory };
    // A model that turns tools down turns the provider's search down too where that is
    // a tool, often without naming the search (OpenRouter, Zhipu): with no tool of ours
    // to blame, the search goes.
    let search_is_tool = !matches!(t.search, Search::Body(_));
    // A provider search that opens pages by itself (DeepSeek's, with thinking on) could
    // open one carrying what a screenshot showed, so it goes for the rest of the turn
    // once the model has looked.
    let search_opens_pages = opens_pages(t.search);
    if *shots > 0 {
        kit.links = false;
        kit.search &= !search_opens_pages;
    }
    for n in *at..MAX_ROUNDS {
        *at = n;
        // Closed while a tool ran: nothing more goes out, a screenshot least of all.
        if stopped(id) {
            return Err(Fail::Stopped);
        }
        let last = n + 1 == MAX_ROUNDS;
        let mut sent = send_again(app, retries, t, system, msgs, kit, last, out, half).await;
        // Too much for the model with what its tools gave it: less of that. The chat itself
        // being too long is up to `start`.
        while sent.as_ref().is_err_and(too_long) && halve_results(&mut msgs[chat_len..]) {
            out.unsay();
            sent = send_again(app, retries, t, system, msgs, kit, last, out, half).await;
        }
        // Still too long after tools ran: starting the turn over with the chat put shorter
        // (`start`) would run them again (another screenshot, the same settings again, the
        // searches counted afresh), and wouldn't help a gateway that turns the request down
        // for its size. So it ends here: without the screenshots, and no more tools.
        if *ran && sent.as_ref().is_err_and(too_long) {
            out.unsay();
            if !slots.is_empty() {
                drop_shots(slots, msgs, TOO_BIG);
                // No more of them this turn.
                *shots = MAX_SHOTS;
            }
            sent = send_again(app, retries, t, system, msgs, kit, true, out, half).await.map_err(no_restart);
        }
        let round = match sent {
            // Turned down with the search on: that goes first, the screenshot tool after.
            Err(f)
                if search
                    && n == 0
                    && !knows(&SEARCHED, &t.key())
                    && (rejects_search(&f, &t.model) || (!kit.own() && search_is_tool && refuses_tools(&f, &t.model))) =>
            {
                return Err(Fail::NoSearch)
            }
            // Tools turned down, with both ours and the provider's search (a tool) in the
            // request: the search may be what it can't take, so once more without it
            // before blaming ours. Through, it was the search; turned down again, ours.
            Err(f)
                if search
                    && kit.search
                    && n == 0
                    && kit.own()
                    && search_is_tool
                    && !knows(&SEARCHED, &t.key())
                    && refuses_tools(&f, &t.model) =>
            {
                let without = Kit { search: false, links: false, ..kit };
                match send_again(app, retries, t, system, msgs, without, last, out, half).await {
                    Ok(round) => {
                        remember(&NO_SEARCH, t.key());
                        kit = without;
                        round
                    }
                    Err(f) if refuses_tools(&f, &t.model) => return Err(Fail::NoTools),
                    Err(f) => return Err(f),
                }
            }
            Err(f) if kit.own() && n == 0 && refuses_tools(&f, &t.model) => return Err(Fail::NoTools),
            // A model that doesn't take images, by what it says: tell it so and try again.
            Err(f) if (*pictured || !slots.is_empty()) && !*seen && rejects_images(&f) => {
                if std::mem::take(pictured) {
                    recognise(history).await;
                    msgs.splice(..chat_len, chat_messages(t.wire, history, false));
                }
                if !slots.is_empty() {
                    drop_shots(slots, msgs, BLIND);
                    emit(app, id, "blind", "");
                }
                // Once tools have run, not to be started over.
                let round =
                    send_again(app, retries, t, system, msgs, kit, last, out, half)
                        .await
                        .map_err(|f| if *ran { no_restart(f) } else { f })?;
                // That was it: no more pictures for this model.
                remember(&NO_IMAGES, t.key());
                sees = false;
                round
            }
            r => r?,
        };
        // Gone on from where it broke off, that is part of the turn now.
        msgs.extend(go_on(&std::mem::take(half)));
        out.kept = None;
        // Any round after this one has this one's request to go by.
        out.kind = usage::Kind::Chat;
        *seen |= *pictured || !slots.is_empty();
        // The provider's search, that is: Exa's searches are the pet's own, and say
        // nothing about what the model's provider takes.
        if search && out.online {
            remember(&SEARCHED, t.key());
        }
        // Searching ran out of steps on the provider's side: the reply so far goes back
        // as it is, and the provider carries on from there.
        if round.paused && round.calls.is_empty() && !last {
            msgs.push(round.assistant);
            continue;
        }
        if round.calls.is_empty() {
            if round.refused && !round.wrote {
                out.say("这个我不太方便聊～");
            }
            let outside = out.online || *earlier || *shots > 0 || *calls > 0 || *read > 0 || gave_files(history);
            return Ok(Ended { refused: round.refused, outside });
        }
        msgs.push(round.assistant);
        let mut results = Vec::new();
        for call in round.calls {
            if stopped(id) {
                return Err(Fail::Stopped);
            }
            let r = match (call.name.as_str(), eye, exa) {
                (TOOL, Some(_), _) if !sees => Err(BLIND.into()),
                (TOOL, _, _) if *shots >= MAX_SHOTS => Err("这一轮已经看过屏幕了，直接回答吧".into()),
                (TOOL, Some(eye), _) => {
                    *shots += 1;
                    // Nothing opens a link after this in the turn.
                    kit.links = false;
                    if search_opens_pages && kit.search {
                        kit.search = false;
                        // Without the search, its earlier steps in this turn go too: they
                        // name tools the request no longer has.
                        for m in msgs.iter_mut() {
                            if let Some(o) = m.as_object_mut() {
                                o.remove("server_tool_calls");
                            }
                        }
                    }
                    emit(app, id, "look", "");
                    let shot = look(eye).await;
                    match &shot {
                        Ok(jpeg) => emit(app, id, "look-shot", files::keep_shot(chat, jpeg)),
                        Err(_) => emit(app, id, "look-fail", ""),
                    }
                    shot.map(Output::Shot)
                }
                (TOOL, None, _) => Err("用户没让你看屏幕".into()),
                (SEARCH_TOOL, _, Some(key)) => {
                    let ask = Ask::from(&call.input, kit.deep);
                    if ask.query.is_empty() {
                        Err("搜索词是空的，写上要搜什么再搜".into())
                    } else if *calls >= max_calls {
                        Err("这一轮已经查了好几次了，用查到的回答吧".into())
                    } else if ask.deep() && *deeps >= MAX_DEEP {
                        Err(format!("这一轮已经用了 {MAX_DEEP} 次 deep 了，换 auto 搜，或者用查到的回答吧"))
                    } else if TURN_CHARS.saturating_sub(*used) < TURN_FLOOR {
                        Err(ENOUGH.into())
                    } else {
                        out.going_online("search", &[&ask.query]);
                        let started = Instant::now();
                        let r = exa_search(key, chat, &ask, SEARCH_CHARS.min(TURN_CHARS.saturating_sub(*used))).await;
                        // What it found first, for the search to show as done with it.
                        if let Ok(found) = &r {
                            out.web("sources", &found.sources);
                        }
                        web_over(out, "search", started, r.as_ref().err());
                        // Only a search that came back counts toward the limits.
                        r.map_err(|f| f.said).map(|found| {
                            *calls += 1;
                            *deeps += u32::from(ask.deep());
                            *used += found.text.chars().count();
                            seen_add(chat, found.urls, found.sure);
                            Output::Text(found.text)
                        })
                    }
                }
                (FETCH_TOOL, _, Some(key)) => {
                    let asked: Vec<&str> = match &call.input["urls"] {
                        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
                        Value::String(s) => vec![s.as_str()],
                        _ => Vec::new(),
                    };
                    // Earlier in the chat, or in this turn.
                    let looked = looked || *shots > 0;
                    let mut open: Vec<String> = Vec::new();
                    let mut shut: Vec<&str> = Vec::new();
                    for u in asked {
                        match norm(u).filter(|n| seen_has(chat, n, looked)) {
                            Some(n) if !open.contains(&n) => open.push(n),
                            Some(_) => {}
                            None => shut.push(u),
                        }
                    }
                    let pages_left = MAX_PAGES.saturating_sub(*pages);
                    let room = pages_left.min(max_calls.saturating_sub(*calls)) as usize;
                    // Which limit it is, for saying so.
                    let full = if pages_left as usize == room { "能读的页数" } else { "能查的次数" };
                    let refused = match shut.is_empty() {
                        true => String::new(),
                        false if looked => format!("这些网址打不开：{}。只能读搜索结果和用户消息里原样出现过的网址；看过屏幕或读过文件以后，读过的网页里提到的网址也不能读。想看就先搜。", shut.join("、")),
                        false => format!("这些网址没在搜索结果、用户消息或读过的网页里原样出现过，不能打开：{}。想看就先搜。", shut.join("、")),
                    };
                    if open.is_empty() {
                        Err(if refused.is_empty() { "没给要读的网址".into() } else { refused })
                    } else if room == 0 {
                        Err(format!("{refused}这一轮{full}用完了，用查到的回答吧"))
                    } else if TURN_CHARS.saturating_sub(*used) < TURN_FLOOR {
                        Err(format!("{refused}{ENOUGH}"))
                    } else {
                        let (take, left) = open.split_at(open.len().min(room));
                        out.going_online("read", take);
                        let each = PAGE_CHARS.min((TURN_CHARS.saturating_sub(*used)) / take.len());
                        let started = Instant::now();
                        let r = exa_fetch(key, chat, take, each).await;
                        if let Ok((_, _, read)) = &r {
                            out.web("sources", read);
                        }
                        web_over(out, "read", started, r.as_ref().err());
                        match r {
                            // Only the pages that came through count.
                            Ok((text, urls, read)) => {
                                let n = read.len() as u32;
                                *pages += n;
                                *calls += n;
                                *used += text.chars().count();
                                seen_add(chat, urls, false);
                                let mut note = refused;
                                if !left.is_empty() {
                                    note += &format!("这一轮{full}到上限了，没读：{}。", left.join("、"));
                                }
                                Ok(Output::Text(if note.is_empty() { text } else { format!("（{note}）\n{text}") }))
                            }
                            Err(f) => Err(format!("{refused}{}", f.said)),
                        }
                    }
                }
                (SEARCH_TOOL | FETCH_TOOL, _, None) => Err("现在上不了网".into()),
                (SETTING_TOOL | FILE_TOOL | CLAUDE_TOOL, _, _) if !basic => Err("现在用不了这个工具".into()),
                (FILE_TOOL, _, _) if *read + files::PICTURE_CHARS > files::TURN_CHARS => Err("这一轮读得够多了，用读到的回答吧".into()),
                (FILE_TOOL, _, _) => {
                    let r = read_file(app, id, chat, history, &call.input, sees).await;
                    *read += match &r {
                        Ok(Output::Text(s)) => s.chars().count(),
                        Ok(Output::Pictures(_, jpegs)) => jpegs.len() * files::PICTURE_CHARS,
                        _ => 0,
                    };
                    r
                }
                (CLAUDE_TOOL, _, _) if *handed => Err("这一轮已经交给过 Claude 一次了".into()),
                (CLAUDE_TOOL, _, _) => {
                    // What it read may have put the task in its mouth: the user looks first.
                    let wary = looked || *shots > 0 || *calls > 0 || *read > 0 || out.online || *earlier;
                    let r = hand_over(app, id, &call.input, wary).await;
                    *handed = r.is_ok();
                    r.map(Output::Text)
                }
                (SETTING_TOOL, _, _) if *settings >= MAX_SETTINGS => Err("这一轮已经改了好几项了，接着回复吧".into()),
                (SETTING_TOOL, _, _) => match crate::change_setting(app, call.input["key"].as_str().unwrap_or(""), &call.input["value"]) {
                    Ok(Some(said)) => {
                        *settings += 1;
                        emit(app, id, "setting", &said);
                        Ok(Output::Text(format!("改好了：{said}。之后按新的设置来。")))
                    }
                    Ok(None) => Ok(Output::Text("本来就是这样，没有变。".into())),
                    Err(e) => Err(e),
                },
                (MEMORY_TOOL, _, _) if !memory => Err("现在读不了记忆".into()),
                (MEMORY_TOOL, _, _) => {
                    let names: Vec<&str> = match &call.input["names"] {
                        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
                        Value::String(s) => vec![s.as_str()],
                        _ => Vec::new(),
                    };
                    match names.len() {
                        0 => Err("没给要读的笔记名字，照目录里写的给".into()),
                        n if n > MAX_NOTES => Err(format!("一次最多读 {MAX_NOTES} 条笔记")),
                        _ => {
                            emit(app, id, "recall", &names);
                            Ok(Output::Text(crate::memory::read(&names)))
                        }
                    }
                }
                (name, _, _) => Err(format!("没有 {name} 这个工具")),
            };
            results.push((call.id, r));
        }
        slots.extend(push_results(t.wire, msgs, results));
        *ran = true;
        *at = n + 1;
        out.newline = out.wrote;
        emit(app, id, "round", "");
    }
    Ok(Ended { refused: false, outside: true })
}

/// One of Exa's tools came back, or (`failed`) didn't: how long it took goes into the log with
/// what kind of thing went wrong, to tell a slow search from a slow model. Only the kind: what
/// Exa said may carry the address or the search words.
fn web_over(out: &Speaker<'_>, how: &str, started: Instant, failed: Option<&WebFail>) {
    if let Some(f) = failed {
        crate::log::error(format_args!("exa {how} after {} s: {}", started.elapsed().as_secs(), f.kind));
    }
    out.web(if failed.is_none() { "web-done" } else { "web-fail" }, how);
}

/// What `FILE_TOOL` gives back, of the files that went with the messages in `history`. `sees`:
/// the model takes pictures.
async fn read_file(app: &AppHandle, id: u64, chat: u64, history: &[Turn], input: &Value, sees: bool) -> Result<Output, String> {
    let path = input["path"].as_str().unwrap_or("").trim().to_owned();
    if path.is_empty() {
        return Err("没写要读哪个文件，path 写完整路径".into());
    }
    let from = match &input["offset"] {
        Value::String(s) => s.trim().parse().unwrap_or(0),
        n => n.as_u64().unwrap_or(0) as usize,
    };
    emit(app, id, "file", path.rsplit(['\\', '/']).next().unwrap_or(&path));
    let asked = path.clone();
    let given: Vec<u64> = history.iter().flat_map(|h| h.files.iter().copied()).collect();
    let content = match tauri::async_runtime::spawn_blocking(move || files::read(chat, &given, &asked, from, sees)).await {
        Ok(content) => content,
        Err(e) => Err(e.to_string()),
    };
    if content.is_err() {
        emit(app, id, "file-fail", "");
    }
    let content = content?;
    let said = files::tell(&path, &content, files::READ_CHARS);
    Ok(match content {
        files::Content::Pictures { jpegs, .. } => Output::Pictures(said, jpegs),
        _ => Output::Text(said),
    })
}

/// The answer whose turn waits for the user to say where to open Claude, and where to tell it:
/// None for nowhere.
type Asked = (u64, tauri::async_runtime::Sender<Option<End>>);
static ASKED: Mutex<Option<Asked>> = Mutex::new(None);

/// What the user said of opening Claude for answer `id` ("claude-ask"): where, or not at all.
pub fn answer_claude(id: u64, end: Option<End>) {
    if let Some((_, tell)) = ASKED.locked().take_if(|(asked, _)| *asked == id) {
        // Fails only once the chat is closed, and then nobody waits for it any more.
        tell.try_send(end).ok();
    }
}

/// Hands the work in `input` over to Claude Code (`CLAUDE_TOOL`), or with none only opens it,
/// once the user has said whether and where if that isn't clear. `wary`: the chat read something
/// someone else wrote (a page, a file, the screen), so the user sees the task first wherever it
/// goes. Gives back what became of it.
async fn hand_over(app: &AppHandle, id: u64, input: &Value, wary: bool) -> Result<String, String> {
    let task = input["task"].as_str().unwrap_or("").trim();
    let bare = task.is_empty();
    // Before the user is asked anything: the model can still put it right.
    let work = if bare { None } else { Some(handoff::Work::new(task, input["folder"].as_str())?) };
    let chosen = End::parse(&app.state::<crate::AppState>().config.locked().claude_end);
    let way = tauri::async_runtime::spawn_blocking(move || handoff::way(chosen)).await.map_err(|e| e.to_string())?;
    // Where it may go, and whether the user is asked: as the way to it says, or, settled as
    // it is, only to look the task over (`check`).
    let (ends, check) = match way {
        Way::Nowhere => {
            emit(app, id, "claude-fail", json!({ "why": "没找到 Claude", "bare": bare }));
            return Err("这台电脑上没装 Claude 桌面版，也没装命令行版".into());
        }
        Way::To(end) if bare || !wary => (vec![end], None),
        Way::To(end) => (vec![end], Some(true)),
        Way::Ask(ends) => (ends, Some(false)),
    };
    let end = match check {
        None => ends[0],
        Some(check) => {
            let (tell, mut told) = tauri::async_runtime::channel(1);
            *ASKED.locked() = Some((id, tell));
            emit(app, id, "claude-ask", json!({ "ends": ends, "task": task, "check": check }));
            match told.recv().await.flatten() {
                Some(end) => end,
                None => {
                    emit(app, id, "claude-no", json!({ "bare": bare }));
                    return Ok(if bare {
                        "用户选了不打开 Claude。"
                    } else {
                        "用户选了不打开 Claude，这件事没有交过去。"
                    }
                    .into());
                }
            }
        }
    };
    let Some(work) = work else {
        tauri::async_runtime::spawn_blocking(move || handoff::open(end)).await.or_log("open Claude");
        emit(app, id, "claude", json!({ "end": end, "bare": true }));
        return Ok(match end {
            End::Desktop => "Claude 桌面版打开了，没有填任务。",
            End::Cli => "打开了一个终端窗口，里面是 Claude Code，没有填任务。",
        }
        .into());
    };
    let in_folder = work.give(end);
    emit(app, id, "claude", json!({ "end": end, "bare": false }));
    let done = match end {
        End::Desktop => "任务填进 Claude 桌面版的新会话了，用户在那边按发送才会开始。",
        End::Cli => "打开了一个终端窗口，任务填进 Claude Code 了，用户在那边按回车才会开始。",
    };
    Ok(if in_folder { done.into() } else { format!("{done}给的文件夹不在，是在 Claude 默认的地方开的。") })
}

/// What a chat is answered with, the same for all of it.
pub struct Talk {
    /// Its number, for the pages it may open (`SEEN`) and for going over it once it closes.
    pub chat: u64,
    pub nickname: String,
    /// "MM-DD", or empty.
    pub birthday: String,
    /// The day it started, in words.
    pub now: String,
    /// What the pet said to start it, if it did.
    pub opener: String,
    /// What memory.rs gives it to remember, empty with memory off: the notes listed by what
    /// they are about, to read with `MEMORY_TOOL`, and all of them written out, for a model
    /// without tools. How long they have known each other (which day of it, and chats so
    /// far), and the day so far in words. All as they were when the chat started.
    pub memory: String,
    pub memory_whole: String,
    pub known: Option<(i64, u32)>,
    pub today: String,
}

/// What goes after the last message of `history` (brief.rs): for `start`, and for the front
/// end to keep with the message. `clock`: the time, when it is worth saying again.
/// `looked`: as for `start`.
pub fn reminder(ai: &AiConfig, history: &[Turn], clock: &str, looked: bool) -> String {
    let looked = looked || gave_files(history);
    // Told only with the provider's search on (`Web::On` in `start`).
    let links = ai.search
        && !ai.exa
        && target(ai, &ai.provider, true).is_ok_and(|t| !knows(&NO_SEARCH, &t.key()) && opens_links(&t, history, looked));
    brief::reminder(ai, clock, links)
}

/// How a chat's latest answered turn went out, for going over the chat once it closes with
/// the same start (memory.rs), which the provider has cached by then.
#[derive(Clone)]
pub struct Last {
    system: System,
    /// The pet's own tools; the provider's search isn't among them, as going over a chat
    /// mustn't search.
    kit: Kit,
    /// The model it went to (`Target::key`).
    model: String,
    /// The chat looked at the screen, went online or was given files in some turn, by what the
    /// provider said as well (a search the front end never heard of).
    pub outside: bool,
}

/// `Last` by chat number: the latest few.
static LAST: Mutex<BTreeMap<u64, Last>> = Mutex::new(BTreeMap::new());

/// Chats a turn that broke off brought something from outside into, with no `Last` yet to say
/// so: the next one that has an answer goes by it too. The latest few.
static WENT_OUT: Mutex<BTreeSet<u64>> = Mutex::new(BTreeSet::new());

fn keep_last(chat: u64, last: Last) {
    let mut all = LAST.locked();
    let outside = all.get(&chat).is_some_and(|l| l.outside) || WENT_OUT.locked().remove(&chat);
    all.insert(chat, Last { outside: outside || last.outside, ..last });
    while all.len() > 4 {
        all.pop_first();
    }
}

/// A turn of chat `chat` that broke off had looked at the screen, gone online or read files: it
/// stays in the chat as far as it got, so going over the chat (memory.rs) knows of that.
fn went_out(chat: u64) {
    if let Some(last) = LAST.locked().get_mut(&chat) {
        last.outside = true;
        return;
    }
    let mut all = WENT_OUT.locked();
    all.insert(chat);
    while all.len() > 4 {
        all.pop_first();
    }
}

/// How chat number `chat`'s latest answered turn went out, if one was.
pub fn last_of(chat: u64) -> Option<Last> {
    LAST.locked().get(&chat).cloned()
}

/// Asks the model once more where chat `history` (ending with its reply) left off, with
/// `ask` as the user's next message, going out as `last` did: so that all but the reply and
/// `ask` is cached (memory.rs going over a chat). Tool calls aren't run: one that only calls
/// tools is asked again without them. Another model since has nothing of it cached, and may
/// not take the tools: it gets none. Gives back what it said.
pub async fn ask_after(ai: &AiConfig, last: &Last, history: &[Turn], ask: &str) -> Result<String, String> {
    let t = target(ai, &ai.provider, true)?;
    let mut msgs = chat_messages(t.wire, history, !knows(&NO_IMAGES, &t.key()));
    msgs.push(json!({ "role": "user", "content": ask }));
    let kit = if t.key() == last.model { last.kit } else { Kit::default() };
    let mut out = Speaker { kind: usage::Kind::Memory, ..Default::default() };
    let mut round = send(&t, &last.system, &msgs, kit, false, &mut out).await.map_err(|f| explain(f, &t))?;
    if !round.calls.is_empty() && out.said.trim().is_empty() {
        out = Speaker { kind: usage::Kind::Memory, ..Default::default() };
        round = send(&t, &last.system, &msgs, kit, true, &mut out).await.map_err(|f| explain(f, &t))?;
    }
    if round.refused {
        return Err("模型不肯回顾这次聊天".into());
    }
    Ok(out.said)
}

/// The chat as the model gets it: each message with the files it came with and what goes after
/// it. `sees`: the model takes pictures, no more of them than `files::MAX_PICTURES`, the latest
/// first.
fn chat_messages(wire: Wire, history: &[Turn], sees: bool) -> Vec<Value> {
    let mut room = files::MAX_PICTURES;
    let mut message = |h: &Turn| {
        let role = if h.role == "user" { "user" } else { "assistant" };
        let (files, jpegs) = files::beside(&h.files, sees, &mut room);
        if h.text.trim().is_empty() && files.is_empty() {
            return None;
        }
        let parts: Vec<&str> = [h.text.as_str(), &files, &h.tail].into_iter().filter(|s| !s.is_empty()).collect();
        let text = h.quoted() + &parts.join("\n");
        if jpegs.is_empty() {
            return Some(json!({ "role": role, "content": text }));
        }
        let mut blocks: Vec<Value> = jpegs.iter().map(|jpeg| picture(wire, jpeg)).collect();
        // Last, for the mark of where the cache ends (`mark_last_user`).
        blocks.push(json!({ "type": "text", "text": text }));
        Some(json!({ "role": role, "content": blocks }))
    };
    let mut msgs: Vec<Value> = history.iter().rev().filter_map(&mut message).collect();
    msgs.reverse();
    msgs
}

/// Whether the provider's search may open links this turn: only one the user just sent, in a
/// chat that hasn't looked at the screen (see `Kit::links`).
fn opens_links(t: &Target, history: &[Turn], looked: bool) -> bool {
    let asked = history.iter().rev().find(|h| h.role == "user").is_some_and(|h| has_link(&h.text));
    let reads_urls = matches!(t.search, Search::Tools(s) if s.contains("read_url"));
    asked && !looked && reads_urls
}

/// Starts answering the conversation `history` (ending with the user's message) as
/// answer `id`. Any chat still answering is dropped. `looked`: the chat has looked at the
/// screen in an earlier turn. `carry`: the answer went wrong halfway, with this said of it so
/// far, and goes on from there.
#[allow(clippy::too_many_arguments)]
pub fn start(app: AppHandle, ai: AiConfig, id: u64, talk: Talk, history: Vec<Turn>, eye: Option<Eye>, looked: bool, carry: Option<String>) {
    let chat = talk.chat;
    let looked = looked || gave_files(&history);
    // First: a turn still going that breaks off after this is stopped, and leaves no `HALF`.
    CURRENT.store(id, Ordering::SeqCst);
    let half = HALF.locked().take();
    seen_open(chat);
    files::open(chat);
    // The links of one put shorter were taken when it was sent; the model may have added some.
    seen_add(chat, history.iter().filter(|h| h.role == "user" && !h.short).flat_map(|h| links_in(&h.text)).collect(), true);
    let task = tauri::async_runtime::spawn(async move {
        let result = match target(&ai, &ai.provider, true) {
            Ok(t) => {
                let model = t.key();
                let mut sight = match &eye {
                    None => Sight::Off,
                    Some(_) if knows(&NO_TOOLS, &model) => Sight::NoTools,
                    Some(_) if knows(&NO_IMAGES, &model) => Sight::NoImages,
                    Some(_) => Sight::Tool,
                };
                let mut links = opens_links(&t, &history, looked);
                // Exa and the provider's own search don't go together; the settings page
                // turns one off as the other goes on.
                let exa_key = if ai.exa { crate::secrets::key(crate::secrets::EXA) } else { String::new() };
                let mut web = match t.search {
                    _ if ai.exa && knows(&NO_TOOLS, &model) => Web::NoTools,
                    _ if ai.exa => Web::Exa { key: !exa_key.is_empty() },
                    _ if !ai.search => Web::Off,
                    Search::None => Web::None,
                    _ if knows(&NO_SEARCH, &model) => Web::None,
                    _ if looked && opens_pages(t.search) => Web::Locked,
                    _ => Web::On,
                };
                let persona = persona_prompt(&ai);
                // The tools that are always there, and the one for reading what it remembers,
                // with a model that does tools.
                let mut basic = !knows(&NO_TOOLS, &model);
                let mut history = history;
                let mut shortened = 0;
                // From where it got to, if that is this answer and the model is still the one it
                // was; otherwise from what it said, and nothing else.
                let mut going =
                    half.filter(|(of, to, g)| *of == chat && *to == model && carry.as_ref() == Some(&g.said)).map(|(.., going)| going);
                let mut carry = carry.unwrap_or_default();
                loop {
                    let tool_eye = if let Sight::Tool = sight { eye.as_ref() } else { None };
                    let exa = matches!(web, Web::Exa { .. }).then_some(exa_key.as_str());
                    let search = matches!(web, Web::On);
                    let memory = basic && !talk.memory.trim().is_empty();
                    let facts = Facts {
                        nickname: &talk.nickname,
                        birthday: &talk.birthday,
                        now: &talk.now,
                        memory: if basic { &talk.memory } else { &talk.memory_whole },
                        known: talk.known,
                        today: &talk.today,
                        opener: &talk.opener,
                    };
                    let system = system_prompt(&ai, &persona, &facts, basic, sight, web);
                    let mut out = Speaker { app: Some(&app), id, said: carry.clone(), wrote: !carry.is_empty(), ..Default::default() };
                    // What it had said when it broke off, in case that turns out to be thinking.
                    out.kept = going
                        .as_ref()
                        .filter(|g| !g.half.is_empty() && carry.ends_with(&g.half))
                        .map(|g| (carry.len() - g.half.len(), false));
                    // Tools ran since it last said anything: what it says from here on is about those.
                    out.newline = out.wrote && going.as_ref().is_some_and(|g| g.half.trim().is_empty());
                    let turn = converse(
                        &app, id, chat, &t, &system, &history, tool_eye, looked, exa, search, links, memory, basic, ai.retries, &mut going,
                        &carry, &mut out,
                    );
                    match turn.await {
                        // Turned down for the search, or for offering the screenshot tool:
                        // once more without it. Each goes once, so this ends.
                        Err(Fail::NoSearch) => {
                            remember(&NO_SEARCH, model.clone());
                            web = Web::None;
                            // The reminder with the message said it could open the link.
                            if std::mem::take(&mut links) {
                                if let Some(last) = history.last_mut() {
                                    let tail = brief::without_links(&ai, &last.tail);
                                    if tail != last.tail {
                                        last.tail = tail;
                                        emit(&app, id, "asked-tail", &last.tail);
                                    }
                                }
                            }
                        }
                        Err(Fail::NoTools) => {
                            remember(&NO_TOOLS, model.clone());
                            basic = false;
                            if eye.is_some() {
                                sight = Sight::NoTools;
                            }
                            if let Web::Exa { .. } = web {
                                web = Web::NoTools;
                            }
                        }
                        // Too long for the model before any tool ran (`converse` ends a turn
                        // that is too long after): from the start of the turn with less of it,
                        // first of the files in it.
                        Err(f) if too_long(&f) && files::less(&history.iter().map(|h| h.files.as_slice()).collect::<Vec<_>>()) => {
                            carry.clear();
                            emit(&app, id, "unsay", "");
                        }
                        Err(f) if too_long(&f) && shortened < MAX_SHORTENED => {
                            shortened += 1;
                            carry.clear();
                            emit(&app, id, "unsay", "");
                            emit(&app, id, "shorten", "");
                            let mut again = Again::new(&app, id, ai.retries);
                            let short = loop {
                                let started = Instant::now();
                                match shorten(&t, &history).await {
                                    Err(f) if passing(&f) && again.left() => {
                                        if !again.wait(&describe(f), started.elapsed()).await {
                                            break Err(Fail::Stopped);
                                        }
                                    }
                                    short => break short,
                                }
                            };
                            match short {
                                Ok(Some(short)) => history = short,
                                Ok(None) => break Err(explain(f, &t)),
                                Err(f) => break Err(explain(f, &t)),
                            }
                        }
                        Ok(end) => {
                            // Only now does it take the place of what was said.
                            if shortened > 0 {
                                emit(&app, id, "short", &history);
                            }
                            // As the turn's first request went: the tools it began with (later
                            // rounds may have fewer), without the provider's search.
                            let deep = exa.is_some_and(|k| !k.is_empty());
                            let kit = Kit { shot: tool_eye.is_some(), exa: exa.is_some(), deep, basic, memory, ..Kit::default() };
                            keep_last(chat, Last { system, kit, model: model.clone(), outside: end.outside });
                            break Ok(end.refused);
                        }
                        Err(f) => {
                            // What it said so far stays in the chat: where that may have come from
                            // goes with it, and with it going on from there.
                            if let Some(g) = going.as_mut() {
                                g.outside |= out.online;
                            }
                            let far = going.as_ref().is_some_and(|g| g.outside || g.shots > 0 || g.calls > 0 || g.read > 0);
                            if far || out.online || search || gave_files(&history) {
                                went_out(chat);
                            }
                            if let Some(mut g) = going.take().filter(Going::started) {
                                g.said = std::mem::take(&mut out.said);
                                // Looked at with the lock held: `start` takes it after it moves on.
                                let mut half = HALF.locked();
                                if !stopped(id) {
                                    *half = Some((chat, model, g));
                                }
                            }
                            break Err(explain(f, &t));
                        }
                    }
                    // Started over, with what there is of the chat and the tools by now.
                    going = None;
                }
            }
            Err(e) => Err(e),
        };
        match result {
            Ok(refused) => emit(&app, id, "done", if refused { "refused" } else { "" }),
            Err(e) if !e.is_empty() => {
                crate::log::error(format_args!("chat: {}", crate::log::outside(&e)));
                emit(&app, id, "error", &e);
            }
            Err(_) => {}
        }
    });
    if let Some(old) = TASK.lock().ok().and_then(|mut t| t.replace(task)) {
        old.abort();
    }
}

/// Drops the chat that is answering, if any.
pub fn stop() {
    CURRENT.store(0, Ordering::SeqCst);
    HALF.locked().take();
    if let Some(old) = TASK.lock().ok().and_then(|mut t| t.take()) {
        old.abort();
    }
}

/// One request for the pet's own use (memory.rs): a single message, no tools or search,
/// with the reasoning level the chat uses: the user's, or none. Never one picked here:
/// which levels a model takes isn't known well enough (a gateway turned "none" down).
/// Streamed like the chat all the same: a model that thinks first can outlast the read
/// timeout, and DashScope only answers a request with thinking on as a stream. Chats
/// opening and closing meanwhile leave it alone. `refused`: what to say if the model turns
/// it down. Gives back the text of the reply.
pub async fn complete(ai: &AiConfig, system: &str, user: &str, refused: &str) -> Result<String, String> {
    let t = target(ai, &ai.provider, true)?;
    ask(&t, usage::Kind::Memory, system, user, refused).await.map_err(|f| explain(f, &t))
}

/// One message to `t` with no tools or search, a `kind` of request: what it said, with any
/// thinking written into the text left out, or what went wrong (`refused` when it declined).
async fn ask(t: &Target, kind: usage::Kind, system: &str, user: &str, refused: &str) -> Result<String, Fail> {
    let msgs = [json!({ "role": "user", "content": user })];
    let kit = Kit::default();
    let mut out = Speaker { kind, ..Default::default() };
    let round = send(t, &System::plain(system), &msgs, kit, false, &mut out).await?;
    if round.refused {
        return Err(Fail::Other(refused.into()));
    }
    Ok(out.said)
}

/// A hello to the saved provider and model, for the settings page to tell that they
/// work: what came back, or what went wrong in words. Sent with the reasoning level the
/// chat uses, so that a level the model doesn't take shows up here.
pub async fn test(ai: &AiConfig) -> Result<String, String> {
    let t = target(ai, &ai.provider, true)?;
    let (system, user) = ("这是一次连通测试。只回复两个字：在呢", "在吗？");
    ask(&t, usage::Kind::Other, system, user, "通了，但模型这次不肯回话，换个模型试试").await.map_err(|f| explain(f, &t))
}

/// The models the provider offers, with the address in `ai` (the settings being
/// edited, which may not be saved yet) and the provider's saved key.
pub async fn models(ai: AiConfig, provider: String) -> Result<Vec<String>, String> {
    let t = target(&ai, &provider, false)?;
    let url = match t.wire {
        Wire::OpenAi => t.url("models"),
        Wire::Anthropic => t.url("models?limit=1000"),
    };
    let resp = t.authed(client(&url).get(&url)).send().await.map_err(|e| describe(net(e)))?;
    if !resp.status().is_success() {
        return Err(describe(status(&url, resp).await));
    }
    let text = resp.text().await.map_err(|e| describe(net(e)))?;
    let v: Value = serde_json::from_str(&text).map_err(|_| "看不懂服务商返回的模型列表".to_string())?;
    let mut ids: Vec<String> = Vec::new();
    for m in v["data"].as_array().or(v["models"].as_array()).into_iter().flatten() {
        // Gemini names them "models/…".
        let id = m["id"].as_str().or(m["name"].as_str()).unwrap_or("").trim_start_matches("models/");
        if !id.is_empty() && !ids.iter().any(|x| x == id) {
            ids.push(id.to_owned());
        }
    }
    Ok(ids)
}

/// Opens the page where the provider (or "exa") hands out API keys.
pub fn open_key_page(provider: &str) {
    let url = match PROVIDERS.iter().find(|p| p.id == provider) {
        _ if provider == "exa" => EXA_KEY_URL,
        Some(p) if !p.key_url.is_empty() => p.key_url,
        _ => return,
    };
    #[cfg(not(windows))]
    let _ = url;
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (verb, url) = (wide("open"), wide(url));
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AiProfile;
    #[cfg(windows)]
    use std::sync::atomic::AtomicUsize;

    /// Answers requests on a port of its own with `reply`, given what was asked, and gives
    /// back the port and what each asked.
    fn answer(reply: impl Fn(&str) -> String + Send + 'static) -> (u16, std::sync::mpsc::Receiver<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for s in listener.incoming() {
                let mut s = s.unwrap();
                let (mut got, mut buf) = (Vec::new(), [0u8; 65536]);
                loop {
                    let n = s.read(&mut buf).unwrap();
                    got.extend_from_slice(&buf[..n]);
                    let Some(head) = got.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                    let text = String::from_utf8_lossy(&got[..head]).to_lowercase();
                    let len = text.split("content-length: ").nth(1).and_then(|l| l.lines().next()?.trim().parse().ok()).unwrap_or(0);
                    if n == 0 || got.len() >= head + 4 + len {
                        break;
                    }
                }
                let got = String::from_utf8_lossy(&got).into_owned();
                s.write_all(reply(&got).as_bytes()).unwrap();
                // The test may be done with it.
                let _ = tx.send(got);
            }
        });
        (port, rx)
    }

    fn http(status: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    /// A reply streamed the OpenAI way.
    fn says(text: &str) -> String {
        let delta = json!({ "choices": [{ "delta": { "content": text } }] });
        http("200 OK", &format!("data: {delta}\n\ndata: [DONE]\n\n"))
    }

    /// Settings with the provider of the user's own at `port`.
    fn at(port: u16, reasoning: &str) -> AiConfig {
        let id = "test-local";
        let custom = crate::config::CustomProvider { id: id.into(), name: "t".into(), kind: "custom".into() };
        let mut ai = AiConfig { provider: id.into(), custom_providers: vec![custom], ..Default::default() };
        let base_url = format!("http://127.0.0.1:{port}");
        ai.profiles.insert(id.into(), AiProfile { base_url, model: "m".into(), reasoning: reasoning.into(), ..Default::default() });
        ai
    }

    #[test]
    fn tidying_memory_thinks_as_the_user_set_it() {
        let asked = |reasoning: &str| {
            let (port, rx) = answer(|_| says("ok"));
            assert_eq!(tauri::async_runtime::block_on(complete(&at(port, reasoning), "s", "u", "")).unwrap(), "ok");
            rx.recv().unwrap()
        };
        // Left to the model: nothing about it goes out (a gateway turned "none" down).
        assert!(!asked("").contains("reasoning_effort"));
        assert!(asked("high").contains(r#""reasoning_effort":"high""#));
    }

    #[test]
    fn a_search_told_of_in_the_usage_counts() {
        // Whether it went online, by the last piece of the reply.
        let online = |usage: &str| {
            let end = format!(
                "data: {{\"choices\":[]{usage}}}

data: [DONE]

"
            );
            let (port, _rx) = answer(move |_| http("200 OK", &end));
            let mut t = target(&at(port, ""), "test-local", true).unwrap();
            t.search = Search::Body("{}");
            let mut out = Speaker::default();
            let kit = Kit { search: true, ..Kit::default() };
            assert!(tauri::async_runtime::block_on(send(&t, &System::plain("s"), &[], kit, false, &mut out)).is_ok());
            out.online
        };
        assert!(online(r#","usage":{"prompt_tokens":9,"x_tools":{"search":{"count":1}}}"#));
        assert!(!online(r#","usage":{"prompt_tokens":9}"#));
        // Nothing to tell by.
        assert!(online(""));
    }

    #[test]
    fn a_key_does_not_follow_a_redirect() {
        let moved = "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let (port, _rx) = answer(|_| moved.into());
        let url = format!("http://127.0.0.1:{port}/v1/messages");
        let resp =
            tauri::async_runtime::block_on(async { client(&url).post(&url).header("x-api-key", "k").body("{}").send().await }).unwrap();
        assert_eq!(resp.status().as_u16(), 307);
        // The settings page says where it points.
        let err = tauri::async_runtime::block_on(models(at(port, ""), "test-local".into())).unwrap_err();
        assert!(err.contains("跳转到 http://127.0.0.1:1/"), "{err}");
    }

    /// A model that takes `room` bytes, and puts whatever it is given shorter as "要点".
    fn small_model(room: usize, refusal: fn() -> String) -> AiConfig {
        let (port, _) = answer(move |got| match got {
            _ if got.len() > room => refusal(),
            _ if got.contains("压缩成简短的版本") => says("要点"),
            _ => says("好的"),
        });
        at(port, "")
    }

    fn too_much() -> String {
        http(
            "400 Bad Request",
            r#"{"error":{"message":"This model's maximum context length is 9 tokens (8 in the messages, 1 in the functions)."}}"#,
        )
    }

    fn turns(texts: &[&str]) -> Vec<Turn> {
        let role = |i| if i % 2 == 0 { "user" } else { "assistant" };
        texts.iter().enumerate().map(|(i, s)| Turn { role: role(i).into(), text: s.to_string(), ..Default::default() }).collect()
    }

    #[test]
    fn a_long_chat_is_put_shorter() {
        let t = target(&small_model(100_000, too_much), "test-local", true).unwrap();
        let shorten = |texts: &[&str]| tauri::async_runtime::block_on(shorten(&t, &turns(texts)));
        let texts = |chat: &[Turn]| chat.iter().map(|h| h.text.clone()).collect::<Vec<_>>();
        // One message is most of it: in parts, as the whole doesn't fit either, and with what
        // was asked still there.
        let long = format!("帮我总结：{}就这些，谢谢", "很长的文章。".repeat(20_000));
        let short = texts(&shorten(&[&long, "讲了螃蟹。", "第二段讲了什么？"]).ok().flatten().unwrap());
        assert_eq!(short[1..], ["讲了螃蟹。", "第二段讲了什么？"]);
        assert!(short[0].starts_with("帮我总结：") && short[0].ends_with("就这些，谢谢"));
        assert!(short[0].matches("要点").count() > 2 && short[0].chars().count() < 2000);
        // Many of them: what came before the question.
        let some = "平常的一句话。".repeat(100);
        let short = shorten(&[&some, &some, &some, &some, "你说呢？"]).ok().flatten().unwrap();
        assert_eq!(texts(&short)[1..], ["要点", "你说呢？"]);
        // Nothing to put shorter.
        assert!(shorten(&["你好", "在呢", "你说呢？"]).ok().flatten().is_none());
        // Far too much for it: that shows before it has been asked a hundred times.
        let t = target(&small_model(8000, too_much), "test-local", true).unwrap();
        assert!(tauri::async_runtime::block_on(super::shorten(&t, &turns(&[&long]))).is_err());
    }

    #[test]
    fn screenshots_go_and_the_rest_stays() {
        let results = || vec![("a".to_owned(), Ok(Output::Text("搜到的".into()))), ("b".to_owned(), Ok(Output::Shot("AAAA".into())))];
        // OpenAI: the tool message says the shot is gone, and the image after it goes.
        let mut msgs = vec![json!({ "role": "user", "content": "看看" })];
        let mut slots = push_results(Wire::OpenAi, &mut msgs, results());
        assert_eq!(msgs.len(), 4);
        drop_shots(&mut slots, &mut msgs, TOO_BIG);
        assert!(slots.is_empty());
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[1]["content"], "搜到的");
        assert_eq!(msgs[2]["content"], TOO_BIG);
        assert!(!msgs.iter().any(|m| m.to_string().contains("image_url")));
        // Anthropic: the result that was a shot says so instead; the text one stays.
        let mut msgs = vec![json!({ "role": "user", "content": "看看" })];
        let mut slots = push_results(Wire::Anthropic, &mut msgs, results());
        drop_shots(&mut slots, &mut msgs, BLIND);
        assert_eq!(msgs.len(), 2);
        let blocks = &msgs[1]["content"];
        assert_eq!(blocks[0]["content"], "搜到的");
        assert!(blocks[0].get("is_error").is_none());
        assert_eq!(blocks[1]["content"], BLIND);
        assert_eq!(blocks[1]["is_error"], true);
        assert!(!msgs[1].to_string().contains("base64"));
    }

    #[test]
    fn pictures_in_a_file_go_the_way_a_screenshot_does() {
        let results = || vec![("a".to_owned(), Ok(Output::Pictures("<file />".into(), vec!["AAAA".into(), "BBBB".into()])))];
        let mut msgs = Vec::new();
        let mut slots = push_results(Wire::OpenAi, &mut msgs, results());
        assert_eq!((msgs.len(), msgs[1]["content"].as_array().unwrap().len()), (2, 3));
        drop_shots(&mut slots, &mut msgs, BLIND);
        assert_eq!((msgs.len(), &msgs[0]["content"]), (1, &json!(BLIND)));
        let mut msgs = Vec::new();
        let mut slots = push_results(Wire::Anthropic, &mut msgs, results());
        assert_eq!(msgs[0]["content"][0]["content"][2]["source"]["data"], "BBBB");
        drop_shots(&mut slots, &mut msgs, BLIND);
        assert_eq!(msgs[0]["content"][0]["content"], BLIND);
    }

    /// One chat is open at a time (`CURRENT`, and its files): a turn started by another test
    /// would stop this one.
    pub(super) static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// A turn from start to end, with an app that has no window. Gives back the events.
    #[cfg(windows)]
    fn turn(app: &AppHandle, ai: AiConfig, id: u64, texts: &[&str]) -> Vec<Value> {
        turn_with(app, ai, id, turns(texts), String::new())
    }

    #[cfg(windows)]
    fn turn_with(app: &AppHandle, ai: AiConfig, id: u64, history: Vec<Turn>, memory: String) -> Vec<Value> {
        let _alone = ONE_AT_A_TIME.locked();
        turn_alone(app, ai, id, history, memory)
    }

    #[cfg(windows)]
    fn turn_alone(app: &AppHandle, ai: AiConfig, id: u64, history: Vec<Turn>, memory: String) -> Vec<Value> {
        turn_carrying(app, ai, id, history, memory, None)
    }

    #[cfg(windows)]
    fn turn_carrying(app: &AppHandle, ai: AiConfig, id: u64, history: Vec<Turn>, memory: String, carry: Option<&str>) -> Vec<Value> {
        use tauri::Listener;
        let (tx, rx) = std::sync::mpsc::channel();
        let heard = app.listen_any("ai", move |e| tx.send(serde_json::from_str::<Value>(e.payload()).unwrap()).unwrap());
        let none = String::new;
        let (known, today, memory_whole) = (None, none(), memory.clone());
        let talk = Talk { chat: id, nickname: none(), birthday: none(), now: none(), opener: none(), memory, memory_whole, known, today };
        start(app.clone(), ai, id, talk, history, None, false, carry.map(str::to_owned));
        let mut events: Vec<Value> = Vec::new();
        while !events.last().is_some_and(|e| e["kind"] == "done" || e["kind"] == "error") {
            events.push(rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap());
        }
        app.unlisten(heard);
        events
    }

    #[cfg(windows)]
    #[test]
    fn a_turn_too_long_for_the_model_gets_its_answer() {
        let mut context = crate::context();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::default().any_thread().build(context).unwrap();
        let app = app.handle();
        let kinds = |events: &[Value]| events.iter().map(|e| e["kind"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        let long = "很长的文章。".repeat(20_000);

        let events = turn(app, small_model(100_000, too_much), 1, &[&long, "讲了螃蟹。", "第二段讲了什么？"]);
        assert_eq!(kinds(&events), ["unsay", "shorten", "text", "short", "done"]);
        assert!(events[3]["text"][0]["text"].as_str().unwrap().contains("要点"));
        assert_eq!(events[3]["text"][2]["text"], "第二段讲了什么？");

        // Too long and not to be helped: what was said stays.
        let events = turn(app, small_model(100, too_much), 2, &["你好"]);
        assert_eq!(kinds(&events), ["unsay", "shorten", "error"]);
        assert!(events[2]["text"].as_str().unwrap().contains("maximum context length"));

        // Cut off after a word, with a long chat: no room. After a long reply: its limit.
        fn cut(text: String) -> String {
            let delta = json!({ "choices": [{ "delta": { "content": text }, "finish_reason": "length" }] });
            http("200 OK", &format!("data: {delta}\n\ndata: [DONE]\n\n"))
        }
        let events = turn(app, small_model(100_000, || cut("我觉".into())), 3, &[&long, "讲了螃蟹。", "第二段讲了什么？"]);
        assert_eq!(kinds(&events), ["text", "unsay", "shorten", "text", "short", "done"]);
        let events = turn(app, small_model(100_000, || cut("译文。".repeat(2000))), 4, &[&long]);
        assert_eq!(kinds(&events), ["text", "error"]);
    }

    #[test]
    fn words_quoted_come_before_what_is_asked_of_them() {
        let from_page =
            json!({ "role": "user", "text": "什么意思", "tail": "（9:00）", "files": [], "quotes": ["第一行\n\n第二行", " ", "另一处"] });
        let turn: Turn = serde_json::from_value(from_page).unwrap();
        let msgs = chat_messages(Wire::OpenAi, std::slice::from_ref(&turn), true);
        assert_eq!(msgs[0]["content"], "> 第一行\n>\n> 第二行\n\n> 另一处\n\n什么意思\n（9:00）");
        // What the user said is still only that.
        assert_eq!(turn.text, "什么意思");
        // Without any, a turn is as it was before there were quotes.
        assert!(serde_json::to_value(&turns(&["嗯"])[0]).unwrap().get("quotes").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn going_over_a_chat_starts_as_its_last_turn_did() {
        let mut context = crate::context();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::default().any_thread().build(context).unwrap();
        let (port, rx) =
            answer(|got| if got.contains("回顾这次聊天") { says("加 习惯/作息：常熬夜") } else { says("早点睡。") });
        let ai = at(port, "");
        let mut history = turns(&["还在改 bug"]);
        history[0].tail = "（一句）".into();
        let events = turn_with(app.handle(), ai.clone(), 77, history.clone(), "- 养猫".into());
        let said: Vec<(&str, &str)> = events.iter().map(|e| (e["kind"].as_str().unwrap(), e["text"].as_str().unwrap())).collect();
        assert_eq!(said, [("text", "早点睡。"), ("done", "")]);
        let sent = rx.recv().unwrap();
        assert!(sent.contains("还在改 bug\\n（一句）") && sent.contains("养猫") && sent.contains(MEMORY_TOOL), "{sent}");
        // Closed: asked once more, with everything that went out before first as it was.
        history.push(Turn { role: "assistant".into(), text: "早点睡。".into(), ..Default::default() });
        let last = last_of(77).unwrap();
        let reply = tauri::async_runtime::block_on(ask_after(&ai, &last, &history, "回顾这次聊天"));
        assert_eq!(reply.unwrap(), "加 习惯/作息：常熬夜");
        let again = rx.recv().unwrap();
        let body = |s: &str| serde_json::from_str::<Value>(&s[s.find("\r\n\r\n").unwrap() + 4..]).unwrap();
        let (before, after) = (body(&sent), body(&again));
        let n = before["messages"].as_array().unwrap().len();
        assert_eq!(before["messages"].as_array().unwrap()[..], after["messages"].as_array().unwrap()[..n]);
        assert_eq!((&before["tools"], after.get("tool_choice")), (&after["tools"], None));
        assert_eq!(after["messages"][n], json!({ "role": "assistant", "content": "早点睡。" }));
        assert_eq!(after["messages"][n + 1], json!({ "role": "user", "content": "回顾这次聊天" }));
    }

    #[cfg(windows)]
    #[test]
    fn a_turn_tells_what_it_does_on_the_way() {
        let mut context = crate::context();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::default().any_thread().build(context).unwrap();
        let (port, _) = answer(|got| {
            if got.contains(r#""role":"tool""#) {
                return says("早点睡。");
            }
            let function = json!({ "name": MEMORY_TOOL, "arguments": r#"{"names":["习惯/作息"]}"# });
            let call = json!({ "index": 0, "id": "c1", "type": "function", "function": function });
            let delta = json!({ "choices": [{ "delta": { "content": "想想", "tool_calls": [call] }, "finish_reason": "tool_calls" }] });
            http("200 OK", &format!("data: {delta}\n\ndata: [DONE]\n\n"))
        });
        let events = turn_with(app.handle(), at(port, ""), 5, turns(&["我该睡了吗"]), "- 养猫".into());
        let told: Vec<(&str, &Value)> = events.iter().map(|e| (e["kind"].as_str().unwrap(), &e["text"])).collect();
        // What it read, where it read it, and where it goes on from there.
        assert_eq!(
            told,
            [
                ("text", &json!("想想")),
                ("recall", &json!(["习惯/作息"])),
                ("round", &json!("")),
                ("text", &json!("\n")),
                ("text", &json!("早点睡。")),
                ("done", &json!("")),
            ]
        );
    }

    #[cfg(windows)]
    #[test]
    fn files_go_along_with_the_message() {
        let _alone = ONE_AT_A_TIME.locked();
        files::fresh();
        let mut context = crate::context();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::default().any_thread().build(context).unwrap();
        let dir = std::env::temp_dir().join(format!("clawd-chat-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, bytes: &[u8]| {
            std::fs::write(dir.join(name), bytes).unwrap();
            files::attach(31, &dir.join(name)).id
        };
        // One pixel, as a BMP.
        let mut bmp = b"BM".to_vec();
        for n in [58u32, 0, 54, 40, 1, 1, 1 | 24 << 16, 0, 4, 0, 0, 0, 0, 0] {
            bmp.extend(n.to_le_bytes());
        }
        let mut history = turns(&["看看这些"]);
        history[0].files = vec![file("笔记.txt", "买 菜".as_bytes()), file("图.bmp", &bmp)];
        let kinds = |events: &[Value]| events.iter().map(|e| e["kind"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        // A model that takes no pictures: told so instead, and asked without them from then on.
        let (port, rx) = answer(|got| match got.contains("image_url") {
            true => http("400 Bad Request", r#"{"error":{"message":"this model does not support image input"}}"#),
            false => says("好的"),
        });
        // The first one sent of those now waiting, and the last: one turned down may go out once
        // more as it was (`post_counted`).
        let sent = |rx: &std::sync::mpsc::Receiver<String>| {
            let first = rx.recv().unwrap();
            let last = std::iter::from_fn(|| rx.recv_timeout(std::time::Duration::from_millis(200)).ok()).last();
            (first.clone(), last.unwrap_or(first))
        };
        assert_eq!(kinds(&turn_alone(app.handle(), at(port, ""), 31, history.clone(), String::new())), ["text", "done"]);
        let (first, second) = sent(&rx);
        assert!(first.contains("买 菜") && first.contains("data:image/jpeg;base64,") && first.contains("<picture path="));
        assert!(
            second.contains("买 菜")
                && (second.contains("as=\\\"ocr\\\"") || second.contains(files::NO_PICTURES))
                && !second.contains("<picture path=")
        );
        assert_eq!(kinds(&turn_alone(app.handle(), at(port, ""), 31, history.clone(), String::new())), ["text", "done"]);
        assert!(!sent(&rx).0.contains("image_url"));
        // What the user gave isn't theirs to have said (memory.rs).
        assert!(last_of(31).unwrap().outside);
        // One that has no room for all of it gets less, and the chat stays as it is.
        history[0].files = vec![file("长文.txt", "字".repeat(19_000).as_bytes())];
        let (port, rx) = answer(|got| if got.len() > 60_000 { too_much() } else { says("好的") });
        assert_eq!(kinds(&turn_alone(app.handle(), at(port, ""), 31, history, String::new())), ["unsay", "text", "done"]);
        let (first, second) = sent(&rx);
        assert!(first.contains("chars=\\\"19000\\\">") && second.contains("shown=\\\"0-10000\\\""));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn what_goes_wrong_in_passing_is_tried_again() {
        use std::sync::Arc;
        let mut context = crate::context();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::default().any_thread().build(context).unwrap();
        // What a chat gets, asking a model that answers request number n with `reply(n)`;
        // how many it took.
        let chat = |id: u64, retries: u32, reply: fn(usize) -> String| {
            let asked = Arc::new(AtomicUsize::new(0));
            let n = asked.clone();
            let (port, _) = answer(move |_| reply(n.fetch_add(1, Ordering::SeqCst)));
            let events = turn_with(app.handle(), AiConfig { retries, ..at(port, "") }, id, turns(&["在吗"]), "- 养猫".into());
            let told: Vec<String> = events
                .iter()
                .map(|e| match e["kind"].as_str().unwrap() {
                    "retry" => format!("retry {}/{}", e["text"]["n"], e["text"]["of"]),
                    "text" | "unsay" => format!("{} {}", e["kind"].as_str().unwrap(), e["text"].as_str().unwrap()),
                    kind => kind.to_owned(),
                })
                .collect();
            (told, asked.load(Ordering::SeqCst))
        };
        fn busy() -> String {
            http("503 Service Unavailable", "{}")
        }
        /// Says a word, then goes wrong.
        fn breaks() -> String {
            let delta = json!({ "choices": [{ "delta": { "content": "我觉" } }] });
            let error = json!({ "error": { "message": "Stream ended before a terminal response event" } });
            http("200 OK", &format!("data: {delta}\n\ndata: {error}\n\n"))
        }
        fn reads() -> String {
            let function = json!({ "name": MEMORY_TOOL, "arguments": r#"{"names":["习惯/作息"]}"# });
            let call = json!({ "index": 0, "id": "c1", "type": "function", "function": function });
            let delta = json!({ "choices": [{ "delta": { "tool_calls": [call] }, "finish_reason": "tool_calls" }] });
            http("200 OK", &format!("data: {delta}\n\ndata: [DONE]\n\n"))
        }
        let of = |told: &[&str], n: usize| (told.iter().map(|s| s.to_string()).collect::<Vec<_>>(), n);

        assert_eq!(chat(11, 3, |n| if n < 2 { busy() } else { says("在呢") }), of(&["retry 1/3", "retry 2/3", "text 在呢", "done"], 3));
        // What it had said of the answer stays, and it goes on from there.
        let told = ["text 我觉", "retry 1/3", "text 在呢", "done"];
        assert_eq!(chat(12, 3, |n| if n < 1 { breaks() } else { says("在呢") }), of(&told, 2));
        // A reply with nothing in it counts as gone wrong.
        assert_eq!(chat(13, 3, |n| if n < 1 { says("") } else { says("在呢") }), of(&["retry 1/3", "text 在呢", "done"], 2));
        // As often as set, then it is up to the user; what won't pass isn't tried again.
        assert_eq!(chat(14, 2, |_| busy()), of(&["retry 1/2", "retry 2/2", "error"], 3));
        assert_eq!(chat(15, 0, |_| busy()), of(&["error"], 1));
        assert_eq!(chat(16, 3, |_| http("401 Unauthorized", "{}")), of(&["error"], 1));
        // Only the request that went wrong: the tools before it don't run again, and the
        // count starts over.
        let told = ["retry 1/1", "recall", "round", "retry 1/1", "text 在呢", "done"];
        let reply = |n| match n {
            0 | 2 => busy(),
            1 => reads(),
            _ => says("在呢"),
        };
        assert_eq!(chat(17, 1, reply), of(&told, 4));
        // A round that says nothing counts as gone wrong after one that did say something.
        fn looks() -> String {
            let function = json!({ "name": MEMORY_TOOL, "arguments": r#"{"names":["习惯/作息"]}"# });
            let call = json!({ "index": 0, "id": "c1", "type": "function", "function": function });
            let delta = json!({ "choices": [{ "delta": { "content": "我查一下", "tool_calls": [call] }, "finish_reason": "tool_calls" }] });
            http("200 OK", &format!("data: {delta}\n\ndata: [DONE]\n\n"))
        }
        let told = ["text 我查一下", "recall", "round", "retry 1/3", "text \n", "text 在呢", "done"];
        let reply = |n| match n {
            0 => looks(),
            1 => says(""),
            _ => says("在呢"),
        };
        assert_eq!(chat(18, 3, reply), of(&told, 3));
        // Found to think aloud only after it broke off: what was kept of that goes too.
        let told = ["text 我觉", "retry 1/3", "unsay ", "text 在呢", "done"];
        assert_eq!(chat(19, 3, |n| if n < 1 { breaks() } else { says("得是这样</think>在呢") }), of(&told, 2));
    }

    #[cfg(windows)]
    #[test]
    fn a_turn_gone_wrong_halfway_goes_on_from_there() {
        let _alone = ONE_AT_A_TIME.locked();
        let mut context = crate::context();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::default().any_thread().build(context).unwrap();
        let app = app.handle();
        let said =
            |events: &[Value]| -> String { events.iter().filter(|e| e["kind"] == "text").filter_map(|e| e["text"].as_str()).collect() };
        // The chat as it was asked each time: every message's role and text.
        type Sent = Vec<(String, String)>;
        fn sent(rx: &std::sync::mpsc::Receiver<String>) -> Vec<Sent> {
            let read = |got: String| {
                let body: Value = serde_json::from_str(got.split_once("\r\n\r\n").unwrap().1).unwrap();
                let message = |m: &Value| (m["role"].as_str().unwrap().to_owned(), m["content"].as_str().unwrap_or("").to_owned());
                body["messages"].as_array().unwrap()[1..].iter().map(message).collect()
            };
            std::iter::from_fn(|| rx.recv_timeout(Duration::from_millis(200)).ok()).map(read).collect()
        }
        let m = |role: &str, text: &str| (role.to_owned(), text.to_owned());
        // Looks a note up, then breaks off in the middle of the answer until the line is back.
        let up = std::sync::Arc::new(AtomicUsize::new(0));
        let line = up.clone();
        let (port, rx) = answer(move |got| {
            if got.contains("养猫") && !got.contains(r#""role":"tool""#) {
                let function = json!({ "name": MEMORY_TOOL, "arguments": r#"{"names":["习惯/作息"]}"# });
                let call = json!({ "index": 0, "id": "c1", "type": "function", "function": function });
                let delta =
                    json!({ "choices": [{ "delta": { "content": "我看看", "tool_calls": [call] }, "finish_reason": "tool_calls" }] });
                http("200 OK", &format!("data: {delta}\n\ndata: [DONE]\n\n"))
            } else if line.load(Ordering::SeqCst) == 0 {
                let delta = json!({ "choices": [{ "delta": { "content": "你平时" } }] });
                let error = json!({ "error": { "message": "The operation was aborted" } });
                http("200 OK", &format!("data: {delta}\n\ndata: {error}\n\n"))
            } else {
                says("十一点睡。")
            }
        });
        let ai = || AiConfig { retries: 1, ..at(port, "") };
        let asking = || turns(&["我几点睡"]);

        // Broken off twice, going on from what there was; none of it is taken back.
        let events = turn_alone(app, ai(), 41, asking(), "- 养猫".into());
        assert_eq!(events.last().unwrap()["kind"], "error");
        assert!(events.iter().all(|e| e["kind"] != "unsay"), "{events:?}");
        assert_eq!(said(&events), "我看看\n你平时你平时");
        let asked = sent(&rx);
        assert_eq!(asked.len(), 3);
        assert_eq!(asked[2][3..], [m("assistant", "你平时"), m("user", inner("carryOn"))]);

        // The user has it go on: from the same place, the note still looked up.
        up.store(1, Ordering::SeqCst);
        let events = turn_carrying(app, ai(), 41, asking(), "- 养猫".into(), Some("我看看\n你平时你平时"));
        assert_eq!((said(&events).as_str(), events.len()), ("十一点睡。", 2));
        let asked = sent(&rx);
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["user", "assistant", "tool", "assistant", "user"]);
        assert_eq!(asked[0][3].1, "你平时你平时");

        // With nothing kept of how it got there, from what it had said.
        let events = turn_carrying(app, ai(), 42, asking(), String::new(), Some("你平时"));
        assert_eq!(said(&events), "十一点睡。");
        assert_eq!(sent(&rx), [[m("user", "我几点睡"), m("assistant", "你平时"), m("user", inner("carryOn"))]]);
    }

    #[cfg(windows)]
    #[test]
    fn where_what_broke_off_came_from_is_kept() {
        use std::sync::Arc;
        let _alone = ONE_AT_A_TIME.locked();
        let mut context = crate::context();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::default().any_thread().build(context).unwrap();
        let app = app.handle();
        // Searches on the provider's side as it says a word, and breaks off; or answers.
        let up = Arc::new(AtomicUsize::new(0));
        let line = up.clone();
        let (port, _) = answer(move |_| {
            if line.load(Ordering::SeqCst) == 0 {
                let delta = json!({ "choices": [{ "delta": { "content": "查到了，", "annotations": [{ "type": "url_citation" }] } }] });
                let error = json!({ "error": { "message": "The operation was aborted" } });
                http("200 OK", &format!("data: {delta}\n\ndata: {error}\n\n"))
            } else {
                says("明天晴。")
            }
        });
        let ai = |model: &str| {
            let mut ai = AiConfig { retries: 0, ..at(port, "") };
            ai.profiles.get_mut("test-local").unwrap().model = model.into();
            ai
        };
        let asking = || turns(&["明天天气"]);

        // It went online before it broke off: kept with how far it got, and going over the chat
        // knows of it, with nothing of the chat gone over before.
        let events = turn_alone(app, ai("m"), 51, asking(), String::new());
        assert_eq!(events.last().unwrap()["kind"], "error");
        assert!(HALF.locked().as_ref().is_some_and(|(chat, _, g)| *chat == 51 && g.outside && g.half == "查到了，"));
        up.store(1, Ordering::SeqCst);
        let events = turn_alone(app, ai("m"), 51, asking(), String::new());
        assert_eq!(events.last().unwrap()["kind"], "done");
        assert!(last_of(51).unwrap().outside);
        // Kept by the latest chats, which other tests here look up as well.
        let forget = |chat| LAST.locked().remove(&chat);
        forget(51);

        // Gone on from what it said alone (another model, here), nothing tells where that came
        // from: as if from outside.
        let events = turn_carrying(app, ai("m2"), 52, asking(), String::new(), Some("查到了，"));
        assert_eq!(events.last().unwrap()["kind"], "done");
        assert!(last_of(52).unwrap().outside);
        forget(52);
        let events = turn_alone(app, ai("m2"), 53, asking(), String::new());
        assert_eq!(events.last().unwrap()["kind"], "done");
        assert!(!last_of(53).unwrap().outside);
        forget(53);

        // Another model doesn't go on from where the first got to; stopped, nothing is kept.
        up.store(0, Ordering::SeqCst);
        turn_alone(app, ai("m"), 54, asking(), String::new());
        assert!(HALF.locked().is_some());
        up.store(1, Ordering::SeqCst);
        let events = turn_carrying(app, ai("m2"), 54, asking(), String::new(), Some("查到了，"));
        let said: String = events.iter().filter(|e| e["kind"] == "text").filter_map(|e| e["text"].as_str()).collect();
        assert_eq!(said, "明天晴。");
        forget(54);
        up.store(0, Ordering::SeqCst);
        turn_alone(app, ai("m"), 55, asking(), String::new());
        assert!(HALF.locked().is_some());
        stop();
        assert!(HALF.locked().is_none());
    }

    #[test]
    fn a_turn_that_broke_off_counts_when_the_chat_is_gone_over() {
        let _alone = ONE_AT_A_TIME.locked();
        let last = || Last { system: System::plain("s"), kit: Kit::default(), model: "m".into(), outside: false };
        // None kept for the chat yet: the next one goes by it.
        went_out(61);
        keep_last(61, last());
        assert!(last_of(61).unwrap().outside);
        // One kept already: that one says so from now on.
        keep_last(62, last());
        went_out(62);
        keep_last(62, last());
        assert!(last_of(62).unwrap().outside);
        // Others here look up chats of their own.
        LAST.locked().retain(|chat, _| ![61, 62].contains(chat));
    }

    #[test]
    fn broken_off_between_paragraphs_it_goes_on_with_a_new_one() {
        assert!(go_on(" \n ").is_empty());
        let more = go_on("\n第一段。\n\n");
        assert_eq!(more[0]["content"], "第一段。\n\n");
        assert_eq!(more[1]["content"], inner("carryOn"));
    }

    #[cfg(windows)]
    #[test]
    fn a_provider_that_wont_count_answers_all_the_same() {
        let (port, rx) = answer(|got| if got.contains("include_usage") { http("400 Bad Request", "{}") } else { says("在呢") });
        let ask = || tauri::async_runtime::block_on(complete(&at(port, ""), "s", "u", "")).unwrap();
        assert_eq!((ask(), ask()), ("在呢".into(), "在呢".into()));
        // Asked for it once, and not again.
        let asked: Vec<bool> = (0..3).map(|_| rx.recv().unwrap().contains("include_usage")).collect();
        assert_eq!(asked, [true, false, false]);
    }

    /// A model that calls a tool first, and then has no room for what it gave: the last
    /// request (no more tools) is answered with `last`. Counts the first requests and the
    /// last ones.
    #[cfg(windows)]
    fn tool_then_too_long(last: fn() -> String) -> (AiConfig, std::sync::Arc<AtomicUsize>, std::sync::Arc<AtomicUsize>) {
        use std::sync::Arc;
        let (firsts, lasts) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (f, l) = (firsts.clone(), lasts.clone());
        let (port, _) = answer(move |got| {
            if !got.contains(r#""role":"tool""#) {
                f.fetch_add(1, Ordering::SeqCst);
                let call = json!({ "index": 0, "id": "c1", "type": "function",
                    "function": { "name": "no_such_tool", "arguments": "{}" } });
                let delta = json!({ "choices": [{ "delta": { "tool_calls": [call] }, "finish_reason": "tool_calls" }] });
                http("200 OK", &format!("data: {delta}\n\ndata: [DONE]\n\n"))
            } else if got.contains(r#""tool_choice":"none""#) {
                l.fetch_add(1, Ordering::SeqCst);
                last()
            } else {
                too_much()
            }
        });
        (at(port, ""), firsts, lasts)
    }

    #[cfg(windows)]
    #[test]
    fn a_turn_too_long_once_tools_ran_ends_there() {
        let mut context = crate::context();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::default().any_thread().build(context).unwrap();
        let app = app.handle();
        let kinds = |events: &[Value]| events.iter().map(|e| e["kind"].as_str().unwrap().to_owned()).collect::<Vec<_>>();

        // No room even without tools: it ends, and isn't started over put shorter (that
        // would run the tool again).
        let (ai, firsts, lasts) = tool_then_too_long(too_much);
        let events = turn(app, ai, 1, &["记一下"]);
        assert!(!kinds(&events).contains(&"shorten".to_owned()), "{events:?}");
        let end = events.last().unwrap();
        assert_eq!(end["kind"], "error");
        assert!(end["text"].as_str().unwrap().contains(TOO_MUCH), "{end}");
        assert_eq!(firsts.load(Ordering::SeqCst), 1);
        assert_eq!(lasts.load(Ordering::SeqCst), 1);

        // Room without them: the turn gets its answer.
        let (ai, firsts, lasts) = tool_then_too_long(|| says("记好了"));
        let events = turn(app, ai, 2, &["记一下"]);
        assert!(!kinds(&events).contains(&"shorten".to_owned()), "{events:?}");
        assert_eq!(kinds(&events).last().unwrap(), "done");
        let said: String = events.iter().filter(|e| e["kind"] == "text").filter_map(|e| e["text"].as_str()).collect();
        assert_eq!(said, "记好了");
        assert_eq!(firsts.load(Ordering::SeqCst), 1);
        assert_eq!(lasts.load(Ordering::SeqCst), 1);
    }
}
