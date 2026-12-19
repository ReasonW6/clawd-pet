//! How much of the user's Claude plan is used up: the 5-hour window and the weekly one.
//! Two sources, either may be missing; the page puts them together (`quotaWindow` in ui/quota.js).
//!
//! - The desktop app samples the usage every 5 to 15 minutes while it runs, into
//!   `plan-usage-history.json` in its data folder: percentages only, no reset times, which
//!   are worked out from when they fell (`five_resets`, `week_resets`), roughly, and only
//!   where that can be told. That format is the app's own business, so anything unexpected
//!   just means no numbers. The file is watched, not polled.
//! - Claude Code in a terminal pipes `rate_limits` (percentage and reset time) to its
//!   status line command. With the relay installed (`install`), that command passes its
//!   input on to `/clawd-pet/status` and then runs the status line that was there
//!   before. The desktop app and the IDE extensions run Claude Code without a terminal
//!   UI, so they never run a status line.

use crate::hooks;
use crate::lock::Locked;
use crate::log::OrLog;
use crate::server::PORT;
use notify::event::ModifyKind;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

const DESKTOP_FILE: &str = "plan-usage-history.json";
/// Where the terminal's last numbers are kept, so its reset times outlive a restart.
const CLI_FILE: &str = "quota.json";
/// The relay script, and the status line it took the place of, in the pet's folder.
const RELAY: &str = "statusline.sh";
const ORIGINAL: &str = "statusline-original.json";
/// The same numbers again are written only once they are this much newer than the ones
/// written (ms): a restart would otherwise take numbers just confirmed for stale ones.
const RESAVE_MS: i64 = 10 * 60 * 1000;

/// One window from the terminal: percentage used, and when it starts over (epoch s).
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Window {
    pub pct: f64,
    pub resets: Option<i64>,
}

/// What the terminal said last, and when (epoch ms).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Cli {
    pub t: i64,
    pub five: Option<Window>,
    pub week: Option<Window>,
}

/// The desktop app's last sample (epoch ms; percentages), and about when each window
/// starts over, where the samples before it tell.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Desktop {
    pub t: i64,
    pub five: Option<f64>,
    pub week: Option<f64>,
    pub five_resets: Option<i64>,
    pub week_resets: Option<i64>,
}

#[derive(Clone, Default, Serialize)]
pub struct Quota {
    pub desktop: Option<Desktop>,
    pub cli: Option<Cli>,
    /// When the terminal's numbers in quota.json are from.
    #[serde(skip)]
    saved_t: i64,
}

struct State {
    app: AppHandle,
    dir: PathBuf,
    quota: Mutex<Quota>,
    watcher: Mutex<Option<RecommendedWatcher>>,
    /// The folders watched: the desktop app's data folders, and where a new one would show.
    watched: Mutex<HashSet<PathBuf>>,
}

static STATE: OnceLock<State> = OnceLock::new();

/// Loads what is known and starts watching the desktop app's file. `dir` is the pet's
/// own folder (`~/.clawd-pet`).
pub fn init(app: AppHandle, dir: PathBuf) {
    let cli: Option<Cli> = crate::store::load(&dir.join(CLI_FILE));
    let saved_t = cli.as_ref().map_or(0, |c| c.t);
    let quota = Quota { desktop: read_desktop(), cli, saved_t };
    let watcher = notify::recommended_watcher(|res: notify::Result<notify::Event>| {
        let Ok(e) = res else { return };
        if e.paths.iter().any(|p| p.file_name().is_some_and(|n| n == DESKTOP_FILE)) {
            on_desktop();
        } else if appeared(&e.kind) && e.paths.iter().any(|p| is_new_folder(p)) {
            // A data folder showed up (the app installed, or run the first time since the
            // pet started): watched from now on. Not from the watcher's own thread, and
            // not by asking `watched` here: `rewatch` holds it while it waits on that thread.
            // Only made or renamed into place: a folder that is there already reports a
            // change for every file its app writes into it.
            std::thread::spawn(|| {
                rewatch();
                on_desktop();
            });
        }
    })
    .ok();
    let state = State { app, dir, quota: Mutex::new(quota), watcher: Mutex::new(watcher), watched: Mutex::default() };
    if STATE.set(state).is_ok() {
        rewatch();
    }
}

