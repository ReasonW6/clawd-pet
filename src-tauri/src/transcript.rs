//! Follows a session's transcript while a turn is under way, until its Stop, reading
//! only the bytes appended since, for what no hook reports:
//! - interrupts (Esc, or the Desktop app's stop button): Claude Code only records a
//!   "[Request interrupted by user…]" user message;
//! - what Claude says along the way: each text block of a reply is appended as soon
//!   as it is complete. Only its first line goes to the pet, and only while the user
//!   has that turned on;
//! - a tool call that is waiting for permission getting its result: in the Desktop
//!   app the user may have answered there, denying with a note goes on with no hook;
//!   the result's text tells a denial from a call that ran.

use crate::lock::Locked;
use crate::log::OrLog;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const MARKER: &str = "[Request interrupted by user";
/// How the result of a denied call starts: on the main thread, and in a subagent.
const DENIALS: [&str; 2] = ["The user doesn't want to proceed with this tool use", "Permission for this tool use was denied"];
/// Added to a denial's text when the call had in fact been allowed and was then stopped.
const CORRECTION: &str = "Correction to the text above";
/// How much of a transcript's end, then of its start, is searched for the title.
const TITLE_TAIL: u64 = 512 * 1024;
const TITLE_HEAD: u64 = 64 * 1024;
/// A session without a title yet is looked at again this often, on any event.
const UNTITLED_RECHECK: Duration = Duration::from_secs(10);
/// A title not read again in this long is forgotten (`title`).
const TITLE_KEPT: Duration = Duration::from_secs(12 * 3600);
/// How much of a reply's first line is passed on; the bubble cuts it shorter.
const REPLY_CHARS: usize = 80;
/// A transcript with no hook event and no write for this long is let go: its session
/// may have gone without a Stop, e.g. with the Desktop app quitting.
const FORGET_AFTER: Duration = Duration::from_secs(2 * 60 * 60);
/// How long a result waits for an interrupt marker written after it (`scan`): the two
/// are written moments apart, while Claude's next words after a denial with a note may
/// take many seconds.
const SETTLE: Duration = Duration::from_secs(1);

/// Pass on what Claude says (`Config::replies`).
static REPLIES: AtomicBool = AtomicBool::new(true);

pub fn show_replies(on: bool) {
    REPLIES.store(on, Ordering::SeqCst);
}

/// A transcript being followed.
struct Followed {
    /// As it was watched.
    path: PathBuf,
    session: String,
    /// Bytes already read.
    offset: u64,
    /// Results read with nothing after them yet that shows how to take them (`scan`).
    unsettled: Unsettled,
    /// A read is due once what waits in `unsettled` has waited long enough.
    settling: bool,
    touched: Instant,
}

