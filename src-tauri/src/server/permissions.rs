//! Permission requests held until they are answered: in the bubble, or in Claude Code
//! itself, which the hooks and the transcript show (`Shared::observe`, `answered`,
//! `ShellRuns`). What the bubble is sent of a request (`for_bubble`) is here too.

use super::http::{client_alive, respond};
use super::{emit_hook, EVENT_FIELDS};
use crate::lock::Locked;
use crate::log::OrLog;
use crate::state::AppState;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::io;
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// Hook timeout is 600s; give up a little earlier so Claude Code gets a clean reply.
const PERMISSION_MAX_WAIT: Duration = Duration::from_secs(590);
/// How many tool calls not yet claimed by a permission request are remembered.
const CALLS_KEPT: usize = 64;
/// Tools that run a shell command, each run with an output file of its own (`ShellRuns`).
const SHELL_TOOLS: &[&str] = &["Bash", "PowerShell"];
/// Tools whose runs also make such a file. A held request for one of these makes a new
/// file ambiguous for a held shell request of the same session.
const OUTPUT_TOOLS: &[&str] = &["Bash", "PowerShell", "Monitor"];
/// Sessions whose stirs are remembered at most; past it, those with no held request go.
const STIRS_KEPT: usize = 512;
/// Calls that only wait for a subagent. Its own calls have their PreToolUse, which
/// `ShellRuns` counts, so they don't need to hold back the early release.
const SUBAGENT_TOOLS: &[&str] = &["Agent", "Task"];

/// How a held request was answered in Claude Code itself, when that shows.
pub const ALLOWED: Option<&str> = Some("allow");
pub const DENIED: Option<&str> = Some("deny");

/// A tool call from its PreToolUse, until a permission request claims it or it ends.
struct Call {
    id: String,
    session: String,
    agent: Option<String>,
    tool: String,
    input: Value,
    /// `Shared::stirred` for its session, counting this call.
    stir: u64,
    /// Its permission request was let go while the call may still run or wait in
    /// Claude Code: kept only so that `alone` sees it under way, never claimed again.
    let_go: bool,
}

/// How a held request ended.
enum Answer {
    /// From the bubble: the raw JSON response for Claude Code (empty: no decision).
    Bubble(String),
    /// Answered in Claude Code itself: `ALLOWED`, `DENIED`, or `None` when that doesn't show.
    Elsewhere(Option<&'static str>),
}

/// A permission request whose connection is being held.
struct Pending {
    tx: mpsc::Sender<Answer>,
    session: String,
    /// The subagent asking, if it isn't the main thread.
    agent: Option<String>,
    tool: String,
    /// The `tool_use_id` of the call asking: PermissionRequest doesn't carry it, the
    /// PreToolUse just before does.
    call: Option<String>,
}

#[derive(Default)]
pub struct Shared {
    pub bubbles: AtomicBool,
    next_id: AtomicU64,
    pending: Mutex<HashMap<u64, Pending>>,
    /// Oldest first.
    calls: Mutex<VecDeque<Call>>,
    /// session id -> when something last happened in it that can make a shell output
    /// file: a call started (PreToolUse), or a held request for a tool that makes one
    /// was let go, which it may then run. Tells `ShellRuns` whether such a thing
    /// happened since it last looked, even one that was over before the next look.
    /// Values come from `last_stir`, so they only grow, also across a session's entry
    /// being dropped and made again.
    stirs: Mutex<HashMap<String, u64>>,
    last_stir: AtomicU64,
}

/// For transcript.rs, which sees what no hook reports.
static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

impl Shared {
    /// Answer a held permission request. `body` is the raw JSON response for Claude Code
    /// (empty string = no decision).
    pub fn resolve(&self, id: u64, body: String) -> bool {
        let denied = serde_json::from_str::<Value>(&body)
            .is_ok_and(|v| v.pointer("/hookSpecificOutput/decision/behavior").and_then(Value::as_str) == Some("deny"));
        match self.take(id, !denied) {
            Some(p) => p.tx.send(Answer::Bubble(body)).is_ok(),
            None => false,
        }
    }

    /// Takes held request `id` off the list. `going`: its call may run, or still wait
    /// in Claude Code, from now on (it wasn't denied, and nothing showed it ended).
    fn take(&self, id: u64, going: bool) -> Option<Pending> {
        let mut pending = self.pending.locked();
        let p = pending.remove(&id)?;
        self.let_go(&p, going);
        Some(p)
    }

