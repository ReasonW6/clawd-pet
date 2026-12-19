//! Minimal local HTTP server that receives Claude Code HTTP hooks.
//!
//! - `POST /clawd-pet/event`      state events, answered immediately
//! - `POST /clawd-pet/permission` PermissionRequest; the connection is held until
//!   the user answers in the bubble, or answers in Claude Code itself instead. The
//!   terminal closes the connection then; the Desktop app leaves the hook running, so
//!   there it shows in what follows (see `Shared::observe`, `answered` and `ShellRuns`).
//! - `POST /clawd-pet/status`     the status line relay passing on Claude Code's status
//!   line input, for the plan usage it carries (quota.rs)
//!
//! Hand-rolled on std so we can watch the socket for that disconnect.
//!
//! Anything on the machine can connect, so a request only gets in with the Host the
//! hooks send, without an Origin (a web page's request has one), and, but for
//! `GET /clawd-pet/ping`, with the token (token.rs); that is looked at before the body
//! is read. The ping has no body and reads none.
//!
//! Connections are capped twice. Until its head is read, a connection holds one of
//! `MAX_WAITING` places and has `HEAD_WITHIN` for the whole head, however slowly it
//! trickles in; when all are taken, the oldest waiting one is shut to make room. The
//! hooks send their head at once and are gone again in a moment, so a program that
//! opens many and sends nothing loses its places to the next connection rather than
//! keeping the hooks out. Once let in with the token, a request holds one of
//! `MAX_CONNECTIONS` while its body is read and it is served; nothing without the token
//! gets one.

use crate::lock::Locked;
use crate::log::OrLog;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const PORT: u16 = 23490;
/// The Host header the hooks and the relay send.
const HOST: &str = "127.0.0.1:23490";
const MAX_BODY: usize = 16 * 1024 * 1024;
/// The request line and headers together; and each line of a chunked body's framing.
const MAX_HEAD: usize = 64 * 1024;
const MAX_CHUNK_LINE: usize = 1024;
/// Requests let in and served at once. A permission request holds one for as long as it
/// is asked, so this is many more than Claude Code ever has open.
const MAX_CONNECTIONS: usize = 32;
/// Connections whose head is still being read; past it, the oldest is shut.
const MAX_WAITING: usize = 32;
/// For the request line and headers, all of them: Claude Code sends them at once.
const HEAD_WITHIN: Duration = Duration::from_secs(5);
/// For the body, once let in. 16 MiB from the same machine takes well under a second.
const BODY_WITHIN: Duration = Duration::from_secs(30);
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
    fn observe(&self, e: &Value) {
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

pub fn bind() -> io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", PORT))
}

pub fn serve(listener: TcpListener, app: AppHandle, shared: Arc<Shared>) {
    let _ = SHARED.set(shared.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let Ok(waiting) = WAITING.take(&stream, MAX_WAITING) else { continue };
            let app = app.clone();
            let shared = shared.clone();
            std::thread::spawn(move || {
                let _ = handle(stream, waiting, &app, &shared);
            });
        }
    });
}

static WAITING: Waiting = Waiting { next: AtomicU64::new(0), list: Mutex::new(VecDeque::new()) };
static OPEN: AtomicUsize = AtomicUsize::new(0);

/// The connections whose head is still being read, oldest first.
struct Waiting {
    next: AtomicU64,
    list: Mutex<VecDeque<(u64, TcpStream)>>,
}

impl Waiting {
    /// A place for `stream` while its head is read. When all `max` are taken, the
    /// oldest is shut and its place goes to this one: its read ends at once, and its
    /// thread gives up.
    fn take(&'static self, stream: &TcpStream, max: usize) -> io::Result<Place> {
        let mine = stream.try_clone()?;
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut list = self.list.locked();
        while list.len() >= max {
            let Some((_, oldest)) = list.pop_front() else { break };
            let _ = oldest.shutdown(Shutdown::Both);
        }
        list.push_back((id, mine));
        Ok(Place { waiting: self, id })
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.list.locked().len()
    }
}

/// A connection's place among those waiting, given back when dropped (unless it was
/// shut to make room, which gave it back already).
struct Place {
    waiting: &'static Waiting,
    id: u64,
}

impl Drop for Place {
    fn drop(&mut self) {
        self.waiting.list.locked().retain(|(id, _)| *id != self.id);
    }
}