/// `%LOCALAPPDATA%\Claude-Data` (the Store build's data folders are in there) and
/// `%APPDATA%`, where the other build's `Claude` folder is.
fn parents() -> (Option<PathBuf>, Option<PathBuf>) {
    let local = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Claude-Data"));
    (local, std::env::var_os("APPDATA").map(PathBuf::from))
}

/// What to watch now (not recursively): each data folder there is, and where a new one
/// would appear. Before `Claude-Data` itself is there, LocalAppData, for it to appear in.
fn watch_list() -> HashSet<PathBuf> {
    let mut list: HashSet<PathBuf> = desktop_roots().into_iter().filter(|r| r.is_dir()).collect();
    let (data, roaming) = parents();
    if let Some(data) = data {
        match data.parent() {
            Some(local) if !data.is_dir() => list.insert(local.to_path_buf()),
            _ => list.insert(data),
        };
    }
    list.extend(roaming);
    list
}

/// Something made or renamed into place.
fn appeared(kind: &EventKind) -> bool {
    matches!(kind, EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_)))
}

/// Whether `p` is a folder the desktop app's data may go in: `Claude-Data`, one in
/// there, or `%APPDATA%\Claude`.
fn is_new_folder(p: &Path) -> bool {
    let (data, roaming) = parents();
    let data = data.as_deref();
    (Some(p) == data || p.parent() == data || roaming.is_some_and(|r| p == r.join("Claude"))) && p.is_dir()
}

/// Watches what `watch_list` says, and no longer what it doesn't.
fn rewatch() {
    let Some(st) = STATE.get() else { return };
    let mut watcher = st.watcher.locked();
    let Some(w) = watcher.as_mut() else { return };
    let mut watched = st.watched.locked();
    let want = watch_list();
    for gone in watched.difference(&want) {
        let _ = w.unwatch(gone);
    }
    let mut now = HashSet::new();
    for p in want {
        if watched.contains(&p) || w.watch(&p, RecursiveMode::NonRecursive).is_ok() {
            now.insert(p);
        }
    }
    *watched = now;
}

pub fn get() -> Quota {
    STATE.get().map(|s| s.quota.locked().clone()).unwrap_or_default()
}

fn on_desktop() {
    let Some(st) = STATE.get() else { return };
    let desktop = read_desktop();
    let mut q = st.quota.locked();
    if desktop.is_none() || q.desktop == desktop {
        return;
    }
    q.desktop = desktop;
    st.app.emit_to("main", "quota", &*q).or_log("emit quota");
}

/// The status line's input, passed on by the relay. Only `rate_limits` is looked at.
pub fn reported(input: &Value) {
    let Some(st) = STATE.get() else { return };
    let Some(cli) = from_status(input, now_ms()) else { return };
    let mut q = st.quota.locked();
    // The same numbers again (the status line runs after every message) are written only
    // now and then, for when they were last confirmed to outlive a restart.
    let same = q.cli.as_ref().is_some_and(|old| old.five == cli.five && old.week == cli.week);
    if (!same || cli.t - q.saved_t >= RESAVE_MS) && save(&st.dir.join(CLI_FILE), &cli) {
        q.saved_t = cli.t;
    }
    q.cli = Some(cli);
    st.app.emit_to("main", "quota", &*q).or_log("emit quota");
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Writes `cli` to `path` whole or not at all; gives back whether it went through.
fn save(path: &Path, cli: &Cli) -> bool {
    let Ok(s) = serde_json::to_string(cli) else { return false };
    crate::store::write(path, &s).is_ok()
}

/// `rate_limits` from Claude Code's status line input. None when it has none (before the
/// session's first reply, or not on a Pro / Max plan): what is known stays.
fn from_status(v: &Value, t: i64) -> Option<Cli> {
    let limits = v.get("rate_limits")?;
    let window = |key: &str| {
        let w = limits.get(key)?;
        let pct = w.get("used_percentage")?.as_f64()?.clamp(0.0, 100.0);
        let resets = w.get("resets_at").and_then(Value::as_f64).map(|s| s as i64);
        Some(Window { pct, resets })
    };
    let (five, week) = (window("five_hour"), window("seven_day"));
    (five.is_some() || week.is_some()).then_some(Cli { t, five, week })
}

/// The desktop app's data folder: `Claude-Data\<package>` under LocalAppData for the
/// Store build, `%APPDATA%\Claude` otherwise (as in desktop_sessions.rs).
fn desktop_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        if let Ok(entries) = std::fs::read_dir(PathBuf::from(local).join("Claude-Data")) {
            roots.extend(entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
        }
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(roaming).join("Claude"));
    }
    roots
}