    /// For a request just taken off the list: once a request for a tool that makes an
    /// output file isn't held any more, a new file may be its run. Called with
    /// `pending` locked, so that no look at the files sees it gone and not yet stirred
    /// or not yet under way. `going`: its call stays under way for `alone` until it
    /// ends (PostToolUse, its thread's turn over, an interrupt), since its file may
    /// come at any time; a call that wasn't claimed, until its thread's turn is over.
    fn let_go(&self, p: &Pending, going: bool) {
        if !OUTPUT_TOOLS.contains(&p.tool.as_str()) {
            return;
        }
        self.stir(&p.session, false);
        if going {
            let id = p.call.clone().unwrap_or_else(|| format!("let-go-{}", self.last_stir.load(Ordering::SeqCst)));
            let call = Call {
                id,
                session: p.session.clone(),
                agent: p.agent.clone(),
                tool: p.tool.clone(),
                input: Value::Null,
                stir: 0,
                let_go: true,
            };
            self.remember(&mut self.calls.locked(), call);
        }
    }

    /// Adds a call; past `CALLS_KEPT`, the oldest one not let go is forgotten first.
    fn remember(&self, calls: &mut VecDeque<Call>, call: Call) {
        if calls.len() >= CALLS_KEPT {
            let i = calls.iter().position(|c| !c.let_go).unwrap_or(0);
            calls.remove(i);
        }
        calls.push_back(call);
    }

    /// Lets go of the held requests `stale` picks, as answered elsewhere with `outcome`.
    fn release(&self, outcome: Option<&'static str>, stale: impl Fn(&Pending) -> bool) {
        self.pending.locked().retain(|_, p| {
            let drop = stale(p);
            if drop {
                // Released by what showed the call ended, or its thread's turn did.
                self.let_go(p, false);
                let _ = p.tx.send(Answer::Elsewhere(outcome));
            }
            !drop
        });
    }

    /// Notes that something happened in the session that can make an output file;
    /// returns its mark. Session ids that aren't UUID-like aren't kept. `trim`: may drop
    /// other sessions' entries when there are too many, which looks at `pending`, so
    /// never with it locked.
    fn stir(&self, session: &str, trim: bool) -> u64 {
        let mark = self.last_stir.fetch_add(1, Ordering::SeqCst) + 1;
        if !is_session_id(session) {
            return mark;
        }
        let mut stirs = self.stirs.locked();
        if trim && stirs.len() >= STIRS_KEPT && !stirs.contains_key(session) {
            // `let_go` takes the locks the other way round.
            drop(stirs);
            let held: HashSet<String> = self.pending.locked().values().map(|p| p.session.clone()).collect();
            stirs = self.stirs.locked();
            stirs.retain(|k, _| held.contains(k));
        }
        stirs.insert(session.to_string(), mark);
        mark
    }

    /// The session's last stir, or 0.
    fn stirred(&self, session: &str) -> u64 {
        self.stirs.locked().get(session).copied().unwrap_or(0)
    }

    /// Forgets the session's stirs when it has no held request, which may still be
    /// looking at them.
    fn forget_stirs(&self, session: &str) {
        let held = self.pending.locked().values().any(|p| p.session == session);
        if !held {
            self.stirs.locked().remove(session);
        }
    }

    /// Whether a shell command that just started in the session of held request `id`
    /// can only be its own: no other request of the session for a tool that makes an
    /// output file is held, and no other call of the session is under way (calls that
    /// never ended count too, until their thread's turn is over; a call that only waits
    /// for a subagent doesn't). That nothing else stirred since is `ShellRuns`' part.
    fn alone(&self, id: u64) -> bool {
        let session = {
            let pending = self.pending.locked();
            let Some(me) = pending.get(&id) else { return false };
            let output = |p: &Pending| OUTPUT_TOOLS.contains(&p.tool.as_str());
            if pending.iter().any(|(&k, p)| k != id && p.session == me.session && output(p)) {
                return false;
            }
            me.session.clone()
        };
        !self.calls.locked().iter().any(|c| c.session == session && !SUBAGENT_TOOLS.contains(&c.tool.as_str()))
    }