/// A call's result, how it reads, and when it was read.
type Unsettled = Vec<(String, Option<&'static str>, Instant)>;

/// normalised transcript path -> the transcript being followed there
type Files = Arc<Mutex<HashMap<String, Followed>>>;

struct State {
    app: AppHandle,
    files: Files,
    watcher: Mutex<RecommendedWatcher>,
}

static STATE: OnceLock<State> = OnceLock::new();
/// normalised transcript path -> (session title or None, when it was read)
static TITLES: OnceLock<Mutex<HashMap<String, Title>>> = OnceLock::new();
/// A session's title, or None, and when it was read.
type Title = (Option<String>, Instant);

/// The session's title: the last "custom-title" record in its transcript. The Desktop
/// app writes one at the start and re-appends it now and then; /rename adds one too.
/// Re-read on events that come at most once per turn; while there is none yet (a
/// session started from another gets its title a little after its first prompt),
/// every UNTITLED_RECHECK on any event.
pub fn title(p: &Value) -> Option<String> {
    let path = Path::new(p["transcript_path"].as_str()?);
    let k = key(path);
    let titles = TITLES.get_or_init(Default::default);
    let event = p["hook_event_name"].as_str().unwrap_or_default();
    if event == "SessionEnd" {
        return titles.locked().remove(&k).and_then(|(t, _)| t);
    }
    let refresh = matches!(event, "SessionStart" | "UserPromptSubmit" | "Stop" | "PermissionRequest");
    if !refresh {
        if let Some((t, at)) = titles.locked().get(&k) {
            if t.is_some() || at.elapsed() < UNTITLED_RECHECK {
                return t.clone();
            }
        }
    }
    let t = read_title(path);
    let mut titles = titles.locked();
    // Sessions that ended without a SessionEnd (the desktop app quit, say) go once nothing
    // was read of them for a long while: one that is still on reads its title again.
    titles.retain(|_, (_, at)| at.elapsed() < TITLE_KEPT);
    titles.insert(k, (t.clone(), Instant::now()));
    t
}

fn read_title(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(TITLE_TAIL);
    let mut read = |from: u64, n: u64| -> Option<Vec<u8>> {
        file.seek(SeekFrom::Start(from)).ok()?;
        let mut buf = Vec::new();
        (&mut file).take(n).read_to_end(&mut buf).ok()?;
        Some(buf)
    };
    let tail = read(start, len - start)?;
    last_title(&tail).or_else(|| if start > 0 { last_title(&read(0, TITLE_HEAD)?) } else { None })
}

/// Lines cut off at either end of `buf` fail to parse and are skipped.
fn last_title(buf: &[u8]) -> Option<String> {
    String::from_utf8_lossy(buf)
        .lines()
        .rev()
        .filter(|l| l.contains("\"custom-title\""))
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v["type"] == "custom-title")?["customTitle"]
        .as_str()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

pub fn init(app: AppHandle) {
    let files: Files = Default::default();
    let f = files.clone();
    let a = app.clone();
    let Ok(watcher) = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(e) = res else { return };
        if !matches!(e.kind, EventKind::Modify(_)) {
            return;
        }
        for path in &e.paths {
            let mut files = f.locked();
            let Some(t) = files.get_mut(&key(path)) else { continue };
            t.touched = Instant::now();
            let found = scan(path, &t.session, &mut t.offset, &mut t.unsettled, false);
            report(&a, &t.session, found);
            settle_later(t, &a, &f, key(path));
        }
    }) else {
        return;
    };
    let _ = STATE.set(State { app, files, watcher: Mutex::new(watcher) });
}

/// With results waiting in `t.unsettled`: reads the transcript again once they have
/// waited `SETTLE`, so that they count even if nothing more is written.
fn settle_later(t: &mut Followed, app: &AppHandle, files: &Files, k: String) {
    if t.unsettled.is_empty() || t.settling {
        return;
    }
    t.settling = true;
    let (app, files) = (app.clone(), files.clone());
    std::thread::spawn(move || {
        std::thread::sleep(SETTLE + Duration::from_millis(100));
        let mut all = files.locked();
        let Some(t) = all.get_mut(&k) else { return };
        t.settling = false;
        let path = t.path.clone();
        report(&app, &t.session, scan(&path, &t.session, &mut t.offset, &mut t.unsettled, false));
        settle_later(t, &app, &files, k);
    });
}

fn report(app: &AppHandle, session: &str, found: Found) {
    // Results the interrupt wrote are already None (`scan`); answered ones before it
    // keep what they were, so they go first. (Results read with the interrupt still to
    // come wait in `unsettled` for a moment, so none was let go as it read.)
    for (call, outcome) in &found.answered {
        crate::server::answered(call, *outcome);
    }
    if found.interrupt.is_some() {
        crate::server::interrupted(session);
    }
    if let Some((text, ts)) = found.reply {
        app.emit("hook-event", json!({ "hook_event_name": "Reply", "session_id": session, "text": text, "timestamp": ts }))
            .or_log("emit hook-event");
    }
    if let Some(ts) = found.interrupt {
        app.emit("hook-event", json!({ "hook_event_name": "Interrupt", "session_id": session, "timestamp": ts })).or_log("emit hook-event");
    }
}