/// The newest sample of any install.
fn read_desktop() -> Option<Desktop> {
    desktop_roots()
        .iter()
        .filter_map(|r| std::fs::read_to_string(r.join(DESKTOP_FILE)).ok())
        .filter_map(|s| last_sample(&s))
        .max_by_key(|d| d.t)
}

/// `{"version":2,"samples":[{"t":<ms>,"org":..,"u":{"fh":<5-hour %>,"sd":<weekly %>,..}}]}`
fn last_sample(text: &str) -> Option<Desktop> {
    let v: Value = serde_json::from_str(text).ok()?;
    let samples = v.get("samples")?.as_array()?;
    let read = |s: &Value| -> Option<Reading> {
        let t = s.get("t")?.as_f64()? as i64;
        let pct = |k: &str| s.get("u")?.get(k)?.as_f64().map(|p| p.clamp(0.0, 100.0));
        let (five, week) = (pct("fh"), pct("sd"));
        (five.is_some() || week.is_some()).then_some((t, five, week))
    };
    let (last, (t, five, week)) = samples.iter().rev().find_map(|s| read(s).map(|r| (s, r)))?;
    // Of this plan only: another organization's numbers say nothing about its windows.
    let mut mine: Vec<Reading> = samples.iter().filter(|s| s.get("org") == last.get("org")).filter_map(read).filter(|s| s.0 <= t).collect();
    // In the order they were taken, even where the clock was put back in between.
    mine.sort_by_key(|s| s.0);
    let fives: Vec<_> = mine.iter().filter_map(|s| Some((s.0, s.1?))).collect();
    let weeks: Vec<_> = mine.iter().filter_map(|s| Some((s.0, s.2?))).collect();
    Some(Desktop { t, five, week, five_resets: five_resets(&fives, &weeks, t), week_resets: week_resets(&weeks, t) })
}

/// One of the desktop app's samples: when (epoch ms), and both percentages.
type Reading = (i64, Option<f64>, Option<f64>);

const MINUTE: i64 = 60 * 1000;
const HOUR: i64 = 60 * MINUTE;
const WEEK: i64 = 7 * 24 * HOUR;

/// Between which samples `(t, pct)` the window started over: after the first time and no
/// later than the second. Its percentage fell by half at least, and by a few points: by less,
/// it was put right, or was hardly used to start with (2% to 1%).
fn falls(samples: &[(i64, f64)]) -> Vec<(i64, i64)> {
    /// The least it falls by (percentage points).
    const LEAST: f64 = 3.0;
    samples.windows(2).filter(|w| w[1].1 <= w[0].1 / 2.0 && w[0].1 - w[1].1 >= LEAST).map(|w| (w[0].0, w[1].0)).collect()
}

/// About when the 5-hour window starts over, seen from `now`. It runs from the first message
/// after the last one ended, which can only be told where that came soon after the end: later
/// on, a message too small to show as 1% may have started it at any time.
fn five_resets(fives: &[(i64, f64)], weeks: &[(i64, f64)], now: i64) -> Option<i64> {
    /// The longest from the last sample of the old window to the first use in the new one.
    const SOON: i64 = 40 * MINUTE;
    // Both windows at once: the usage was reset for everybody, the windows going on as before. So
    // it goes by the last time it started over by itself.
    let everybody = falls(weeks);
    let (before, after) = falls(fives).into_iter().rfind(|&(before, after)| !everybody.iter().any(|&(a, b)| a < after && b > before))?;
    let used = fives.iter().find(|&&(t, pct)| t >= after && pct > 0.0)?.0;
    (used - before <= SOON).then(|| middle(before, used) + 5 * HOUR).filter(|&t| t > now)
}