    /// Keeps track of tool calls, and lets go of the requests an event shows were
    /// answered in Claude Code itself: the Desktop app asks there at the same time as
    /// the hook runs, and leaves the hook running when the user answers there.
    /// Called before the event is acknowledged, so Claude Code can't move on to its
    /// next permission request before this one is accounted for.
    pub(super) fn observe(&self, e: &Value) {
        let session = e["session_id"].as_str().unwrap_or_default();
        let agent = e["agent_id"].as_str();
        let call = e["tool_use_id"].as_str();
        match e["hook_event_name"].as_str().unwrap_or_default() {
            "PreToolUse" => {
                let stir = self.stir(session, true);
                let Some(id) = call else { return };
                let call = Call {
                    id: id.to_string(),
                    session: session.to_string(),
                    agent: agent.map(str::to_string),
                    tool: e["tool_name"].as_str().unwrap_or_default().to_string(),
                    input: e["tool_input"].clone(),
                    stir,
                    let_go: false,
                };
                self.remember(&mut self.calls.locked(), call);
            }
            // The tool ran, so it was allowed.
            "PostToolUse" | "PostToolUseFailure" => {
                let Some(id) = call else { return };
                // Requests first, then calls: a request being let go as this comes puts
                // its call back (`let_go`) with `pending` locked, so either order of the
                // two leaves no call behind.
                self.release(ALLOWED, |p| p.call.as_deref() == Some(id));
                self.calls.locked().retain(|c| c.id != id);
            }
            // The turn of that thread is over: it ended, or a new prompt ended it.
            "Stop" | "StopFailure" | "SubagentStop" | "UserPromptSubmit" => {
                self.release(None, |p| p.session == session && p.agent.as_deref() == agent);
                self.calls.locked().retain(|c| !(c.session == session && c.agent.as_deref() == agent));
                if agent.is_none() {
                    self.forget_stirs(session);
                }
            }
            "SessionEnd" => {
                self.release(None, |p| p.session == session);
                self.calls.locked().retain(|c| c.session != session);
                self.forget_stirs(session);
            }
            _ => {}
        }
    }

    /// The call a permission request is for: the earliest unclaimed one of the same
    /// thread, tool and input (identical calls in parallel ask in the order they were
    /// made); or, if a hook changed the input on the way, the only unclaimed one of that
    /// thread and tool. With the call's id, its session's stir as of the call.
    fn claim(&self, p: &Value) -> Option<(String, u64)> {
        let (session, agent, tool) = (p["session_id"].as_str()?, p["agent_id"].as_str(), p["tool_name"].as_str()?);
        let mut calls = self.calls.locked();
        let ours = |c: &Call| !c.let_go && c.session == session && c.agent.as_deref() == agent && c.tool == tool;
        let i = calls.iter().position(|c| ours(c) && c.input == p["tool_input"]).or_else(|| {
            let mut same = calls.iter().enumerate().filter(|(_, c)| ours(c)).map(|(i, _)| i);
            match (same.next(), same.next()) {
                (Some(i), None) => Some(i),
                _ => None,
            }
        })?;
        calls.remove(i).map(|c| (c.id, c.stir))
    }
}

/// From the session's transcript: the calls still waiting for permission in `session`.
pub fn asking(session: &str) -> Vec<String> {
    let Some(shared) = SHARED.get() else { return Vec::new() };
    let pending = shared.pending.locked();
    pending.values().filter(|p| p.session == session).filter_map(|p| p.call.clone()).collect()
}

/// From the session's transcript: the call got its result, so it was answered:
/// `DENIED`, `ALLOWED` and run, or `None` when the result doesn't show which (the call
/// was cancelled, or ended without running). Denying with a note in the Desktop app
/// lets the turn go on with no hook for it.
pub fn answered(call: &str, outcome: Option<&'static str>) {
    if let Some(shared) = SHARED.get() {
        shared.release(outcome, |p| p.call.as_deref() == Some(call));
    }
}

/// From the session's transcript: the main thread's turn was interrupted. Subagents'
/// requests go too: they stop with it, and how they were answered shows in their own
/// transcripts, which aren't watched. So do the main thread's calls: those that were
/// running stopped, and those that never ran won't end. A background subagent's may
/// outlive the turn; they end with their PostToolUse or its SubagentStop.
pub fn interrupted(session: &str) {
    if let Some(shared) = SHARED.get() {
        shared.release(None, |p| p.session == session);
        shared.calls.locked().retain(|c| !(c.session == session && c.agent.is_none()));
    }
}

/// Each shell command Claude Code runs gets an output file of its own as it starts,
/// `b<id>.output` in `<temp>\claude\<hash>\<session id>\tasks`. In the Desktop app a
/// command allowed there starts while the hook is still held, and its PostToolUse only
/// comes once it is done, which for a long one is minutes later; the new file shows
/// at once that it started. This is Claude Code's own layout: where it isn't found,
/// PostToolUse still settles the request.
///
/// Other threads of the session (and subagents, whose files go into the session's
/// folder too) make such files as well, and a background command or Monitor keeps its
/// file after returning at once. So a new file only counts while nothing else that can
/// make one has happened in the session (`Shared::stirred`) since a moment when every
/// such thing before it was over, and so had made its file already.
struct ShellRuns {
    session: String,
    dirs: Vec<PathBuf>,
    seen: HashSet<OsString>,
    looked: Instant,
    /// The session's stir as of the last moment nothing else was under way.
    base: u64,
}

impl ShellRuns {
    /// `stir`: as of the request's own PreToolUse, so that a call started between that
    /// and the request counts as another; or now, if that call wasn't found. Only taken
    /// when nothing else is under way now (as `started` moves it); otherwise something
    /// earlier may make its file after the look below, and no file counts until a look
    /// when the session is quiet sets the base. `id`: the held request, already listed.
    fn new(session: &str, shared: &Shared, stir: Option<u64>, id: u64) -> Self {
        let base = if shared.alone(id) { stir.unwrap_or_else(|| shared.stirred(session)) } else { u64::MAX };
        let mut runs = ShellRuns { session: session.to_string(), dirs: Vec::new(), seen: HashSet::new(), looked: Instant::now(), base };
        runs.find();
        runs.seen = runs.outputs();
        runs
    }