/// Called with every hook event.
pub fn on_hook(p: &Value) {
    let Some(st) = STATE.get() else { return };
    forget_stale(st);
    let Some(path) = p["transcript_path"].as_str().map(PathBuf::from) else { return };
    let k = key(&path);
    // A subagent's events carry the session's transcript too, but its prompt doesn't
    // start a turn of the session, and one left in the background runs on after it.
    let main = !p["agent_id"].is_string();
    match p["hook_event_name"].as_str().unwrap_or_default() {
        // Not every turn starts with a prompt: a background task finishing, or the Desktop
        // app waking a session, starts one too. A prompt reads on from there, so that a
        // marker left over from before it isn't taken for this turn's.
        ev @ ("UserPromptSubmit" | "PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "PreCompact") => {
            let session = p["session_id"].as_str().unwrap_or("default").to_string();
            let restart = main && ev == "UserPromptSubmit";
            let end = || std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let fresh = {
                let mut files = st.files.locked();
                match files.get_mut(&k) {
                    Some(t) => {
                        t.touched = Instant::now();
                        if restart {
                            t.offset = end();
                            t.unsettled.clear();
                            t.session = session;
                        }
                        false
                    }
                    None if main => {
                        let t = Followed {
                            path: path.clone(),
                            session,
                            offset: end(),
                            unsettled: Vec::new(),
                            settling: false,
                            touched: Instant::now(),
                        };
                        files.insert(k.clone(), t);
                        true
                    }
                    None => false,
                }
            };
            // Never call into the watcher while holding `files`: its callback takes that lock.
            // A failed watch (e.g. the file doesn't exist yet) must not leave the entry
            // behind, or later events would never retry.
            if fresh && st.watcher.locked().watch(&path, RecursiveMode::NonRecursive).is_err() {
                st.files.locked().remove(&k);
            }
        }
        "Stop" | "StopFailure" | "SessionEnd" => {
            let removed = st.files.locked().remove(&k);
            if let Some(mut t) = removed {
                // The reply's last words are written just before Stop, and the watcher
                // may not have reported them yet. This runs before Stop reaches the pet.
                report(&st.app, &t.session, scan(&path, &t.session, &mut t.offset, &mut t.unsettled, true));
                let _ = st.watcher.locked().unwatch(&t.path);
            }
        }
        _ => {}
    }
}

/// Lets go of transcripts whose session went quiet without a Stop.
fn forget_stale(st: &State) {
    let stale: Vec<PathBuf> = {
        let mut files = st.files.locked();
        let keys: Vec<String> = files.iter().filter(|(_, t)| t.touched.elapsed() > FORGET_AFTER).map(|(k, _)| k.clone()).collect();
        keys.iter().filter_map(|k| files.remove(k)).map(|t| t.path).collect()
    };
    if stale.is_empty() {
        return;
    }
    let mut watcher = st.watcher.locked();
    for path in stale {
        let _ = watcher.unwatch(&path);
    }
}

/// Whether a hook's `transcript_path` is one to read and watch: a `.jsonl` under Claude
/// Code's `projects` folder, links followed. Anything can send the server a path.
pub fn allowed(path: &Path) -> bool {
    under(path, &crate::hooks::claude_dir().join("projects"))
}

fn under(path: &Path, root: &Path) -> bool {
    use std::path::Component;
    if !path.is_absolute() || path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("jsonl")) {
        return false;
    }
    if path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return false;
    }
    // A session's file, or even its folder, may not be there yet at its start: the part
    // that is there is resolved, and nothing below it can be a link yet.
    let Some(there) = path.ancestors().find(|a| a.exists()) else { return false };
    let (Ok(real), Ok(rest), Ok(root)) = (there.canonicalize(), path.strip_prefix(there), root.canonicalize()) else {
        return false;
    };
    let real = real.join(rest);
    real.starts_with(&root) && real != root
}