/// About when the weekly window starts over, seen from `now`: a whole number of weeks after the
/// times it did before. At least two of those must agree, as the usage is also reset in between
/// at times, which changes nothing about when the window is due.
fn week_resets(weeks: &[(i64, f64)], now: i64) -> Option<i64> {
    /// Samples further apart than this (the app was closed) say too little about when.
    const APART: i64 = 4 * HOUR;
    /// Nor are times worth telling that are no closer than this.
    const SURE: i64 = 90 * MINUTE;
    let falls: Vec<_> = falls(weeks).into_iter().filter(|(a, b)| b - a <= APART).collect();
    // How many agree with each of them, itself included, and on what.
    let agreed = |&(from, to): &(i64, i64)| {
        falls.iter().fold((0, from, to), |(n, from, to), &(a, b)| {
            let off = ((from - a) as f64 / WEEK as f64).round() as i64 * WEEK;
            let (a, b) = (from.max(a + off), to.min(b + off));
            if a < b {
                (n + 1, a, b)
            } else {
                (n, from, to)
            }
        })
    };
    let (n, from, to) = falls.iter().map(agreed).max_by_key(|&(n, from, _)| (n, from))?;
    if n < 2 || to - from > SURE {
        return None;
    }
    // On the hour, where there is one in between.
    let hour = to / HOUR * HOUR;
    let at = if hour > from { hour } else { middle(from, to) };
    Some(at + ((now - at).div_euclid(WEEK) + 1) * WEEK)
}

/// The middle between two times, to 5 minutes.
fn middle(from: i64, to: i64) -> i64 {
    const STEP: i64 = 5 * MINUTE;
    ((from + to) / 2 + STEP / 2) / STEP * STEP
}

// ---------------------------------------------------------------- the status line relay

fn relay_path() -> Option<PathBuf> {
    STATE.get().map(|s| s.dir.join(RELAY))
}

fn is_ours(status_line: &Value) -> bool {
    status_line.get("command").and_then(Value::as_str).is_some_and(|c| c.contains(&format!(".clawd-pet/{RELAY}")))
}

pub fn is_installed() -> bool {
    hooks::read_settings().is_ok_and(|v| is_ours(&v["statusLine"]))
}

/// Claude Code runs the status line in Git Bash when there is one, in PowerShell
/// otherwise. The relay is a bash script, so it needs Git Bash.
fn git_bash() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let from_path = std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).find_map(|dir| {
        // `<git>\cmd\git.exe` or `<git>\bin\git.exe`; bash is `<git>\bin\bash.exe`.
        dir.join("git.exe").is_file().then(|| dir.parent().map(|g| g.join("bin").join("bash.exe")))?
    });
    let program_files = ["ProgramFiles", "ProgramW6432", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|d| {
            let d = PathBuf::from(d);
            if d.ends_with("Local") {
                d.join("Programs").join("Git")
            } else {
                d.join("Git")
            }
        })
        .map(|g| g.join("bin").join("bash.exe"));
    from_path.into_iter().chain(program_files).find(|p| p.is_file())
}

/// Single-quoted for bash.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The relay: passes its input to the pet in the background, then runs the status line
/// that was there before with the same input, so the terminal looks as it did. In the
/// background because on Windows a connection to a port nobody listens on takes about
/// 2 s to be refused; the status line doesn't wait for it. Builtins otherwise: bash's
/// own `/dev/tcp` rather than curl, and a here-string rather than a pipe, as every
/// process started costs time in Git Bash.
fn relay_script(original: &str, token: &str) -> String {
    format!(
        r#"#!/usr/bin/env bash
# Written by Clawd Pet for its Claude quota display. It passes Claude Code's status line
# input on to the pet, then shows the status line that was set up before. Turning the
# setting off puts that one back and removes this file.
IFS= read -r -d '' input
(
  LC_ALL=C
  exec 3<>/dev/tcp/127.0.0.1/{PORT} || exit
  printf 'POST /clawd-pet/status HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n{header}: {token}\r\nContent-Type: application/json\r\nContent-Length: %d\r\nConnection: close\r\n\r\n%s' "${{#input}}" "$input" >&3
) >/dev/null 2>&1 &
cmd={}
[ -n "$cmd" ] && eval "$cmd" <<<"$input"
"#,
        sh_quote(original),
        header = crate::token::HEADER,
    )
}