    fn find(&mut self) {
        self.looked = Instant::now();
        // A session id is a UUID; anything else isn't looked for on disk.
        if !is_session_id(&self.session) {
            return;
        }
        let Ok(hashes) = std::fs::read_dir(std::env::temp_dir().join("claude")) else { return };
        self.dirs = hashes.flatten().map(|h| h.path().join(&self.session).join("tasks")).filter(|d| d.is_dir()).collect();
    }

    fn outputs(&self) -> HashSet<OsString> {
        let shell = |n: &OsString| n.to_str().is_some_and(|n| n.starts_with('b') && n.ends_with(".output"));
        // (A session id is checked in `find`, before any folder is listed.)
        self.dirs
            .iter()
            .filter_map(|d| std::fs::read_dir(d).ok())
            .flat_map(|files| files.flatten().map(|f| f.file_name()))
            .filter(shell)
            .collect()
    }

    /// Whether a command of the session started since the last look, with nothing else
    /// that can make an output file happening in the session meanwhile. `id`: the held
    /// request this is for.
    fn started(&mut self, shared: &Shared, id: u64) -> bool {
        if self.dirs.is_empty() {
            // The session's first command makes the folder.
            if self.looked.elapsed() < Duration::from_secs(1) {
                return false;
            }
            self.find();
        }
        let before = shared.stirred(&self.session);
        // With nothing else under way or held now, all that `before` counts is over and
        // has made its file, which the look below lists; so later files can be compared
        // with `before`. Otherwise something counted may make its file later, and the
        // base stays where it was.
        let quiet = shared.alone(id);
        let now = self.outputs();
        // Read after the look: any file listed was made by something counted by now.
        let after = shared.stirred(&self.session);
        let new = now.iter().any(|n| !self.seen.contains(n));
        let ours = new && after == self.base;
        self.seen.extend(now);
        if quiet {
            self.base = before;
        }
        ours
    }
}

/// A session id as Claude Code makes them (a UUID, 8-4-4-4-12 hex digits), not just
/// anything an event says.
fn is_session_id(s: &str) -> bool {
    s.len() == 36 && s.char_indices().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == '-' } else { c.is_ascii_hexdigit() })
}

/// The arguments the bubble shows for a tool: the first of these the call has, in this
/// order (`summarize` in pet.js, which goes by the same list).
const SHOWN_ARGS: &[&str] = &["command", "file_path", "notebook_path", "url", "query", "pattern"];

/// Arguments that hold what goes into a file, of any other tool (an MCP server's that writes
/// files, say): named in the bubble, but what they hold stays here.
const CONTENT_ARGS: &[&str] = &["content", "file_text", "new_source", "new_string", "old_string", "edits"];