/// One of the connections served at once, given back when dropped.
struct Slot(&'static AtomicUsize);

impl Slot {
    fn take(open: &'static AtomicUsize, max: usize) -> Option<Slot> {
        // A plain loop: fetch_update is deprecated in newer Rust, and try_update is newer
        // than the crate's rust-version.
        let mut n = open.load(Ordering::SeqCst);
        loop {
            if n >= max {
                return None;
            }
            match open.compare_exchange_weak(n, n + 1, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return Some(Slot(open)),
                Err(now) => n = now,
            }
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Reads from the stream until `until`, however the bytes come: a read timeout alone
/// is per read, and one byte every few seconds would never set it off.
struct Timed<'a> {
    stream: &'a TcpStream,
    until: Instant,
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::Error::new(ErrorKind::TimedOut, "request took too long"));
        }
        self.stream.set_read_timeout(Some(left))?;
        let mut s = self.stream;
        s.read(buf)
    }
}

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, msg.to_string())
}

/// Reads a line of at most `left` bytes, taking what it read off `left`.
fn read_line_within(r: &mut impl BufRead, line: &mut String, left: &mut usize) -> io::Result<usize> {
    line.clear();
    let n = r.by_ref().take(*left as u64 + 1).read_line(line)?;
    if n > *left {
        return Err(bad("line too long"));
    }
    *left -= n;
    Ok(n)
}

/// The request line and headers, header names in lower case.
fn read_head(r: &mut impl BufRead) -> io::Result<(String, String, HashMap<String, String>)> {
    let mut left = MAX_HEAD;
    let mut line = String::new();
    read_line_within(r, &mut line, &mut left)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();

    let mut headers = HashMap::new();
    loop {
        if read_line_within(r, &mut line, &mut left)? == 0 || line.trim_end().is_empty() {
            break;
        }
        if let Some((k, v)) = line.trim_end().split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Ok((method, path, headers))
}

fn read_body(r: &mut impl BufRead, headers: &HashMap<String, String>) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut line = String::new();
    if let Some(len) = headers.get("content-length").and_then(|v| v.parse::<usize>().ok()) {
        if len > MAX_BODY {
            return Err(bad("body too large"));
        }
        body.resize(len, 0);
        r.read_exact(&mut body)?;
    } else if headers.get("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        loop {
            let mut left = MAX_CHUNK_LINE;
            read_line_within(r, &mut line, &mut left)?;
            let size_hex = line.trim().split(';').next().unwrap_or("0");
            let size = usize::from_str_radix(size_hex, 16).map_err(|_| bad("bad chunk"))?;
            if size == 0 {
                // Skip optional trailers.
                let mut left = MAX_HEAD;
                while read_line_within(r, &mut line, &mut left)? != 0 && !line.trim_end().is_empty() {}
                break;
            }
            let end = body.len().checked_add(size).filter(|&n| n <= MAX_BODY).ok_or_else(|| bad("body too large"))?;
            let start = body.len();
            body.resize(end, 0);
            r.read_exact(&mut body[start..])?;
            let mut left = MAX_CHUNK_LINE;
            read_line_within(r, &mut line, &mut left)?; // CRLF after chunk
        }
    }
    Ok(body)
}

/// The ping: tells nothing, changes nothing, and so is the one request let in without
/// the token.
fn is_ping(method: &str, path: &str) -> bool {
    method == "GET" && path == "/clawd-pet/ping"
}

/// Whether a request with this head may in, or the status to turn it away with.
fn admit(method: &str, path: &str, headers: &HashMap<String, String>, token_ok: impl Fn(Option<&str>) -> bool) -> Result<(), u16> {
    // A page that got the browser to resolve some name to 127.0.0.1 sends that name.
    if !headers.get("host").is_some_and(|h| h.eq_ignore_ascii_case(HOST)) {
        return Err(403);
    }
    // Claude Code sends none; a browser always does with a POST from a page.
    if headers.contains_key("origin") {
        return Err(403);
    }
    if is_ping(method, path) {
        // It reads no body, so none may come with it.
        let has_body = headers.get("content-length").is_some_and(|v| v.trim() != "0") || headers.contains_key("transfer-encoding");
        return if has_body { Err(400) } else { Ok(()) };
    }
    if !token_ok(headers.get(&crate::token::HEADER.to_ascii_lowercase()).map(String::as_str)) {
        return Err(401);
    }
    Ok(())
}