/// The status line command to put in the settings: `bash '<relay>'`, in the path form
/// bash takes.
fn relay_command(relay: &Path) -> String {
    format!("bash {}", sh_quote(&relay.to_string_lossy().replace('\\', "/")))
}

/// The status line there was before ours; null when there was none. What was kept of it
/// can't be read: made anew from its command, which the relay runs.
fn original(relay: &Path) -> Result<Value, String> {
    let saved = relay.with_file_name(ORIGINAL);
    crate::store::read(&saved).map(Option::unwrap_or_default).or_else(|e| {
        match crate::store::read_text(relay).ok().flatten().and_then(|script| relayed(&script)) {
            Some(command) if command.is_empty() => Ok(Value::Null),
            Some(command) => Ok(json!({ "type": "command", "command": command })),
            None => Err(format!("原来的状态栏（{}）读不出来，先不动它：{e}", saved.display())),
        }
    })
}

/// The command a relay script (`relay_script`) runs after its own part.
fn relayed(script: &str) -> Option<String> {
    let (_, rest) = script.split_once("\ncmd='")?;
    let (quoted, _) = rest.rsplit_once("'\n[ -n \"$cmd\" ]")?;
    Some(quoted.replace(r"'\''", "'"))
}

pub fn install() -> Result<(), String> {
    let relay = relay_path().ok_or("还没准备好")?;
    if git_bash().is_none() {
        return Err("没找到 Git Bash：终端版 Claude Code 没有 Git Bash 时用 PowerShell 跑状态栏，中继脚本跑不了".into());
    }
    let _lock = hooks::lock_settings();
    let mut v = hooks::read_settings()?;
    let root = v.as_object_mut().ok_or("settings.json 不是 JSON 对象")?;
    let saved = relay.with_file_name(ORIGINAL);
    // Already ours: what was there before ours is what we saved then.
    let original = match root.get("statusLine") {
        Some(s) if is_ours(s) => original(&relay)?,
        Some(s) => s.clone(),
        None => Value::Null,
    };
    let command = original.get("command").and_then(Value::as_str).unwrap_or_default();
    if let Some(dir) = relay.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    crate::store::write(&relay, &relay_script(command, crate::token::get())).map_err(|e| format!("写入中继脚本失败：{e}"))?;
    crate::store::write(&saved, &serde_json::to_string_pretty(&original).unwrap_or_default())
        .map_err(|e| format!("保存原来的状态栏失败：{e}"))?;
    // Its padding, refresh interval and so on stay.
    let mut ours = match original {
        Value::Object(o) => Value::Object(o),
        _ => json!({}),
    };
    ours["type"] = json!("command");
    ours["command"] = json!(relay_command(&relay));
    root.insert("statusLine".into(), ours);
    hooks::write_settings(&v)
}

/// At start: a relay written by an older pet, or with a token made again since, is
/// written anew with the current token. Only our own script in `~/.clawd-pet`, and only
/// while it is there (the setting on); settings.json stays as it is.
pub fn refresh_relay() {
    let Some(relay) = relay_path() else { return };
    let Ok(Some(script)) = crate::store::read_text(&relay) else { return };
    let token = crate::token::get();
    if token.is_empty() || script.contains(token) {
        return;
    }
    let original = match original(&relay) {
        Ok(original) => original,
        Err(e) => return crate::log::error(format_args!("write the relay anew: {e}")),
    };
    let command = original.get("command").and_then(Value::as_str).unwrap_or_default();
    // Whole or not at all: Claude Code may be running the script just then.
    // A failure is logged there.
    let _ = crate::store::write(&relay, &relay_script(command, token));
}