/// How much of the other arguments the bubble shows, as "key: value" lines (pet.js cuts
/// them there too).
const SHOWN_ARGS_CHARS: usize = 400;

/// A permission request as the bubble gets it: the fields a hook event carries, the
/// suggested rules, and of `tool_input` only what the bubble shows. File contents and
/// replacements stay here (a Write's `content`, an Edit's `new_string`...), as they do
/// for a hook event. A question keeps its whole `tool_input`: the answer has to give it
/// back unchanged, or Claude Code turns it down.
fn for_bubble(payload: &Value) -> Value {
    let Some(mut o) = payload.as_object().cloned() else { return payload.clone() };
    let input = o.remove("tool_input");
    o.retain(|key, _| key.starts_with('_') || key == "permission_suggestions" || EVENT_FIELDS.contains(&key.as_str()));
    let ask = o.get("tool_name").and_then(Value::as_str) == Some("AskUserQuestion");
    let shown = match input {
        Some(input) if ask => input,
        Some(Value::Object(args)) => shown_args(args),
        _ => json!({}),
    };
    o.insert("tool_input".into(), shown);
    Value::Object(o)
}

fn shown_args(mut args: serde_json::Map<String, Value>) -> Value {
    // Only the one it shows, as pet.js picks it: there, "" (and null, false, 0) is none.
    let truthy = |v: &Value| !matches!(v, Value::Null | Value::Bool(false)) && v != "" && v.as_f64() != Some(0.0);
    if let Some(key) = SHOWN_ARGS.iter().find(|k| args.get(**k).is_some_and(truthy)) {
        let value = args.remove(*key).unwrap_or_default();
        return Value::Object([((*key).to_string(), value)].into_iter().collect());
    }
    // Anything else (MCP tools mostly): each argument as text, cut where the bubble
    // stops showing them.
    let mut left = SHOWN_ARGS_CHARS + 1;
    let mut cut = serde_json::Map::new();
    for (key, value) in args {
        if left == 0 {
            break;
        }
        let text = match value {
            _ if CONTENT_ARGS.contains(&key.as_str()) => "…".to_string(),
            Value::String(s) => s,
            v => v.to_string(),
        };
        let text: String = text.chars().take(left).collect();
        left = left.saturating_sub(key.chars().count() + 3 + text.chars().count());
        cut.insert(key, Value::String(text));
    }
    Value::Object(cut)
}

pub(super) fn permission(stream: TcpStream, app: &AppHandle, shared: &Shared, payload: Value) -> io::Result<()> {
    let tool = payload["tool_name"].as_str().unwrap_or_default();
    // Approving a plan is left to the native UI. AskUserQuestion is answered in the
    // bubble: an allow with `updatedInput` carrying the `answers`.
    let native_only = tool == "ExitPlanMode";
    if native_only || !shared.bubbles.load(Ordering::SeqCst) {
        respond(&stream, 200, "")?;
        emit_hook(app, payload);
        return Ok(());
    }

    let id = shared.next_id.fetch_add(1, Ordering::SeqCst) + 1;
    let (tx, rx) = mpsc::channel();
    let claimed = shared.claim(&payload);
    let held = Pending {
        tx,
        session: payload["session_id"].as_str().unwrap_or_default().to_string(),
        agent: payload["agent_id"].as_str().map(str::to_string),
        tool: tool.to_string(),
        call: claimed.as_ref().map(|(call, _)| call.clone()),
    };
    let session = held.session.clone();
    shared.pending.locked().insert(id, held);
    let mut runs = SHELL_TOOLS.contains(&tool).then(|| ShellRuns::new(&session, shared, claimed.map(|(_, n)| n), id));
    app.emit("permission-request", json!({ "id": id, "payload": for_bubble(&payload) })).or_log("emit permission-request");

    let started = Instant::now();
    stream.set_nonblocking(true)?;
    // `answered`: by the user, here or in Claude Code; otherwise we gave up waiting.
    let (answer, answered) = loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(answer) => break (answer, true),
            Err(mpsc::RecvTimeoutError::Disconnected) => break (Answer::Elsewhere(None), true),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if !client_alive(&stream) {
            break (Answer::Elsewhere(None), true);
        }
        // Looked at every time, so that a run that wasn't ours isn't taken for it later.
        if runs.as_mut().is_some_and(|r| r.started(shared, id)) && shared.alone(id) {
            break (Answer::Elsewhere(ALLOWED), true);
        }
        if started.elapsed() > PERMISSION_MAX_WAIT {
            break (Answer::Elsewhere(None), false);
        }
    };
    // Still listed only when nothing here answered it: it was allowed and started, the
    // user answered in the terminal, or we gave up while Claude Code still asks.
    shared.take(id, true);
    stream.set_nonblocking(false)?;

    match answer {
        Answer::Bubble(body) => respond(&stream, 200, &body),
        Answer::Elsewhere(outcome) => {
            app.emit("permission-closed", json!({ "id": id, "answered": answered, "outcome": outcome })).or_log("emit permission-closed");
            let _ = respond(&stream, 200, "");
            Ok(())
        }
    }
}