/// The request and the place it now holds among `MAX_CONNECTIONS` (none for the ping,
/// answered at once), or the status to turn it away with. `waiting` is given back once
/// the head is read.
fn read_request(stream: &TcpStream, waiting: Place, head_within: Duration) -> io::Result<Result<(Request, Option<Slot>), u16>> {
    let mut r = BufReader::new(Timed { stream, until: Instant::now() + head_within });
    let head = read_head(&mut r);
    drop(waiting);
    let (method, path, headers) = head?;
    if let Err(code) = admit(&method, &path, &headers, crate::token::admits) {
        return Ok(Err(code));
    }
    if is_ping(&method, &path) {
        return Ok(Ok((Request { method, path, headers, body: Vec::new() }, None)));
    }
    let Some(open) = Slot::take(&OPEN, MAX_CONNECTIONS) else { return Ok(Err(503)) };
    r.get_mut().until = Instant::now() + BODY_WITHIN;
    let body = read_body(&mut r, &headers)?;
    Ok(Ok((Request { method, path, headers, body }, Some(open))))
}

fn respond(stream: &TcpStream, code: u16, body: &str) -> io::Result<()> {
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let mut w = stream;
    write!(
        w,
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    w.flush()
}

fn handle(stream: TcpStream, waiting: Place, app: &AppHandle, shared: &Shared) -> io::Result<()> {
    let (req, _open) = match read_request(&stream, waiting, HEAD_WITHIN)? {
        Ok(got) => got,
        Err(code) => return respond(&stream, code, ""),
    };
    let entry = req.headers.get("x-clawd-entry").cloned().unwrap_or_default();
    let body = || {
        let mut v = serde_json::from_slice::<Value>(&req.body).ok().filter(Value::is_object)?;
        // The transcript is read and watched: only one where Claude Code keeps them.
        if let Some(p) = v["transcript_path"].as_str().filter(|p| !crate::transcript::allowed(std::path::Path::new(p))) {
            // Said once: if Claude Code's CLAUDE_CONFIG_DIR isn't the one the pet sees,
            // interrupts and reply lines would otherwise quietly stop working.
            static TOLD: AtomicBool = AtomicBool::new(false);
            if !TOLD.swap(true, Ordering::Relaxed) {
                crate::log::error(format_args!(
                    "ignoring a transcript outside {}: {p}",
                    crate::hooks::claude_dir().join("projects").display()
                ));
            }
            v.as_object_mut()?.remove("transcript_path");
        }
        Some(v)
    };

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/clawd-pet/ping") => respond(&stream, 200, r#"{"app":"clawd-pet"}"#),
        ("POST", "/clawd-pet/event") => {
            let v = body();
            if let Some(v) = &v {
                // First: at a turn's end the transcript is read one last time, and how
                // the requests it answers were answered beats the turn's end letting
                // go of them all.
                crate::transcript::on_hook(v);
                shared.observe(v);
            }
            respond(&stream, 200, "")?;
            if let Some(v) = v.map(|v| enrich(v, &entry)) {
                if v["hook_event_name"] == "SessionEnd" {
                    crate::desktop_sessions::forget(v["session_id"].as_str().unwrap_or_default());
                }
                emit_hook(app, v);
            }
            Ok(())
        }
        ("POST", "/clawd-pet/status") => {
            // The relay doesn't wait for the answer.
            if let Some(v) = body() {
                crate::quota::reported(&v);
            }
            respond(&stream, 200, "")
        }
        ("POST", "/clawd-pet/permission") => match body() {
            Some(v) => permission(stream, app, shared, enrich(v, &entry)),
            None => respond(&stream, 200, ""),
        },
        _ => respond(&stream, 404, ""),
    }
}

/// Adds what the pet wants to know besides the hook's own fields.
fn enrich(mut v: Value, entry: &str) -> Value {
    let title = crate::transcript::title(&v);
    let parent = match entry {
        "claude-desktop" => v["session_id"].as_str().and_then(crate::desktop_sessions::parent),
        _ => None,
    };
    let Some(o) = v.as_object_mut() else { return v };
    o.remove("tool_response"); // can be huge and the pet doesn't need it
    o.insert("_entry".into(), Value::String(entry.to_string()));
    if let Some(t) = title {
        o.insert("_title".into(), Value::String(t));
    }
    if let Some(p) = parent {
        o.insert("_parent".into(), Value::String(p.id));
        if let Some(t) = p.title {
            o.insert("_parent_title".into(), Value::String(t));
        }
        if let Some(cwd) = p.cwd {
            o.insert("_parent_cwd".into(), Value::String(cwd));
        }
    }
    v
}