pub fn uninstall() -> Result<(), String> {
    uninstall_from(&relay_path().ok_or("还没准备好")?)
}

/// Puts back the status line there was before the one that runs `relay`, and removes the
/// files kept for it. When that one can't be read, all of it stays: ours shows it too.
fn uninstall_from(relay: &Path) -> Result<(), String> {
    let _lock = hooks::lock_settings();
    let mut v = hooks::read_settings()?;
    if let Some(root) = v.as_object_mut() {
        // Someone else's status line since: theirs stays.
        if root.get("statusLine").is_some_and(is_ours) {
            match original(relay)? {
                Value::Null => root.remove("statusLine"),
                original => root.insert("statusLine".into(), original),
            };
            hooks::write_settings(&v)?;
        }
    }
    crate::store::remove(relay);
    crate::store::remove(&relay.with_file_name(ORIGINAL));
    Ok(())
}

/// `uninstall` without the app running, for the uninstaller. `dir` is the pet's own folder.
pub fn clean_up(dir: &Path) -> Result<(), String> {
    uninstall_from(&dir.join(RELAY))
}

// ---------- commands ----------

#[tauri::command]
pub fn quota_get() -> Quota {
    get()
}

#[tauri::command(async)]
pub fn statusline_get() -> bool {
    is_installed()
}

