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

mod http;
pub mod permissions;

pub use permissions::{answered, asking, interrupted, Shared, ALLOWED, DENIED};

use crate::log::OrLog;
use http::{read_request, respond, Place, HEAD_WITHIN, MAX_WAITING, WAITING};
use serde_json::{json, Value};
use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

pub const PORT: u16 = 23490;

pub fn bind() -> io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", PORT))
}

/// Whether what holds the port answers `/clawd-pet/ping` as a pet does.
pub fn pet_answers() -> bool {
    use std::io::{Read, Write};
    use std::time::Duration;
    let Ok(mut s) = TcpStream::connect_timeout(&(std::net::Ipv4Addr::LOCALHOST, PORT).into(), Duration::from_millis(500)) else {
        return false;
    };
    s.set_read_timeout(Some(Duration::from_millis(1000))).ok();
    let asked = s.write_all(format!("GET /clawd-pet/ping HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nConnection: close\r\n\r\n").as_bytes());
    let mut got = String::new();
    asked.is_ok() && s.take(4096).read_to_string(&mut got).is_ok() && got.contains("clawd-pet")
}

pub fn serve(listener: TcpListener, app: AppHandle, shared: Arc<Shared>) {
    permissions::share(shared.clone());
    std::thread::spawn(move || {
        // In a row: accepting may fail for a moment (the system short of something), not for
        // good. Said in the log once a run of them, and a breath taken before the next, so
        // that a run of them doesn't keep a core busy.
        let mut failing = 0u32;
        for stream in listener.incoming() {
            let stream = match stream {
                Ok(stream) => {
                    failing = 0;
                    stream
                }
                Err(e) => {
                    if failing == 0 {
                        crate::log::error(format_args!("take a connection from Claude Code: {e}"));
                    }
                    failing = failing.saturating_add(1);
                    std::thread::sleep(std::time::Duration::from_millis(u64::from(failing.min(50)) * 20));
                    continue;
                }
            };
            let Ok(waiting) = WAITING.take(&stream, MAX_WAITING) else { continue };
            let app = app.clone();
            let shared = shared.clone();
            std::thread::spawn(move || {
                let _ = handle(stream, waiting, &app, &shared);
            });
        }
    });
}

fn handle(stream: TcpStream, waiting: Place, app: &AppHandle, shared: &Shared) -> io::Result<()> {
    let (req, _open) = match read_request(&stream, waiting, HEAD_WITHIN)? {
        Ok(got) => got,
        Err(code) => return respond(&stream, code, ""),
    };
    let entry = req.headers.get("x-clawd-entry").cloned().unwrap_or_default();
    let parsed = || serde_json::from_slice::<Value>(&req.body).ok().filter(Value::is_object);
    let body = || {
        let mut v = parsed()?;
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
            // The relay doesn't wait for the answer. Only `rate_limits` is read of it, so its
            // transcript isn't looked at (nor logged about).
            if let Some(v) = parsed() {
                crate::quota::reported(&v);
            }
            respond(&stream, 200, "")
        }
        ("POST", "/clawd-pet/permission") => match body() {
            Some(v) => permissions::permission(stream, app, shared, enrich(v, &entry)),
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