/// What sessions.js reads from a hook event, besides the `_` fields added here and the
/// command in `tool_input`.
const EVENT_FIELDS: &[&str] = &[
    "hook_event_name",
    "session_id",
    "cwd",
    "tool_name",
    "source",
    "reason",
    "trigger",
    "notification_type",
    "error_type",
    "error",
    "is_interrupt",
    "action",
    "agent_id",
];

/// Passes a state event on to the pet, without the prompts, file contents and replies
/// that come with it: those can be large, and the page would have to parse them.
fn emit_hook(app: &AppHandle, mut payload: Value) {
    if let Some(o) = payload.as_object_mut() {
        let command = o.get_mut("tool_input").and_then(|input| input.get_mut("command")).map(Value::take);
        o.retain(|key, _| key.starts_with('_') || EVENT_FIELDS.contains(&key.as_str()));
        if let Some(command) = command {
            o.insert("tool_input".into(), json!({ "command": command }));
        }
    }
    app.emit("hook-event", payload).or_log("emit hook-event");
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

fn permission(stream: TcpStream, app: &AppHandle, shared: &Shared, payload: Value) -> io::Result<()> {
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

/// Claude Code closes the connection once the user answers natively.
fn client_alive(stream: &TcpStream) -> bool {
    let mut b = [0u8; 1];
    match stream.peek(&mut b) {
        Ok(0) => false,
        Ok(_) => true,
        Err(e) => e.kind() == ErrorKind::WouldBlock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn head(text: &str) -> HashMap<String, String> {
        read_head(&mut Cursor::new(text.as_bytes())).unwrap().2
    }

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

    #[test]
    fn host_header_matches_the_port() {
        assert_eq!(HOST, format!("127.0.0.1:{PORT}"));
        assert_eq!(crate::token::HEADER.to_ascii_lowercase(), "x-clawd-token");
    }

    #[test]
    fn lets_in_only_the_hooks_requests() {
        let yes = |t: Option<&str>| t == Some("good");
        let ok = head("POST /clawd-pet/event HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nX-Clawd-Token: good\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &ok, yes), Ok(()));
        let no_token = head("POST /clawd-pet/event HTTP/1.1\r\nHost: 127.0.0.1:23490\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &no_token, yes), Err(401));
        let wrong = head("POST /clawd-pet/event HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nX-Clawd-Token: bad\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &wrong, yes), Err(401));
        let page =
            head("POST /clawd-pet/event HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nOrigin: https://example.com\r\nX-Clawd-Token: good\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &page, yes), Err(403));
        let rebound = head("POST /clawd-pet/event HTTP/1.1\r\nHost: evil.example:23490\r\nX-Clawd-Token: good\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &rebound, yes), Err(403));
        let no_host = head("POST /clawd-pet/event HTTP/1.1\r\nX-Clawd-Token: good\r\n\r\n");
        assert_eq!(admit("POST", "/clawd-pet/event", &no_host, yes), Err(403));
        // The ping needs no token, but the same Host and no Origin.
        let ping = head("GET /clawd-pet/ping HTTP/1.1\r\nHost: 127.0.0.1:23490\r\n\r\n");
        assert_eq!(admit("GET", "/clawd-pet/ping", &ping, yes), Ok(()));
        let page_ping = head("GET /clawd-pet/ping HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nOrigin: null\r\n\r\n");
        assert_eq!(admit("GET", "/clawd-pet/ping", &page_ping, yes), Err(403));
        // Any other GET needs the token like the rest.
        assert_eq!(admit("GET", "/clawd-pet/event", &ping, yes), Err(401));
        assert_eq!(admit("GET", "/", &ping, yes), Err(401));
        // The ping reads no body, so one that says it has a body is turned away.
        let sized = head("GET /clawd-pet/ping HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nContent-Length: 16777216\r\n\r\n");
        assert_eq!(admit("GET", "/clawd-pet/ping", &sized, yes), Err(400));
        let chunked = head("GET /clawd-pet/ping HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nTransfer-Encoding: chunked\r\n\r\n");
        assert_eq!(admit("GET", "/clawd-pet/ping", &chunked, yes), Err(400));
        let empty = head("GET /clawd-pet/ping HTTP/1.1\r\nHost: 127.0.0.1:23490\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(admit("GET", "/clawd-pet/ping", &empty, yes), Ok(()));
    }

    #[test]
    fn reads_chunked_and_sized_bodies() {
        let h = head("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n");
        let body = read_body(&mut Cursor::new(&b"3\r\nabc\r\n2;x=1\r\nde\r\n0\r\nTrailer: 1\r\n\r\n"[..]), &h).unwrap();
        assert_eq!(body, b"abcde");
        let h = head("POST / HTTP/1.1\r\nContent-Length: 4\r\n\r\n");
        assert_eq!(read_body(&mut Cursor::new(&b"wxyz"[..]), &h).unwrap(), b"wxyz");
    }

    #[test]
    fn a_huge_chunk_size_is_turned_down_not_overflowed() {
        let h = head("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n");
        let err = read_body(&mut Cursor::new(&b"1\r\nA\r\nffffffffffffffff\r\nB\r\n0\r\n\r\n"[..]), &h).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        let too_big = format!("{:x}\r\n", MAX_BODY + 1);
        assert!(read_body(&mut Cursor::new(too_big.as_bytes()), &h).is_err());
        let h = head(&format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1));
        assert!(read_body(&mut Cursor::new(&b""[..]), &h).is_err());
    }

    #[test]
    fn endless_lines_are_cut_off() {
        let long = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(MAX_HEAD));
        assert!(read_head(&mut Cursor::new(long.as_bytes())).is_err());
        let h = head("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n");
        let framing = format!("1;{}\r\nA\r\n0\r\n\r\n", "x".repeat(MAX_CHUNK_LINE));
        assert!(read_body(&mut Cursor::new(framing.as_bytes()), &h).is_err());
    }

    #[test]
    fn connections_beyond_the_limit_are_turned_away() {
        static OPEN: AtomicUsize = AtomicUsize::new(0);
        let a = Slot::take(&OPEN, 2).unwrap();
        let _b = Slot::take(&OPEN, 2).unwrap();
        assert!(Slot::take(&OPEN, 2).is_none());
        drop(a);
        assert!(Slot::take(&OPEN, 2).is_some());
        assert_eq!(OPEN.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn when_all_waiting_places_are_taken_the_oldest_is_shut() {
        static PLACES: Waiting = Waiting { next: AtomicU64::new(0), list: Mutex::new(VecDeque::new()) };
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let clients: Vec<TcpStream> = (0..3).map(|_| TcpStream::connect(addr).unwrap()).collect();
        let mut served: Vec<TcpStream> = (0..3).map(|_| listener.accept().unwrap().0).collect();
        let first = PLACES.take(&served[0], 2).unwrap();
        let second = PLACES.take(&served[1], 2).unwrap();
        let third = PLACES.take(&served[2], 2).unwrap();
        assert_eq!(PLACES.len(), 2);
        // The oldest one's read ends at once instead of waiting for bytes that never come.
        served[0].set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let started = Instant::now();
        let mut buf = [0u8; 8];
        assert!(matches!(served[0].read(&mut buf), Ok(0) | Err(_)));
        assert!(started.elapsed() < Duration::from_secs(2));
        // The other two are still open.
        served[1].set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        assert!(served[1].read(&mut buf).is_err());
        drop(first);
        assert_eq!(PLACES.len(), 2);
        drop((second, third));
        assert_eq!(PLACES.len(), 0);
        drop(clients);
    }

    #[test]
    fn a_head_that_trickles_in_is_cut_off_and_gives_its_place_back() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let client = std::thread::spawn(move || {
            let mut c = TcpStream::connect(addr).unwrap();
            // A byte every 100 ms: each read is quick, the head never ends.
            for b in b"GET /clawd-pet/ping HTTP/1.1\r\nX: aaaaaaaaaaaaaaaaaaaaaaaa".iter() {
                if c.write_all(&[*b]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let (stream, _) = listener.accept().unwrap();
        let before = WAITING.len();
        let waiting = WAITING.take(&stream, usize::MAX).unwrap();
        let started = Instant::now();
        let err = read_request(&stream, waiting, Duration::from_millis(500)).err().expect("should time out");
        assert!(matches!(err.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock), "{err:?}");
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(WAITING.len(), before);
        drop(stream);
        client.join().unwrap();
    }
}