/// The bubble's answer to held request `id`.
#[tauri::command]
pub fn resolve_permission(id: u64, body: String, state: State<AppState>) -> bool {
    state.shared.resolve(id, body)
}

/// Where transcript.rs finds the requests (`asking`, `answered`, `interrupted`).
pub(super) fn share(shared: Arc<Shared>) {
    let _ = SHARED.set(shared);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bubble_gets_no_file_contents() {
        let write = json!({
            "session_id": "s", "cwd": "C:/p", "tool_name": "Write", "transcript_path": "t.jsonl",
            "permission_mode": "default", "_entry": "cli",
            "permission_suggestions": [{ "type": "setMode", "mode": "acceptEdits" }],
            "tool_input": { "file_path": "C:/p/a.txt", "content": "secret text" }
        });
        let shown = for_bubble(&write);
        assert_eq!(shown["tool_input"], json!({ "file_path": "C:/p/a.txt" }));
        assert_eq!(shown["permission_suggestions"], write["permission_suggestions"]);
        assert_eq!(shown["_entry"], "cli");
        assert!(shown.get("transcript_path").is_none() && shown.get("permission_mode").is_none());

        let edit = json!({ "tool_name": "Edit", "tool_input": { "file_path": "a", "old_string": "x", "new_string": "y" } });
        assert_eq!(for_bubble(&edit)["tool_input"], json!({ "file_path": "a" }));
        let bash = json!({ "tool_name": "Bash", "tool_input": { "command": "ls", "description": "list" } });
        assert_eq!(for_bubble(&bash)["tool_input"], json!({ "command": "ls" }));
    }

    #[test]
    fn a_question_keeps_all_it_asks() {
        let input = json!({ "questions": [{ "question": "Which?", "options": [{ "label": "A" }] }], "title": "t" });
        let ask = json!({ "tool_name": "AskUserQuestion", "session_id": "s", "tool_input": input });
        assert_eq!(for_bubble(&ask)["tool_input"], input);
    }

    #[test]
    fn other_tools_arguments_are_cut_where_the_bubble_stops() {
        let long = "x".repeat(5000);
        let mcp = json!({ "tool_name": "mcp__x__y", "tool_input": { "path": "a.md", "text": long, "more": { "n": 1 } } });
        let shown = for_bubble(&mcp)["tool_input"].clone();
        let total: usize = shown.as_object().unwrap().iter().map(|(k, v)| k.len() + 3 + v.as_str().unwrap().chars().count()).sum();
        assert!(total > SHOWN_ARGS_CHARS && total < SHOWN_ARGS_CHARS + 50, "{total}");
        let small = json!({ "tool_name": "mcp__x__y", "tool_input": { "id": 7, "tags": ["a"] } });
        assert_eq!(for_bubble(&small)["tool_input"], json!({ "id": "7", "tags": "[\"a\"]" }));
        // What goes into a file is named, not shown.
        let write = json!({ "tool_name": "mcp__github__create_file", "tool_input": { "path": "a.md", "content": long } });
        assert_eq!(for_bubble(&write)["tool_input"], json!({ "path": "a.md", "content": "…" }));
    }

    #[test]
    fn the_argument_shown_is_the_one_pet_js_picks() {
        let notebook =
            json!({ "tool_name": "NotebookEdit", "tool_input": { "notebook_path": "a.ipynb", "new_source": "x = 1", "cell_id": "c" } });
        assert_eq!(for_bubble(&notebook)["tool_input"], json!({ "notebook_path": "a.ipynb" }));
        // An empty one is none, there as here.
        let grep = json!({ "tool_name": "Grep", "tool_input": { "command": "", "pattern": "todo", "path": "src" } });
        assert_eq!(for_bubble(&grep)["tool_input"], json!({ "pattern": "todo" }));
    }

    const S: &str = "0b5c7e4e-1d2a-4f3b-9c8d-7e6f5a4b3c2d";

    fn event(name: &str, agent: Option<&str>, call: Option<&str>, tool: &str, input: Value) -> Value {
        json!({ "hook_event_name": name, "session_id": S, "agent_id": agent, "tool_use_id": call, "tool_name": tool, "tool_input": input })
    }

    /// Holds a request as `permission` does, claiming its call; gives back how it ends.
    fn hold(shared: &Shared, id: u64, agent: Option<&str>, tool: &str, input: Value) -> (mpsc::Receiver<Answer>, Option<String>) {
        let (tx, rx) = mpsc::channel();
        let call = shared.claim(&event("PermissionRequest", agent, None, tool, input)).map(|(call, _)| call);
        let held = Pending { tx, session: S.into(), agent: agent.map(str::to_string), tool: tool.into(), call: call.clone() };
        shared.pending.locked().insert(id, held);
        (rx, call)
    }

    fn ended(rx: &mpsc::Receiver<Answer>) -> Option<Option<&'static str>> {
        match rx.try_recv() {
            Ok(Answer::Elsewhere(outcome)) => Some(outcome),
            _ => None,
        }
    }

    #[test]
    fn a_request_claims_the_earliest_call_like_it() {
        let shared = Shared::default();
        for (call, input) in [("c1", json!({ "command": "ls" })), ("c2", json!({ "command": "ls" })), ("c3", json!({ "command": "pwd" }))] {
            shared.observe(&event("PreToolUse", None, Some(call), "Bash", input));
        }
        // Identical calls in parallel ask in the order they were made.
        assert_eq!(hold(&shared, 1, None, "Bash", json!({ "command": "ls" })).1.as_deref(), Some("c1"));
        assert_eq!(hold(&shared, 2, None, "Bash", json!({ "command": "ls" })).1.as_deref(), Some("c2"));
        // A hook changed the input on the way: the only one of that tool left.
        assert_eq!(hold(&shared, 3, None, "Bash", json!({ "command": "changed" })).1.as_deref(), Some("c3"));
        // None left.
        assert_eq!(hold(&shared, 4, None, "Bash", json!({ "command": "ls" })).1, None);
    }

    #[test]
    fn a_subagent_claims_none_of_the_main_threads_calls() {
        let shared = Shared::default();
        shared.observe(&event("PreToolUse", None, Some("c1"), "Bash", json!({ "command": "ls" })));
        // The same tool and input, asked by a subagent: not that call, and not the only one of
        // its thread either.
        assert_eq!(hold(&shared, 1, Some("a1"), "Bash", json!({ "command": "ls" })).1, None);
        assert_eq!(hold(&shared, 2, Some("a1"), "Bash", json!({ "command": "changed" })).1, None);
        // Still there for the main thread.
        assert_eq!(hold(&shared, 3, None, "Bash", json!({ "command": "ls" })).1.as_deref(), Some("c1"));
    }

    #[test]
    fn a_changed_input_with_two_alike_claims_neither() {
        let shared = Shared::default();
        shared.observe(&event("PreToolUse", None, Some("c1"), "Edit", json!({ "file_path": "a" })));
        shared.observe(&event("PreToolUse", None, Some("c2"), "Edit", json!({ "file_path": "b" })));
        assert_eq!(hold(&shared, 1, None, "Edit", json!({ "file_path": "c" })).1, None);
    }

    #[test]
    fn the_call_running_lets_its_request_go_as_allowed() {
        let shared = Shared::default();
        shared.observe(&event("PreToolUse", None, Some("c1"), "Edit", json!({ "file_path": "a" })));
        shared.observe(&event("PreToolUse", None, Some("c2"), "Edit", json!({ "file_path": "b" })));
        let (first, _) = hold(&shared, 1, None, "Edit", json!({ "file_path": "a" }));
        let (second, _) = hold(&shared, 2, None, "Edit", json!({ "file_path": "b" }));
        shared.observe(&event("PostToolUse", None, Some("c1"), "Edit", json!({})));
        assert_eq!(ended(&first), Some(ALLOWED));
        assert_eq!(ended(&second), None);
        assert!(shared.pending.locked().contains_key(&2) && !shared.pending.locked().contains_key(&1));
    }

    #[test]
    fn a_threads_turn_ending_lets_go_only_of_its_own() {
        let shared = Shared::default();
        let (main, _) = hold(&shared, 1, None, "Edit", json!({}));
        let (sub, _) = hold(&shared, 2, Some("a1"), "Edit", json!({}));
        // A call of each thread that no request claims.
        shared.observe(&event("PreToolUse", None, Some("m1"), "Read", json!({ "file_path": "a" })));
        shared.observe(&event("PreToolUse", Some("a1"), Some("s1"), "Read", json!({ "file_path": "b" })));
        let calls = |shared: &Shared| shared.calls.locked().iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        // The subagent stopped: the main thread still waits, and its call is still under way.
        shared.observe(&event("SubagentStop", Some("a1"), None, "", Value::Null));
        assert_eq!(ended(&sub), Some(None));
        assert_eq!(ended(&main), None);
        assert_eq!(calls(&shared), ["m1"]);
        shared.observe(&event("Stop", None, None, "", Value::Null));
        assert_eq!(ended(&main), Some(None));
        assert!(shared.pending.locked().is_empty());
        assert!(calls(&shared).is_empty());
    }

    #[test]
    fn the_session_ending_lets_go_of_all_of_it() {
        let shared = Shared::default();
        let (main, _) = hold(&shared, 1, None, "Edit", json!({}));
        let (sub, _) = hold(&shared, 2, Some("a1"), "Edit", json!({}));
        shared.observe(&event("PreToolUse", None, Some("m1"), "Read", json!({ "file_path": "a" })));
        shared.observe(&event("PreToolUse", Some("a1"), Some("s1"), "Read", json!({ "file_path": "b" })));
        assert_eq!(shared.calls.locked().len(), 2);
        shared.observe(&event("SessionEnd", None, None, "", Value::Null));
        assert_eq!((ended(&main), ended(&sub)), (Some(None), Some(None)));
        assert!(shared.calls.locked().is_empty());
    }

    #[test]
    fn a_shell_request_let_go_keeps_another_from_being_alone() {
        let shared = Shared::default();
        shared.observe(&event("PreToolUse", None, Some("c1"), "Bash", json!({ "command": "a" })));
        shared.observe(&event("PreToolUse", None, Some("c2"), "Bash", json!({ "command": "b" })));
        // Kept: the bubble's answer goes to it.
        let _first = hold(&shared, 1, None, "Bash", json!({ "command": "a" }));
        let _second = hold(&shared, 2, None, "Bash", json!({ "command": "b" }));
        // Two held shell requests: a new output file could be either's.
        assert!(!shared.alone(1) && !shared.alone(2));
        // The first allowed in the bubble: its call may run from now on, so the second
        // still isn't alone until that call ends.
        assert!(shared.resolve(1, String::new()));
        assert!(!shared.alone(2));
        shared.observe(&event("PostToolUse", None, Some("c1"), "Bash", json!({})));
        assert!(shared.alone(2));
        // Answering it again does nothing.
        assert!(!shared.resolve(1, String::new()));
    }

    #[test]
    fn a_denied_request_is_not_kept_as_running() {
        let shared = Shared::default();
        shared.observe(&event("PreToolUse", None, Some("c1"), "Bash", json!({ "command": "a" })));
        shared.observe(&event("PreToolUse", None, Some("c2"), "Bash", json!({ "command": "b" })));
        // Kept: the bubble's answer goes to it.
        let _first = hold(&shared, 1, None, "Bash", json!({ "command": "a" }));
        let _second = hold(&shared, 2, None, "Bash", json!({ "command": "b" }));
        let deny = json!({ "hookSpecificOutput": { "decision": { "behavior": "deny" } } }).to_string();
        assert!(shared.resolve(1, deny));
        assert!(shared.alone(2));
    }

    #[test]
    fn a_session_id_is_a_uuid() {
        assert!(is_session_id(S));
        assert!(!is_session_id("default"));
        assert!(!is_session_id("..\\..\\windows\\system32\\x-xxxx-xxxx-xxxx-xxxxxxxxxxxx"));
        assert!(!is_session_id(&S.replace('-', "_")));
    }
}