#[tauri::command(async)]
pub fn statusline_set(install: bool) -> Result<bool, String> {
    if install { self::install() } else { self::uninstall() }
        .inspect_err(|e| crate::log::error(format_args!("change the status line relay: {e}")))?;
    Ok(is_installed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rate_limits() {
        let v = json!({ "model": {}, "rate_limits": {
            "five_hour": { "used_percentage": 23.5, "resets_at": 1738425600 },
            "seven_day": { "used_percentage": 141.2, "resets_at": 1738857600 }
        }});
        let cli = from_status(&v, 7).unwrap();
        assert_eq!(cli.t, 7);
        assert_eq!(cli.five, Some(Window { pct: 23.5, resets: Some(1738425600) }));
        assert_eq!(cli.week, Some(Window { pct: 100.0, resets: Some(1738857600) }));
    }

    #[test]
    fn a_window_may_be_missing() {
        let v = json!({ "rate_limits": { "seven_day": { "used_percentage": 41 } } });
        let cli = from_status(&v, 0).unwrap();
        assert_eq!(cli.five, None);
        assert_eq!(cli.week, Some(Window { pct: 41.0, resets: None }));
        assert_eq!(from_status(&json!({ "rate_limits": {} }), 0), None);
        assert_eq!(from_status(&json!({ "model": {} }), 0), None);
    }

    #[test]
    fn reads_the_desktop_apps_last_sample() {
        let text = r#"{"version":2,"samples":[
            {"t":1000,"org":"a","u":{"fh":5,"sd":96}},
            {"t":2000,"org":"a","u":{"fh":18,"sd":41,"xu":3}},
            {"t":3000,"org":"a","u":{"xu":4}}]}"#;
        let last = Desktop { t: 2000, five: Some(18.0), week: Some(41.0), five_resets: None, week_resets: None };
        assert_eq!(last_sample(text), Some(last));
        assert_eq!(last_sample(r#"{"version":2,"samples":[]}"#), None);
        assert_eq!(last_sample("not json"), None);
        // Taken out of order, the clock having been put back: in order all the same.
        let back = r#"{"version":2,"samples":[
            {"t":1800000,"org":"a","u":{"fh":95,"sd":40}},
            {"t":900000,"org":"a","u":{"fh":80,"sd":39}},
            {"t":2700000,"org":"a","u":{"fh":4,"sd":41}}]}"#;
        assert_eq!(last_sample(back).map(|d| d.five_resets), Some(Some(middle(1_800_000, 2_700_000) + 5 * HOUR)));
    }

    #[test]
    fn the_five_hour_window_starts_over_five_hours_after_it_began() {
        let at = |min: i64| min * MINUTE;
        // Over between 20 and 35 minutes past, and used again by then: 5 hours from there.
        let on = [(at(0), 80.0), (at(20), 95.0), (at(35), 5.0), (at(50), 9.0)];
        assert_eq!(five_resets(&on, &[], at(50)), Some(at(30) + 5 * HOUR));
        // Not used yet in the first sample after, but soon.
        let soon = [(at(0), 95.0), (at(15), 0.0), (at(30), 2.0)];
        assert_eq!(five_resets(&soon, &[], at(30)), Some(at(15) + 5 * HOUR));
        // Used again only much later, or not at all: there is no telling since when.
        let later = [(at(0), 95.0), (at(15), 0.0), (at(300), 0.0), (at(315), 2.0)];
        assert_eq!(five_resets(&later, &[], at(315)), None);
        assert_eq!(five_resets(&later[..2], &[], at(15)), None);
        // A little less is no end of it.
        assert_eq!(five_resets(&[(at(0), 8.0), (at(15), 6.0)], &[], at(15)), None);
        // Nor is everybody's usage being reset.
        assert_eq!(five_resets(&on, &[(at(20), 89.0), (at(35), 3.0)], at(50)), None);
        // Which leaves it going by when it started over before that.
        let then = [(at(0), 80.0), (at(20), 95.0), (at(35), 5.0), (at(50), 40.0), (at(65), 0.0), (at(80), 2.0)];
        let reset = [(at(50), 60.0), (at(65), 0.0)];
        assert_eq!(five_resets(&then, &reset, at(80)), Some(at(30) + 5 * HOUR));
        // Hardly used, it says nothing.
        assert_eq!(five_resets(&[(at(0), 2.0), (at(15), 1.0), (at(30), 2.0)], &[], at(30)), None);
        // Over by now.
        assert_eq!(five_resets(&on, &[], at(50) + 5 * HOUR), None);
    }

    #[test]
    fn the_weekly_window_starts_over_at_the_same_time_each_week() {
        // Due at 10:00 on day 3 of each week; also reset on day 5 of the first.
        let due = 3 * 24 * HOUR + 10 * HOUR;
        let fall = |from: i64, to: i64| [(from, 90.0), (to, 1.0)];
        let mut all = [fall(due - HOUR, due + HOUR), fall(due + 2 * 24 * HOUR, due + 2 * 24 * HOUR + MINUTE)].concat();
        let now = due + 3 * 24 * HOUR;
        assert_eq!(week_resets(&all, now), None);
        all.extend(fall(WEEK + due - 10 * MINUTE, WEEK + due + 20 * MINUTE));
        assert_eq!(week_resets(&all, WEEK + now), Some(2 * WEEK + due));
        // Reset again in between since: due when it was.
        all.extend(fall(WEEK + due + 24 * HOUR, WEEK + due + 25 * HOUR));
        assert_eq!(week_resets(&all, WEEK + now), Some(2 * WEEK + due));
        // Weeks later, the next time it is due.
        assert_eq!(week_resets(&all, 3 * WEEK + now), Some(4 * WEEK + due));
    }

    #[test]
    fn quotes_for_bash() {
        assert_eq!(sh_quote("it's"), r"'it'\''s'");
        assert_eq!(relay_command(Path::new(r"C:\Users\A B\.clawd-pet\statusline.sh")), "bash 'C:/Users/A B/.clawd-pet/statusline.sh'");
        assert!(is_ours(&json!({ "command": relay_command(Path::new(r"C:\u\.clawd-pet\statusline.sh")) })));
        assert!(!is_ours(&json!({ "command": "bash ~/.claude/statusline.sh" })));
    }

    #[test]
    fn the_relay_shows_the_token_and_the_host_the_server_wants() {
        let script = relay_script("echo hi", "abc123");
        assert!(script.contains(&format!(r"Host: 127.0.0.1:{PORT}\r\n")));
        assert!(script.contains(r"X-Clawd-Token: abc123\r\n"));
        assert!(script.contains("cmd='echo hi'"));
        for command in ["", "it's\n'two' lines"] {
            assert_eq!(relayed(&relay_script(command, "abc123")).as_deref(), Some(command));
        }
        assert_eq!(relayed("echo hi"), None);
    }
}