/// The watcher may report a path with different case or separators than the hook.
fn key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

#[derive(Default)]
struct Found {
    /// The first line of the latest thing Claude said, and when.
    reply: Option<(String, String)>,
    /// When the turn was interrupted.
    interrupt: Option<String>,
    /// Calls waiting for permission that got their result, and how they were answered.
    answered: Vec<(String, Option<&'static str>)>,
}

/// Looks through the complete lines appended since `offset`.
///
/// A result only counts once what follows it shows how to take it: Claude writing
/// again keeps it as it reads; an interrupt first means the interrupt wrote it (a
/// denial without a note, or a stop while a call waited or ran), so it says nothing of
/// how the call was answered. Until then it waits in `unsettled`, across reads, since
/// the two may be written apart; after `SETTLE` with no interrupt it counts as it
/// reads. `last`: the turn is over, so what waits counts as it reads.
fn scan(path: &Path, session: &str, offset: &mut u64, unsettled: &mut Unsettled, last: bool) -> Found {
    scan_with(path, || crate::server::asking(session), offset, unsettled, last)
}

/// `scan`, with the calls still waiting for permission in the session from `asking`,
/// asked once the new lines are read (so the tests needn't hold requests).
fn scan_with(path: &Path, asking: impl FnOnce() -> Vec<String>, offset: &mut u64, unsettled: &mut Unsettled, last: bool) -> Found {
    let mut found = Found::default();
    let text = read_from(path, offset).unwrap_or_default();
    let replies = REPLIES.load(Ordering::SeqCst);
    // A result names its call this way; the call itself has it as "id".
    let asking: Vec<(String, String)> = asking().into_iter().map(|call| (format!(r#""tool_use_id":"{call}""#), call)).collect();
    for l in text.lines() {
        // The id may also turn up quoted in other text (a command, a file); only a
        // user message carrying the result counts. The substring is just the cheap check.
        let mut parsed: Option<Value> = None;
        for (needle, call) in &asking {
            let known = found.answered.iter().any(|(c, _)| c == call) || unsettled.iter().any(|(c, ..)| c == call);
            if !l.contains(needle.as_str()) || known {
                continue;
            }
            let v = parsed.get_or_insert_with(|| serde_json::from_str(l).unwrap_or(Value::Null));
            if let Some(outcome) = answers(v, call) {
                unsettled.push((call.clone(), outcome, Instant::now()));
            }
        }
        // Unescaped, so the record's own type and not text quoting one.
        if l.contains(r#""type":"assistant""#) {
            found.answered.extend(unsettled.drain(..).map(|(call, outcome, _)| (call, outcome)));
        }
        let interrupt = l.contains(MARKER);
        let reply = replies && l.contains(r#""assistant""#) && l.contains(r#""text""#);
        if !interrupt && !reply {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(l) else { continue };
        let ts = || v["timestamp"].as_str().unwrap_or_default().to_string();
        if interrupt && is_interrupt(&v) {
            found.interrupt = Some(ts());
            found.answered.extend(unsettled.drain(..).map(|(call, ..)| (call, None)));
        } else if let Some(line) = reply.then(|| said(&v)).flatten() {
            found.reply = Some((line, ts()));
        }
    }
    // Read in order, so the ones that waited long enough are at the front.
    let due = if last { unsettled.len() } else { unsettled.iter().take_while(|(.., at)| at.elapsed() >= SETTLE).count() };
    found.answered.extend(unsettled.drain(..due).map(|(call, outcome, _)| (call, outcome)));
    found
}

/// In a user message with the result of tool call `call`: how the call was answered,
/// `ALLOWED` (it ran), `DENIED`, or `None` when it didn't run and wasn't denied either
/// (cancelled, expired, interrupted, skipped, or stopped after it was allowed).
fn answers(v: &Value, call: &str) -> Option<Option<&'static str>> {
    use crate::server::{ALLOWED, DENIED};
    if v["type"] != "user" && v["message"]["role"] != "user" {
        return None;
    }
    let content = v["message"]["content"].as_array()?;
    let result = content.iter().find(|b| b["type"] == "tool_result" && b["tool_use_id"] == call)?;
    let text = match &result["content"] {
        Value::String(s) => s.as_str(),
        Value::Array(items) => items.iter().find_map(|i| i["text"].as_str()).unwrap_or_default(),
        _ => "",
    };
    let text = text.trim_start();
    let denial = || DENIALS.iter().any(|d| text.starts_with(d)) && !text.contains(CORRECTION);
    // Recent versions put why a call didn't run on the record.
    if let Some(kind) = v["toolDenialKind"].as_str() {
        return Some(if kind == "user-rejected" && denial() { DENIED } else { None });
    }
    // Without it: the call ran, or an older version only says so in the text. An
    // error that isn't a denial may be a call that never ran (cancelled, expired, a
    // sibling call's error...); one that did run has its PostToolUseFailure anyway.
    if result["is_error"] != true {
        return Some(ALLOWED);
    }
    Some(if denial() { DENIED } else { None })
}

fn read_from(path: &Path, offset: &mut u64) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len < *offset {
        *offset = len;
    }
    file.seek(SeekFrom::Start(*offset)).ok()?;
    let mut buf = Vec::new();
    file.take(len - *offset).read_to_end(&mut buf).ok()?;
    let complete = buf.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    *offset += complete as u64;
    Some(String::from_utf8_lossy(&buf[..complete]).into_owned())
}

/// The first line of text in a main-thread assistant message, without Markdown marks.
fn said(v: &Value) -> Option<String> {
    if v["type"] != "assistant" || v["isSidechain"] == true {
        return None;
    }
    let content = v["message"]["content"].as_array()?;
    let text = content.iter().rev().find(|i| i["type"] == "text")?["text"].as_str()?;
    let line = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("```"))?;
    let line = line.trim_start_matches(['#', '>', '-', '*', ' ']).replace("**", "").replace('`', "");
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let mut out: String = line.chars().take(REPLY_CHARS).collect();
    if line.chars().count() > REPLY_CHARS {
        out.push('…');
    }
    Some(out)
}

/// A main-thread user message whose text starts with the marker. The plain substring
/// also shows up elsewhere, e.g. in a tool call that greps for it.
fn is_interrupt(v: &Value) -> bool {
    if v["type"] != "user" || v["isSidechain"] == true {
        return false;
    }
    match &v["message"]["content"] {
        Value::String(s) => s.starts_with(MARKER),
        Value::Array(items) => items.iter().any(|i| i["type"] == "text" && i["text"].as_str().is_some_and(|t| t.starts_with(MARKER))),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_transcripts_under_the_projects_folder() {
        let base = std::env::temp_dir().join(format!("clawd-pet-transcripts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("projects");
        let project = root.join("C--code-pet");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("a.jsonl"), "").unwrap();
        std::fs::write(base.join("secret.jsonl"), "").unwrap();

        assert!(under(&project.join("a.jsonl"), &root));
        // Not written yet, nor its folder.
        assert!(under(&project.join("b.jsonl"), &root));
        assert!(under(&root.join("new-project").join("c.jsonl"), &root));
        assert!(!under(&project.join("a.txt"), &root));
        assert!(!under(&project.join("..").join("..").join("secret.jsonl"), &root));
        assert!(!under(&base.join("secret.jsonl"), &root));
        assert!(!under(Path::new("relative/a.jsonl"), &root));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&base, project.join("out")).unwrap();
            assert!(!under(&project.join("out").join("secret.jsonl"), &root));
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A user message with the result of call `call`: `text`, an error or not.
    fn result(call: &str, text: &str, error: bool) -> Value {
        json!({ "type": "user", "message": { "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": call, "content": text, "is_error": error }
        ] } })
    }

    #[test]
    fn a_result_tells_how_the_call_was_answered() {
        use crate::server::{ALLOWED, DENIED};
        assert_eq!(answers(&result("c1", "file written", false), "c1"), Some(ALLOWED));
        assert_eq!(answers(&result("c1", DENIALS[0], true), "c1"), Some(DENIED));
        assert_eq!(answers(&result("c1", DENIALS[1], true), "c1"), Some(DENIED));
        // An error that isn't a denial, and a denial corrected after it was allowed.
        assert_eq!(answers(&result("c1", "Request timed out", true), "c1"), Some(None));
        let corrected = format!("{} {CORRECTION}", DENIALS[0]);
        assert_eq!(answers(&result("c1", &corrected, true), "c1"), Some(None));
        // Another call's result, or no user message: nothing about this one.
        assert_eq!(answers(&result("c2", "ok", false), "c1"), None);
        assert_eq!(answers(&json!({ "type": "assistant", "message": { "content": [] } }), "c1"), None);
        // Newer versions say why it didn't run.
        let mut rejected = result("c1", DENIALS[0], true);
        rejected["toolDenialKind"] = json!("user-rejected");
        assert_eq!(answers(&rejected, "c1"), Some(DENIED));
        rejected["toolDenialKind"] = json!("cancelled");
        assert_eq!(answers(&rejected, "c1"), Some(None));
    }

    #[test]
    fn a_result_counts_by_what_follows_it() {
        use crate::server::ALLOWED;
        let dir = std::env::temp_dir().join(format!("clawd-pet-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.jsonl");
        let asking = || vec!["c1".to_string()];
        let assistant = json!({ "type": "assistant", "message": { "role": "assistant", "content": [] } });
        let interrupt = json!({ "type": "user", "message": { "role": "user", "content": format!("{MARKER} for tool use]") } });
        let lines = |vs: &[&Value]| vs.iter().map(|v| v.to_string() + "\n").collect::<String>();

        // Claude writing again after it: it counts as it reads.
        std::fs::write(&path, lines(&[&result("c1", "ok", false), &assistant])).unwrap();
        let (mut offset, mut unsettled) = (0, Vec::new());
        let found = scan_with(&path, asking, &mut offset, &mut unsettled, false);
        assert_eq!(found.answered, vec![("c1".to_string(), ALLOWED)]);
        assert!(unsettled.is_empty() && found.interrupt.is_none());

        // An interrupt after it: the interrupt wrote it, so it says nothing of the answer.
        std::fs::write(&path, lines(&[&result("c1", DENIALS[0], true), &interrupt])).unwrap();
        let (mut offset, mut unsettled) = (0, Vec::new());
        let found = scan_with(&path, asking, &mut offset, &mut unsettled, false);
        assert_eq!(found.answered, vec![("c1".to_string(), None)]);
        assert!(found.interrupt.is_some());

        // Nothing after it yet: it waits, and counts as it reads once the turn is over.
        std::fs::write(&path, lines(&[&result("c1", "ok", false)])).unwrap();
        let (mut offset, mut unsettled) = (0, Vec::new());
        assert!(scan_with(&path, asking, &mut offset, &mut unsettled, false).answered.is_empty());
        assert_eq!(unsettled.len(), 1);
        let found = scan_with(&path, asking, &mut offset, &mut unsettled, true);
        assert_eq!(found.answered, vec![("c1".to_string(), ALLOWED)]);

        // A call nobody is asking about is passed over.
        std::fs::write(&path, lines(&[&result("c9", "ok", false), &assistant])).unwrap();
        let (mut offset, mut unsettled) = (0, Vec::new());
        assert!(scan_with(&path, asking, &mut offset, &mut unsettled, true).answered.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
