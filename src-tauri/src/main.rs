#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod autostart;
mod claude_app;
mod collection;
mod config;
mod desktop_sessions;
mod drops;
mod edges;
mod gaze;
mod git;
mod handoff;
mod hooks;
mod hotkeys;
mod lock;
mod log;
mod memory;
mod quota;
mod recap;
mod screen;
mod secrets;
mod server;
mod store;
mod sysmon;
mod token;
mod tokens;
mod transcript;
mod update;

use crate::lock::Locked;
use crate::log::OrLog;
use config::Config;
use notify::RecommendedWatcher;
use server::Shared;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Wry};

const SIZE_RANGE: (u32, u32) = (120, 360);
/// Space above the pet reserved for speech / permission bubbles, and as much again under
/// its status line, where they go when the pet is up against the top of the screen.
const BUBBLE_SPACE: f64 = 210.0;
/// More room above the pet while the AI chat is on, for a reply with a message on it.
const CHAT_SPACE: f64 = 110.0;
/// Space below the pet for the session status line.
const LABEL_SPACE: f64 = 44.0;
/// The widest bubble or status line (300 px) and its margins.
const ROOM_WIDTH: f64 = 316.0;
/// How much of the sprite's width the pet's body (`#pet-hit`) takes.
const BODY_SHARE: f64 = 0.84;

struct AppState {
    config: Arc<Mutex<Config>>,
    config_path: PathBuf,
    shared: Arc<Shared>,
    events: sysmon::Events,
    watcher: Mutex<Option<RecommendedWatcher>>,
    downloads: Option<PathBuf>,
    /// Where git reports the commands it runs, once the user has turned that on.
    git_trace: PathBuf,
    /// Interactive regions (x, y, w, h) in logical px; everything else is click-through.
    hit_rects: Mutex<Vec<[f64; 4]>>,
    /// The user is dragging the pet around.
    dragging: AtomicBool,
    dirty: AtomicBool,
    /// The pet hid itself because something full-screen took over its monitor.
    stepped_aside: AtomicBool,
}

impl AppState {
    /// Not under the config's lock: the window's moves wait for that one, and a write
    /// waits for the disk. One at a time, so that the newest comes last.
    fn save(&self) {
        static SAVING: Mutex<()> = Mutex::new(());
        let _saving = SAVING.locked();
        let config = self.config.locked().clone();
        if !config.save(&self.config_path) {
            // The next round of saving tries again.
            self.dirty.store(true, Ordering::SeqCst);
        }
    }

    fn rewatch(&self) {
        let cfg = self.config.locked().clone();
        *self.watcher.locked() = sysmon::watch(&self.events, &cfg, self.downloads.clone(), &self.git_trace);
    }
}

/// The most the room for bubbles grows by for a tall one (logical px).
const EXTRA_MAX: f64 = 1200.0;
/// It grows in steps of this much, and shrinks only by more than one, so that what
/// changes in a bubble doesn't resize the window back and forth.
const ROOM_STEP: f64 = 40.0;
/// How much the room for bubbles has grown for the bubble on show (logical px, as f64
/// bits): a question or a request taller than the room, shown whole rather than cut off.
/// Not saved: the window starts without it.
static EXTRA_ROOM: AtomicU64 = AtomicU64::new(0);

/// How much more room than BUBBLE_SPACE and CHAT_SPACE, and how much wider than ROOM_WIDTH, the
/// biggest box of a reply takes on the pet's screen (logical px, as f64 bits), from the page
/// (`set_chat_room`). There all the time the chat is on, not made once a reply gets long: for
/// a few frames after its window got bigger, the WebView still shows what was in it where it
/// was from the corner, so the pet and the chat would jump. Room that nothing is drawn in costs
/// next to nothing (docs/dev/window.md). Not saved either.
static CHAT_ROOM: AtomicU64 = AtomicU64::new(0);
static CHAT_WIDTH: AtomicU64 = AtomicU64::new(0);
/// The most the width gets to.
const EXTRA_WIDTH_MAX: f64 = 1000.0;

fn extra_room() -> f64 {
    f64::from_bits(EXTRA_ROOM.load(Ordering::SeqCst))
}

/// The room the window starts with, which its place is saved for.
fn start_room(cfg: &Config) -> f64 {
    BUBBLE_SPACE + if cfg.ai.enabled { CHAT_SPACE } else { 0.0 }
}

/// The room for bubbles above the pet, and under its status line, before it grows for a tall one.
fn base_room(cfg: &Config) -> f64 {
    start_room(cfg) + if cfg.ai.enabled { f64::from_bits(CHAT_ROOM.load(Ordering::SeqCst)) } else { 0.0 }
}

/// How wide the room for bubbles is.
fn room_width(cfg: &Config) -> f64 {
    ROOM_WIDTH + if cfg.ai.enabled { f64::from_bits(CHAT_WIDTH.load(Ordering::SeqCst)) } else { 0.0 }
}

/// The room for bubbles above the pet, and under its status line.
fn bubble_room(cfg: &Config) -> f64 {
    base_room(cfg) + extra_room()
}

/// How much the room for bubbles grows by (logical px), from how much it has now, the
/// room the bubble on show takes (`need`, 0 for none), the room before growing (`base`),
/// and the most of a bubble the screen can show (`most`: the work area above the pet or
/// under its status line, whichever is more). It grows by no more than that: the room
/// grows above and below alike, and a bubble goes on one side only (pet.js, `pickSide`).
fn grown(now: f64, need: f64, base: f64, most: f64) -> f64 {
    if !need.is_finite() || need <= 0.0 {
        return 0.0;
    }
    let cap = if most.is_nan() { 0.0 } else { (most - base).clamp(0.0, EXTRA_MAX) };
    let want = (((need - base) / ROOM_STEP).ceil() * ROOM_STEP).min(cap);
    // Not -0.0, which the room is kept as the bits of.
    let want = if want > 0.0 { want } else { 0.0 };
    if want > now || want < now - ROOM_STEP || want == 0.0 || now > cap {
        want
    } else {
        now
    }
}

/// How much more room than it starts with the chat gets for boxes up to `high`: in whole steps,
/// so that it comes to whole physical pixels at any scale, and the pet is saved where it is.
fn heightened(high: f64) -> f64 {
    let more = high - BUBBLE_SPACE - CHAT_SPACE;
    // Not -0.0, as above.
    if more > 0.0 {
        ((more / ROOM_STEP).ceil() * ROOM_STEP).min(EXTRA_MAX)
    } else {
        0.0
    }
}

/// How much wider than ROOM_WIDTH the room for bubbles gets for one that takes `wide` across.
fn widened(wide: f64) -> f64 {
    // Not -0.0, as above.
    if wide > ROOM_WIDTH {
        (wide - ROOM_WIDTH).min(EXTRA_WIDTH_MAX)
    } else {
        0.0
    }
}

/// Wide enough that with the pet's body against a side of the screen, the part of the
/// window still on screen (the body and the half of the rest on its inner side) holds
/// `room` px, ROOM_WIDTH or more: bubbles and the status line keep their width there,
/// against the edge.
fn window_width(cfg: &Config, room: f64) -> f64 {
    let s = cfg.size as f64;
    (s + 40.0).max(2.0 * room - BODY_SHARE * s)
}

/// From the top: the room for bubbles, the pet, its status line, the room again.
fn window_size(cfg: &Config) -> LogicalSize<f64> {
    LogicalSize::new(window_width(cfg, room_width(cfg)), 2.0 * bubble_room(cfg) + cfg.size as f64 + LABEL_SPACE)
}

/// What the window's layout hangs on, copied out of the config (logical px).
#[derive(Clone, Copy)]
struct Layout {
    size: f64,
    room: f64,
}

impl Layout {
    fn of(cfg: &Config) -> Self {
        Self { size: cfg.size as f64, room: bubble_room(cfg) }
    }
}

/// How far down the window (physical px) the bottom of the pet's drawing is.
fn feet(l: Layout, scale: f64) -> f64 {
    (l.room + l.size) * scale
}

/// A point on the pet's body (physical px) for a window at (x, y) `width` wide: across
/// the middle, a little above its feet.
fn on_pet(l: Layout, x: i32, y: i32, width: i32, scale: f64) -> (i32, i32) {
    (x + width / 2, y + (feet(l, scale) - 36.0 * scale).round() as i32)
}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

// ---------- commands ----------

#[tauri::command]
fn get_config(state: State<AppState>) -> Config {
    state.config.locked().clone()
}

/// Off the main thread, as the other commands that write a file: it waits for the disk.
#[tauri::command(async)]
fn set_config(config: Config, app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    apply_config(&app, &state, config, false);
    Ok(())
}

/// Puts a new config in place: the settings page's, or one the chat changed. The page
/// hears of it only for the chat's (`settings`): it has what it saved itself.
fn apply_config(app: &AppHandle, state: &AppState, mut config: Config, settings: bool) {
    config.size = config.size.clamp(SIZE_RANGE.0, SIZE_RANGE.1);
    let old = {
        let mut current = state.config.locked();
        // The window position is owned by the pet window, not the settings form.
        config.x = current.x;
        config.y = current.y;
        config.width = current.width;
        config.peek = current.peek;
        std::mem::replace(&mut *current, config.clone())
    };
    state.shared.bubbles.store(config.bubbles, Ordering::SeqCst);
    transcript::show_replies(config.replies);
    hotkeys::configure(&config.hotkeys);
    if old.size != config.size || old.ai.enabled != config.ai.enabled {
        if let Some(w) = main_window(app) {
            resize_anchored(&w, &old, &config);
        }
    }
    // The tray's menu has "和它聊天" only with the chat on.
    if old.ai.enabled != config.ai.enabled {
        refresh_tray(app);
    }
    if old.sys != config.sys {
        state.rewatch();
    }
    // Turned on: check now rather than at the next 6-hourly round.
    if config.auto_update && !old.auto_update {
        tauri::async_runtime::spawn(update::check(app.clone()));
    }
    state.save();
    if settings { app.emit("config", config) } else { app.emit_to("main", "config", config) }.or_log("emit config");
    if let Some(w) = main_window(app) {
        step_aside(app, state, &w);
    }
}

/// Changes one of the few settings the chat may change (`ai::SETTING_TOOL`), checked as
/// strictly as the settings page checks them, and put in place as its changes are.
/// Gives back what changed, for the model, or `None` if it was so already.
pub fn change_setting(app: &AppHandle, key: &str, value: &serde_json::Value) -> Result<Option<String>, String> {
    let state = app.state::<AppState>();
    let old = state.config.locked().clone();
    let mut config = old.clone();
    let text = match value {
        serde_json::Value::String(s) => s.trim().to_owned(),
        serde_json::Value::Null => String::new(),
        v => v.to_string(),
    };
    let number =
        |lo: u32, hi: u32| text.parse::<u32>().ok().filter(|n| (lo..=hi).contains(n)).ok_or(format!("{key} 要是 {lo} 到 {hi} 之间的整数"));
    let switch = || match text.as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("{key} 要写 \"true\" 或 \"false\"")),
    };
    let on_off = |on: bool| if on { "打开" } else { "关掉" };
    let said = match key {
        "nickname" => {
            if text.chars().count() > 12 {
                return Err("称呼最多 12 个字".into());
            }
            config.nickname = text.clone();
            if text.is_empty() {
                "不带称呼了".to_owned()
            } else {
                format!("称呼改成了「{text}」")
            }
        }
        "birthday" => {
            config.birthday =
                if text.is_empty() { String::new() } else { birthday(&text).ok_or("生日要写成 \"03-15\" 这样的月-日")? };
            match config.birthday.split_once('-') {
                Some((m, d)) => format!("生日记成了 {} 月 {} 日", m.trim_start_matches('0'), d.trim_start_matches('0')),
                None => "去掉了生日".to_owned(),
            }
        }
        "chatty" => {
            config.chatty = switch()?;
            format!("{}了爱说话", on_off(config.chatty))
        }
        "liveliness" => {
            config.liveliness = number(0, 3)? as u8;
            format!("活跃度改成了「{}」", ["安静", "悠闲", "活泼", "闹腾"][config.liveliness as usize])
        }
        "sleepEnabled" => {
            config.sleep_enabled = switch()?;
            format!("{}了按时睡觉", on_off(config.sleep_enabled))
        }
        "size" => {
            // In the settings slider's steps.
            config.size = (number(SIZE_RANGE.0, SIZE_RANGE.1)? + 5) / 10 * 10;
            format!("大小改成了 {} 像素", config.size)
        }
        _ => return Err("这项设置在聊天里改不了，请用户去设置里改".into()),
    };
    if serde_json::to_value(&config).ok() == serde_json::to_value(&old).ok() {
        return Ok(None);
    }
    apply_config(app, &state, config, true);
    Ok(Some(said))
}

/// "MM-DD" for a day there is in a year (Feb 29 included), from "3-15" or "03-15".
fn birthday(s: &str) -> Option<String> {
    let (m, d) = s.split_once('-')?;
    let (m, d): (u32, u32) = (m.trim().parse().ok()?, d.trim().parse().ok()?);
    let days = match m {
        2 => 29,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (1..=days).contains(&d).then(|| format!("{m:02}-{d:02}"))
}

/// Brings the Claude desktop app forward, on the session with this title if given.
#[tauri::command]
fn focus_claude(title: Option<String>) {
    claude_app::focus(title);
}

/// The user said where to open Claude, or not to (`end`): for the work answer `id` wants to
/// hand over, or with none for the menu's "打开 Claude". `remember`: there from now on. Off
/// the main thread: remembering it waits for the disk.
#[tauri::command(async)]
fn claude_answer(
    id: Option<u64>,
    end: Option<handoff::End>,
    remember: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if let Some(end) = end.filter(|_| remember) {
        let mut config = state.config.locked().clone();
        config.claude_end = end.name().into();
        apply_config(&app, &state, config, true);
    }
    match id {
        Some(id) => ai::answer_claude(id, end),
        None => {
            if let Some(end) = end {
                handoff::open(end);
            }
        }
    }
    Ok(())
}

/// The system's notification sound, as the user's sound scheme has it (none if it has
/// none), for a permission request that came in.
#[tauri::command]
fn chime() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT};
        let name: Vec<u16> = "Notification.Default\0".encode_utf16().collect();
        unsafe {
            PlaySoundW(name.as_ptr(), std::ptr::null_mut(), SND_ALIAS | SND_ASYNC | SND_NODEFAULT);
        }
    }
}

/// Until when the pet keeps quiet (ms since 1970), from the menu: no scenes, chatter or
/// reactions of its own, no words over its head; requests from Claude still show.
static QUIET_UNTIL: AtomicU64 = AtomicU64::new(0);
const QUIET_MS: u64 = 60 * 60 * 1000;

fn epoch_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Starts or ends an hour of quiet, tells the page, and puts the menu right again when
/// the hour is up.
fn toggle_quiet(app: &AppHandle) {
    let now = epoch_ms();
    let until = if QUIET_UNTIL.load(Ordering::SeqCst) > now { 0 } else { now + QUIET_MS };
    QUIET_UNTIL.store(until, Ordering::SeqCst);
    app.emit_to("main", "quiet", until).or_log("emit quiet");
    refresh_tray(app);
    if until > 0 {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(QUIET_MS));
            if QUIET_UNTIL.load(Ordering::SeqCst) == until {
                refresh_tray(&app);
            }
        });
    }
}

/// `body`: where the pet itself is, which is kept on the screen (edges.rs).
#[tauri::command]
fn set_hit_rects(rects: Vec<[f64; 4]>, body: [f64; 4], window: WebviewWindow, state: State<AppState>) {
    *state.hit_rects.locked() = rects;
    edges::set_body(&window, body);
}

/// How much of the pet's window is off its screen on each side.
#[tauri::command]
fn get_edges(window: WebviewWindow) -> edges::Edges {
    edges::current(&window)
}

#[tauri::command]
fn drag_started(app: AppHandle, state: State<AppState>) {
    state.dragging.store(true, Ordering::SeqCst);
    // Dragged out of peeking at a side of the screen.
    edges::drag_started();
    if state.config.locked().peek.take().is_some() {
        state.dirty.store(true, Ordering::SeqCst);
        refresh_tray(&app);
    }
}

/// Tucks the pet behind `side` of the screen, the screen's edge at `cut` (logical px
/// from the window's left), or brings it back out with no side. Remembered across
/// restarts. False if it can't tuck in there.
#[tauri::command]
fn set_peek(side: Option<edges::Side>, cut: f64, window: WebviewWindow, app: AppHandle, state: State<AppState>) -> bool {
    let ok = edges::peek(&window, side, cut);
    let now = edges::peeking();
    let changed = {
        let mut cfg = state.config.locked();
        std::mem::replace(&mut cfg.peek, now) != now
    };
    if changed {
        state.dirty.store(true, Ordering::SeqCst);
        refresh_tray(&app);
    }
    ok
}

#[tauri::command]
fn resolve_permission(id: u64, body: String, state: State<AppState>) -> bool {
    state.shared.resolve(id, body)
}

/// The bubble shows a permission request (`on`), with an "always allow" button or not:
/// the hotkeys that answer it are held only meanwhile.
#[tauri::command]
fn permission_hotkeys(on: bool, always: bool) {
    hotkeys::bubble(on, always);
}

/// The settings page is taking a new hotkey: none are held meanwhile, so it gets the keys.
#[tauri::command]
fn hotkeys_pause(paused: bool) {
    hotkeys::pause(paused);
}

/// Whether a hotkey can be had (`hotkeys::check`).
#[tauri::command]
fn hotkey_check(combo: String) -> Result<(), String> {
    hotkeys::check(&combo)
}

#[tauri::command(async)]
fn hooks_installed() -> bool {
    hooks::is_installed()
}

#[tauri::command(async)]
fn hooks_set(install: bool) -> Result<bool, String> {
    if install { hooks::install() } else { hooks::uninstall() }.inspect_err(|e| log::error(format_args!("change the hooks: {e}")))?;
    Ok(hooks::is_installed())
}

#[tauri::command]
fn quota_get() -> quota::Quota {
    quota::get()
}

/// Whether the Claude desktop app is running; `claude-open` / `claude-quit` tell of changes.
#[tauri::command(async)]
fn claude_running() -> bool {
    #[cfg(windows)]
    return sysmon::claude_app().is_some();
    #[cfg(not(windows))]
    false
}

#[tauri::command(async)]
fn statusline_get() -> bool {
    quota::is_installed()
}

#[tauri::command(async)]
fn statusline_set(install: bool) -> Result<bool, String> {
    if install { quota::install() } else { quota::uninstall() }
        .inspect_err(|e| log::error(format_args!("change the status line relay: {e}")))?;
    Ok(quota::is_installed())
}

/// (can be turned on in this build, is on)
#[tauri::command]
fn autostart_get() -> (bool, bool) {
    (autostart::available(), autostart::enabled())
}

#[tauri::command]
fn autostart_set(enable: bool) -> Result<bool, String> {
    autostart::set(enable).inspect_err(|e| log::error(format_args!("change autostart: {e}")))?;
    Ok(autostart::enabled())
}

#[tauri::command]
fn update_get(app: AppHandle) -> update::Status {
    update::status(&app)
}

#[tauri::command]
async fn update_check(app: AppHandle) {
    update::check(app).await
}

/// Whether an automatic install would cut nothing off (`update::idle`).
#[tauri::command]
fn update_idle(app: AppHandle) -> bool {
    update::idle(&app)
}

/// Returns only if the installer didn't start. `auto`: put in by the pet on its own, which
/// waits (`update::BUSY`) while something would be cut off; the About page's button doesn't.
#[tauri::command]
fn update_install(app: AppHandle, auto: bool) -> Result<(), String> {
    if auto && !update::idle(&app) {
        return Err(update::BUSY.into());
    }
    update::install(&app)
}

#[tauri::command]
fn open_settings(app: AppHandle) {
    show_settings(&app);
}

#[tauri::command(async)]
fn pick_folder() -> Option<String> {
    rfd::FileDialog::new().pick_folder().map(|p| p.to_string_lossy().into_owned())
}

/// Lets the user point at a program; returns its file name, e.g. "chrome.exe".
#[tauri::command(async)]
fn pick_program() -> Option<String> {
    let path = rfd::FileDialog::new().add_filter("程序", &["exe"]).pick_file()?;
    Some(path.file_name()?.to_string_lossy().to_lowercase())
}

#[tauri::command(async)]
fn git_watch_get(state: State<AppState>) -> bool {
    git::is_installed(&state.git_trace)
}

#[tauri::command(async)]
fn git_watch_set(on: bool, state: State<AppState>) -> Result<bool, String> {
    if on { git::install(&state.git_trace) } else { git::uninstall(&state.git_trace) }
        .inspect_err(|e| log::error(format_args!("change the git settings: {e}")))?;
    Ok(git::is_installed(&state.git_trace))
}

// ---------- AI chat ----------

#[tauri::command]
fn ai_providers() -> &'static [ai::Provider] {
    ai::PROVIDERS
}

#[tauri::command]
fn ai_personas() -> &'static [ai::Persona] {
    ai::PERSONAS
}

/// The chat's prompt besides the user's instructions and the persona's own words, part by
/// part with the defaults, in the order they go out; the user's rewrites are in the config
/// (`ai.prompts`).
#[tauri::command]
fn ai_prompts() -> &'static [ai::PromptPart] {
    ai::prompts()
}

/// Answers the chat `history` (ending with the user's message) as answer `id`, in `ai`
/// events. `chat` numbers the chat the message is in; `now` is the day it started, in words,
/// and `day` that day as memory counts it; `clock`, the time, when it is worth saying again;
/// `looked`, that the chat has looked at the screen before; `opener`, what the pet said to
/// start the chat, when it did. Gives back what goes after the message in `history` from now
/// on (`ai::Turn::tail`).
#[allow(clippy::too_many_arguments)]
#[tauri::command]
fn ai_chat(
    id: u64,
    chat: u64,
    mut history: Vec<ai::Turn>,
    now: String,
    day: String,
    clock: Option<String>,
    looked: bool,
    opener: Option<String>,
    carry: Option<String>,
    app: AppHandle,
    state: State<AppState>,
) -> String {
    let cfg = state.config.locked().clone();
    // Where the pet is, if the model may look at the screen it is on.
    let eye = main_window(&app).filter(|_| cfg.ai.screen).and_then(|w| {
        let (p, s) = (w.outer_position().ok()?, w.outer_size().ok()?);
        #[cfg(windows)]
        let hwnd = w.hwnd().ok()?.0 as isize;
        #[cfg(not(windows))]
        let hwnd = 0;
        let (x, y) = on_pet(Layout::of(&cfg), p.x, p.y, s.width as i32, w.scale_factor().ok()?);
        Some(ai::Eye { hwnd, x, y })
    });
    let memory = memory::for_chat(chat, &day);
    // Going on with an answer, the message stays as it went out.
    let tail = match history.last() {
        Some(last) if carry.is_some() => last.tail.clone(),
        _ => ai::reminder(&cfg.ai, chat, &history, &clock.unwrap_or_default(), looked),
    };
    if let Some(last) = history.last_mut() {
        last.tail = tail.clone();
    }
    let talk = ai::Talk {
        chat,
        nickname: cfg.nickname,
        birthday: cfg.birthday,
        now,
        opener: opener.unwrap_or_default(),
        memory: memory.notes,
        memory_whole: memory.whole,
        memory_more: memory.more,
        known: memory.known,
        today: memory.today,
    };
    ai::start(app, cfg.ai, id, talk, history, eye, looked, carry);
    tail
}

/// Takes the files the user gives chat number `chat`: `paths`, dropped on the pet, and those
/// written out in `text`, the message they are sending. Only names and sizes come back.
#[tauri::command(async)]
fn ai_files(chat: u64, paths: Vec<PathBuf>, text: String) -> Vec<ai::files::Shown> {
    let mut files: Vec<_> = paths.iter().map(|path| ai::files::attach(chat, path)).collect();
    files.extend(ai::files::attach_said(chat, &text));
    files
}

/// The files and folders in the clipboard, pasted into the chat.
#[tauri::command(async)]
fn copied_files() -> Vec<PathBuf> {
    drops::copied()
}

/// Takes a picture pasted into chat number `chat` (a header, the picture itself being what is
/// sent), one that is in no file: a screenshot, or copied from a web page.
#[tauri::command(async)]
fn ai_picture(request: tauri::ipc::Request) -> Result<ai::files::Shown, String> {
    let chat = request.headers().get("chat").and_then(|v| v.to_str().ok()?.parse().ok()).ok_or("no chat")?;
    let tauri::ipc::InvokeBody::Raw(picture) = request.body() else { return Err("no picture".into()) };
    if picture.len() > ai::files::MAX_PASTED {
        return Err("这张图太大了".into());
    }
    Ok(ai::files::paste(chat, picture.clone()))
}

/// Picture `id` of chat number `chat`, for the page to show: one the user gave it, or a
/// screenshot it looked at. None once it is gone.
#[tauri::command(async)]
fn ai_picture_get(chat: u64, id: u64) -> Option<String> {
    ai::files::picture_of(chat, id)
}

/// The icon of the site that page `url` is on, which a search of chat number `chat` found or
/// which it read; none for any other page.
#[tauri::command]
async fn site_icon(chat: u64, url: String) -> Option<String> {
    ai::icons::icon_of(chat, &url).await
}

/// Chat number `chat` is over: its files are let go of.
#[tauri::command]
fn ai_files_gone(chat: u64) {
    ai::files::close(chat);
}

/// Something memory counts (`memory::event`). What the pet never slept on is put in order
/// now.
#[tauri::command]
fn memory_event(kind: String, detail: serde_json::Value, day: String, app: AppHandle) -> memory::Reply {
    let reply = memory::event(&kind, &detail, &day);
    if reply.catch_up {
        tauri::async_runtime::spawn(memory::dream(app, day, memory::Why::CatchUp));
    }
    reply
}

/// A chat closed: gone over once for what to remember (`memory::reflect`). `history` is the
/// chat as it was sent along, ending with a reply; `log`, all of it.
#[tauri::command]
fn memory_reflect(chat: u64, history: Vec<ai::Turn>, log: memory::ChatLog, day: String, app: AppHandle) {
    // Now, before another chat's turns come in.
    let last = ai::last_of(chat);
    tauri::async_runtime::spawn(memory::reflect(app, chat, history, log, day, last));
}

/// The pet fell asleep for the first time in a sleep window (`why` "night" or "nap"), or
/// the settings page asks ("manual"). Comes back once that dream is over, which the page
/// waits for.
#[tauri::command]
async fn memory_dream(day: String, why: String, app: AppHandle) {
    memory::dream(app, day, memory::Why::parse(&why)).await;
}

/// Something for the pet to bring up (`memory::topic`).
#[tauri::command]
fn memory_topic(day: String, wonder: bool) -> Option<String> {
    memory::topic(&day, wonder)
}

#[tauri::command]
fn memory_get(day: String) -> serde_json::Value {
    memory::snapshot(&day)
}

/// A change to the cards from the settings page.
#[tauri::command(async)]
fn memory_edit(edit: memory::Edit, app: AppHandle) {
    memory::edit(&app, edit);
}

/// Undoes the last change asked for on the memory page; whether it did (not once something
/// else changed the notes since).
#[tauri::command(async)]
fn memory_unchange(app: AppHandle) -> bool {
    memory::unchange(&app)
}

/// What to change, in the user's words on the memory page (`memory::change`); `open`, the note
/// they had open; `today`, the date as the chat is told it. Comes back with what was made, by
/// kind.
#[tauri::command]
async fn memory_change(text: String, open: Option<String>, today: String, day: String, app: AppHandle) -> Result<memory::Made, String> {
    memory::change(app, text, open, today, day).await
}

/// Something the recap counts (`recap::event`); `at` is the time of day, "HH:MM".
#[tauri::command]
fn recap_event(kind: String, detail: serde_json::Value, day: String, at: String) {
    recap::event(&kind, &detail, &day, &at);
}

#[tauri::command]
fn recap_get() -> serde_json::Value {
    recap::snapshot()
}

/// The pet held up its weekly card for the week starting on Monday `week`.
#[tauri::command]
fn recap_card(week: String) {
    recap::card_shown(&week);
}

/// The tokens Claude Code used (`tokens::snapshot`). Off the main thread: it may read for a while.
#[tauri::command(async)]
fn tokens_get() -> serde_json::Value {
    tokens::snapshot()
}

/// The weekly card was clicked: the settings open on that week's recap.
#[tauri::command]
fn recap_open(week: String, app: AppHandle) {
    recap::open(&app, week);
}

#[tauri::command]
fn ai_cancel() {
    ai::stop();
}

/// The models a provider offers, going by the saved settings: a key only ever goes to the
/// address saved with it, not to one a page passes in.
#[tauri::command]
async fn ai_models(provider: String, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let ai = state.config.locked().ai.clone();
    ai::models(ai, provider).await
}

/// The settings page's "试一下": a hello with the saved provider, key and model.
#[tauri::command]
async fn ai_test(state: State<'_, AppState>) -> Result<String, String> {
    let ai = state.config.locked().ai.clone();
    ai::test(&ai).await
}

/// The tokens used this month, for the settings page.
#[tauri::command]
fn ai_usage() -> ai::usage::Month {
    ai::usage::this()
}

#[tauri::command]
fn ai_key_page(provider: String) {
    ai::open_key_page(&provider);
}

/// Which API keys there are, for the settings page (`secrets::status`).
#[tauri::command]
fn ai_keys() -> serde_json::Value {
    secrets::status()
}

/// Saves the API key for `which` (a provider id, or "exa") in the Credential Manager;
/// an empty one removes it. Gives back the keys there are then.
#[tauri::command(async)]
fn ai_key_set(which: String, key: String, state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let cfg = state.config.locked();
    // The key goes only to the address set when it was filled in (the Exa key has no
    // address to set). Without one there's nothing to tie it to.
    let address = (which != secrets::EXA).then(|| ai::key_address(&cfg.ai, &which));
    if !key.trim().is_empty() && address == Some(None) {
        return Err("先填上 API 地址，再存密钥吧～".into());
    }
    secrets::set(&which, &key)?;
    match address.flatten() {
        Some(address) if !key.trim().is_empty() => secrets::bind(&which, &address),
        _ => secrets::unbind(&which),
    }
    Ok(secrets::status())
}

/// Opens a link from a chat reply in the default browser; only web and mail links.
#[tauri::command]
fn open_link(url: String) {
    if let Some(url) = safe_link(&url) {
        shell_open(url);
    }
}

/// Opens a link or a file in the program Windows has for it. On a thread of its own:
/// starting a browser or mail client can take a moment, and the main thread draws and
/// drags the pet.
fn shell_open(target: String) {
    std::thread::spawn(move || shell_execute(&target));
}

/// `shell_open` waiting for the answer: false, and logged, when Windows couldn't open it
/// (no program for the file type, or a policy stopping it). Only the error code goes in the
/// log, not what was being opened.
fn shell_execute(target: &str) -> bool {
    #[cfg(not(windows))]
    {
        let _ = target;
        false
    }
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        // ShellExecute may hand it to a shell extension, which wants COM.
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (verb, target) = (wide("open"), wide(target));
        // Not a real instance: a number above 32 for success, an error code otherwise.
        let code =
            ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) as isize;
        if com {
            CoUninitialize();
        }
        if code <= 32 {
            log::error(format_args!("open a link or file: ShellExecute error {code}"));
        }
        code > 32
    }
}

/// Opens the pet's own folder (`~/.clawd-pet`, the log among its files) in Explorer, for the
/// about page.
#[tauri::command]
fn open_data_folder() {
    let Some(dir) = std::env::home_dir().map(|h| h.join(".clawd-pet")) else { return };
    std::process::Command::new("explorer.exe").arg(dir).spawn().or_log("open the pet's folder");
}

/// Opens the log itself, for the about page. `Ok(false)` when there is none: nothing has
/// gone wrong so far. Waits for Windows' answer, off the main thread and on a thread of its
/// own (COM), so the page can say when it couldn't be opened.
#[tauri::command(async)]
fn open_log() -> Result<bool, String> {
    let Some(path) = log::path().filter(|p| p.is_file()) else { return Ok(false) };
    let path = path.to_string_lossy().into_owned();
    match std::thread::spawn(move || shell_execute(&path)).join() {
        Ok(true) => Ok(true),
        _ => Err("Windows 没能打开它，可以点「打开文件夹」自己找".into()),
    }
}

/// A link from a reply as it may be opened: parsed and written out again, http(s)
/// with a host, or mailto with only a subject and body (a mail client takes other
/// fields too, attachments among them). Those two keep their text as it was encoded:
/// written out again as a form, a space would come back as "+", which a mail client
/// shows as it is.
fn safe_link(raw: &str) -> Option<String> {
    if raw.len() > 4096 {
        return None;
    }
    let mut url = tauri::Url::parse(raw).ok()?;
    match url.scheme() {
        "http" | "https" if url.host_str().is_some_and(|h| !h.is_empty()) => {}
        "mailto" => {
            let field = |part: &&str| {
                let key = part.split('=').next().unwrap_or_default();
                key.eq_ignore_ascii_case("subject") || key.eq_ignore_ascii_case("body")
            };
            let kept: Vec<&str> = url.query().unwrap_or_default().split('&').filter(field).collect();
            let kept = kept.join("&");
            url.set_query((!kept.is_empty()).then_some(kept.as_str()));
            url.set_fragment(None);
        }
        _ => return None,
    }
    let out = url.to_string();
    (!out.chars().any(char::is_control)).then_some(out)
}

/// Lets the chat's text box take the keyboard.
#[tauri::command]
fn chat_focus(window: WebviewWindow) {
    window.set_focus().or_log("focus the chat");
}

// ---------- menu & windows ----------

/// One line of a menu: an item's id and text, or None for a separator.
type MenuEntry = Option<(&'static str, String)>;

/// What the menus have in them, the tray's and the pet's own. `fresh`: the menu opens
/// right away (the pet's own), so the minutes of quiet left can be in it; the tray's is
/// kept until the next change and goes without them.
fn menu_entries(app: &AppHandle, fresh: bool) -> Vec<MenuEntry> {
    let visible = main_window(app).and_then(|w| w.is_visible().ok()).unwrap_or(true);
    let chat = app.state::<AppState>().config.locked().ai.enabled;
    let left = QUIET_UNTIL.load(Ordering::SeqCst).saturating_sub(epoch_ms());
    let quiet = match left {
        0 => "安静一小时".to_owned(),
        _ if fresh => format!("不用安静了（还剩 {} 分钟）", left.div_ceil(60_000)),
        _ => "不用安静了".to_owned(),
    };
    // Tucking the pet behind the nearer side of the screen it can hide behind, or bringing
    // it back out. Always on: the tray's menu is built before the page says where the pet
    // is and not after every move, so whether there is such a side is judged on the click.
    let peek = if edges::peeking().is_some() { "从边上出来" } else { "躲到屏幕边上" };
    let item = |id, text: &str| Some((id, text.to_owned()));
    let mut entries = vec![
        item("random", "随机来一段"),
        item("peek", peek),
        Some(("quiet", quiet)),
        None,
        item("recap", "回顾…"),
        item("claude", "打开 Claude"),
        item("settings", "设置…"),
        None,
        item("toggle_visible", if visible { "隐藏桌宠" } else { "显示桌宠" }),
        item("quit", "退出"),
    ];
    // With the AI chat on, it comes first.
    if chat {
        entries.insert(0, item("chat", "和它聊天"));
    }
    entries
}

/// The tray's menu.
fn build_menu(app: &AppHandle, fresh: bool) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::new(app)?;
    for entry in menu_entries(app, fresh) {
        match entry {
            Some((id, text)) => menu.append(&MenuItem::with_id(app, id, text, true, None::<&str>)?)?,
            None => menu.append(&PredefinedMenuItem::separator(app)?)?,
        }
    }
    Ok(menu)
}

/// The pet's own menu, which the page draws in its own style: `{ id, text }` for each item,
/// null for a separator.
#[tauri::command]
fn menu_items(app: AppHandle) -> Vec<Option<serde_json::Value>> {
    menu_entries(&app, true).into_iter().map(|e| e.map(|(id, text)| serde_json::json!({ "id": id, "text": text }))).collect()
}

/// An item picked in the pet's own menu, as if from the tray's.
#[tauri::command]
fn menu_pick(id: String, app: AppHandle) {
    on_menu(&app, &id);
}

fn refresh_tray(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), build_menu(app, false)) {
        tray.set_menu(Some(menu)).or_log("refresh the tray menu");
    }
}

/// Shows the pet if it is hidden.
fn come_out(app: &AppHandle) {
    if main_window(app).is_some_and(|w| !w.is_visible().unwrap_or(true)) {
        toggle_visible(app);
        refresh_tray(app);
    }
}

/// Brings Claude forward, if it runs. If not, the pet asks whether to open it, and where, with
/// both the desktop app and the command line there and neither remembered (`claude_answer`).
fn open_claude(app: &AppHandle) {
    let chosen = handoff::End::parse(&app.state::<AppState>().config.locked().claude_end);
    match handoff::way(chosen) {
        handoff::Way::To(end) => handoff::open(end),
        handoff::Way::Ask(ends) => {
            come_out(app);
            app.emit_to("main", "claude-pick", ends).or_log("emit claude-pick");
        }
        handoff::Way::Nowhere => {
            come_out(app);
            app.emit_to("main", "claude-none", ()).or_log("emit claude-none");
        }
    }
}

fn toggle_visible(app: &AppHandle) {
    if let Some(w) = main_window(app) {
        let show = !w.is_visible().unwrap_or(false);
        // Straight to the system, as in step_aside: show() would take the keyboard focus,
        // and keys typed after it would go to the pet without the user looking.
        #[cfg(windows)]
        if let Ok(hwnd) = w.hwnd() {
            sysmon::set_shown(hwnd.0 as _, show);
        }
        #[cfg(not(windows))]
        (if show { w.show() } else { w.hide() }).or_log("show or hide the pet");
        tell_shown(app, show);
    }
}

/// The page stops drawing while the pet is hidden; the webview wouldn't by itself.
fn tell_shown(app: &AppHandle, shown: bool) {
    app.emit("shown", shown).or_log("emit shown");
}

fn show_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        w.unminimize().or_log("unminimize the settings");
        w.set_focus().or_log("focus the settings");
        return;
    }
    // Being made already (the tray's double click and its menu come close together): a
    // second one with the same label would fail.
    if SETTINGS_OPENING.swap(true, Ordering::SeqCst) {
        return;
    }
    // Let go however the thread ends, a panic too: the settings could never open again.
    struct Opening;
    impl Drop for Opening {
        fn drop(&mut self) {
            SETTINGS_OPENING.store(false, Ordering::SeqCst);
        }
    }
    let opening = Opening;
    // Webviews sharing a data folder must be started with the same browser arguments.
    // The pet's (software rendering, no separate GPU process) save some 20 MB of memory.
    let args = app.config().app.windows.iter().find(|w| w.label == "main").and_then(|w| w.additional_browser_args.clone());
    // Creating a window from an event handler on the main thread deadlocks on Windows.
    let app = app.clone();
    std::thread::spawn(move || {
        let _opening = opening;
        let mut builder = WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("settings.html".into()));
        if let Some(args) = &args {
            builder = builder.additional_browser_args(args);
        }
        builder
            .title("Clawd Pet 设置")
            // The page draws its own title bar.
            .decorations(false)
            .inner_size(680.0, 760.0)
            .min_inner_size(560.0, 480.0)
            // For "paste" in the page's own right-click menu; otherwise WebView2 asks first.
            .enable_clipboard_access()
            // So only its own pages: no link followed by mistake may take it elsewhere, where
            // another site could read the clipboard too.
            .on_navigation(|url| url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost"))
            .center()
            .build()
            .or_log("open the settings");
    });
}

/// The settings window is being made (`show_settings`).
static SETTINGS_OPENING: AtomicBool = AtomicBool::new(false);

/// Quitting from the menu, the pet on screen first plays a way of leaving ("farewell")
/// and then calls `quit_now`; past this, or at a second "quit", it goes anyway.
const FAREWELL_MAX: Duration = Duration::from_secs(6);
/// The menu has asked the pet to leave: only then is `quit_now` taken.
static LEAVING: AtomicBool = AtomicBool::new(false);
/// Quitting has begun. The fallback after `FAREWELL_MAX`, `quit_now` and a second "quit"
/// can each come, on different threads: only the first saves and exits.
static QUITTING: AtomicBool = AtomicBool::new(false);

fn quit(app: &AppHandle) {
    if QUITTING.swap(true, Ordering::SeqCst) {
        return;
    }
    save_all(app);
    app.exit(0);
}

/// The way of leaving has played out. Taken from the pet's own window only, and only after
/// the menu asked it to leave: no other page, and no other time, can quit the app.
#[tauri::command]
fn quit_now(window: WebviewWindow, app: AppHandle) {
    if takes_quit_now(window.label(), LEAVING.load(Ordering::SeqCst)) {
        quit(&app);
    }
}

fn takes_quit_now(label: &str, leaving: bool) -> bool {
    label == "main" && leaving
}

/// Everything kept in memory, to disk: before quitting, and before an update's installer.
fn save_all(app: &AppHandle) {
    app.state::<AppState>().save();
    memory::flush();
    recap::flush();
    collection::flush(true);
    log::flush();
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "quit" => {
            let on_screen = main_window(app).is_some_and(|w| w.is_visible().unwrap_or(false));
            if !on_screen || LEAVING.swap(true, Ordering::SeqCst) {
                return quit(app);
            }
            app.emit_to("main", "farewell", ()).or_log("emit farewell");
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(FAREWELL_MAX);
                quit(&app);
            });
        }
        "toggle_visible" => {
            toggle_visible(app);
            refresh_tray(app);
        }
        "random" => {
            app.emit("play-random", ()).or_log("emit play-random");
        }
        "chat" => {
            // Opened in the hidden window, the chat would show nothing till the pet came
            // back: it comes out first.
            come_out(app);
            app.emit_to("main", "open-chat", ()).or_log("emit open-chat");
        }
        // Off the main thread: finding where Claude is waits for the disk.
        "claude" => {
            let app = app.clone();
            std::thread::spawn(move || open_claude(&app));
        }
        "quiet" => toggle_quiet(app),
        // This week's.
        "recap" => recap::open(app, String::new()),
        // The page knows where to cut the pet, so it does the tucking in (`set_peek`).
        "peek" => {
            if let Some(w) = main_window(app) {
                if edges::peeking().is_some() {
                    w.emit_to("main", "peek", None::<edges::Side>).or_log("emit peek");
                } else if let Some(side) = edges::side_for(&w) {
                    w.emit_to("main", "peek", Some(side)).or_log("emit peek");
                } else {
                    // No side to hide behind here (other monitors or the taskbar on both).
                    w.emit_to("main", "peek-none", ()).or_log("emit peek-none");
                }
            }
        }
        "settings" => show_settings(app),
        _ => {}
    }
}

/// Left click toggles the pet, double click opens the settings.
///
/// Windows reports a double click as up, double-click, up. So a click only takes
/// effect once the double-click interval has passed without another tray event,
/// and the "up" that ends a double click is dropped.
fn on_tray_event(app: &AppHandle, event: TrayIconEvent) {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    static LAST_DOUBLE: Mutex<Option<Instant>> = Mutex::new(None);
    let interval = sysmon::double_click_time();

    match event {
        TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => {
            SEQ.fetch_add(1, Ordering::SeqCst);
            *LAST_DOUBLE.locked() = Some(Instant::now());
            show_settings(app);
        }
        TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => {
            if LAST_DOUBLE.locked().is_some_and(|t| t.elapsed() < interval) {
                return;
            }
            let seq = SEQ.fetch_add(1, Ordering::SeqCst) + 1;
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(interval);
                if SEQ.load(Ordering::SeqCst) == seq {
                    toggle_visible(&app);
                    refresh_tray(&app);
                }
            });
        }
        _ => {}
    }
}

/// Resize for a new config, keeping the pet's bottom-center where it was.
fn resize_anchored(w: &WebviewWindow, old: &Config, new: &Config) {
    move_anchored(w, (window_size(old), Layout::of(old)), (window_size(new), Layout::of(new)));
}

/// From one window size and layout to another, the pet's bottom-center staying put.
fn move_anchored(w: &WebviewWindow, old: (LogicalSize<f64>, Layout), new: (LogicalSize<f64>, Layout)) {
    edges::widened((new.0.width - old.0.width) / 2.0);
    let scale = w.scale_factor().unwrap_or(1.0);
    if let Ok(pos) = w.outer_position() {
        let x = pos.x + half_shift(old.0.width, new.0.width, scale);
        let y = pos.y as f64 + feet(old.1, scale) - feet(new.1, scale);
        w.set_size(new.0).or_log("resize the window");
        w.set_position(PhysicalPosition::new(x, y.round() as i32)).or_log("move the resized window");
    }
    edges::resized(w);
}

/// How far right (physical px) the window's left edge goes for its middle to stay put, from
/// `from` to `to` px wide (logical). Each width is first made the whole number of pixels the
/// window gets, and halved on its own, so that going back is the same distance the other way:
/// rounding half of the difference would take the pet a pixel further over each time.
fn half_shift(from: f64, to: f64, scale: f64) -> i32 {
    let px = |w: f64| LogicalSize::new(w, 0.0).to_physical::<i32>(scale).width;
    px(from) / 2 - px(to) / 2
}

/// From the page: the room the bubble on show takes above the pet (`px`, logical, 0 for
/// none). The room for bubbles grows for one taller than it, as far as the screen shows
/// (`grown`), and goes back once it's gone. The pet stays where it is.
#[tauri::command]
fn set_bubble_need(px: f64, window: WebviewWindow, state: State<'_, AppState>) {
    // Not while the pet is dragged: the system's move loop goes on from the window's rect
    // as it was, and would cut it short or let the pet jump. The page asks again when
    // it's dropped.
    if state.dragging.load(Ordering::SeqCst) {
        return;
    }
    let cfg = state.config.locked().clone();
    let old = Layout::of(&cfg);
    // The pet stays put as the room grows, so where the work area is from its top and
    // from under its status line doesn't change with it.
    let most =
        edges::work_span(&window).map_or(f64::INFINITY, |(top, bottom)| (old.room - top).max(bottom - old.room - old.size - LABEL_SPACE));
    let extra = grown(extra_room(), px, base_room(&cfg), most);
    let before = window_size(&cfg);
    if EXTRA_ROOM.swap(extra.to_bits(), Ordering::SeqCst) != extra.to_bits() {
        move_anchored(&window, (before, old), (window_size(&cfg), Layout::of(&cfg)));
    }
}

/// From the page: the room the biggest box of a reply takes on this screen (logical px), above
/// the pet and across. The page says so as it starts and on another screen, whether or not the
/// chat is on: the window has that room only while it is. The pet stays where it is.
#[tauri::command]
fn set_chat_room(high: f64, wide: f64, window: WebviewWindow, state: State<'_, AppState>) {
    // As above.
    if state.dragging.load(Ordering::SeqCst) {
        return;
    }
    let cfg = state.config.locked().clone();
    let before = (window_size(&cfg), Layout::of(&cfg));
    CHAT_ROOM.store(heightened(high).to_bits(), Ordering::SeqCst);
    CHAT_WIDTH.store(widened(wide).to_bits(), Ordering::SeqCst);
    let after = window_size(&cfg);
    if after != before.0 {
        move_anchored(&window, before, (after, Layout::of(&cfg)));
    }
}

fn place_initially(w: &WebviewWindow, cfg: &Config) {
    w.set_size(window_size(cfg)).or_log("size the pet");
    if let (Some(x), Some(y)) = (cfg.x, cfg.y) {
        let scale = w.scale_factor().unwrap_or(1.0);
        let size = window_size(cfg).to_physical::<i32>(scale);
        // Saved for a window of another width (older versions' was 340 px, or the pet and
        // 40 px): moved by half the difference, so the pet stays where it was.
        let saved = cfg.width.unwrap_or_else(|| (cfg.size as f64 + 40.0).max(340.0));
        let x = x + ((saved - window_size(cfg).width) * scale / 2.0).round() as i32;
        let (px, py) = on_pet(Layout::of(cfg), x, y, size.width, scale);
        let on_screen = w.available_monitors().unwrap_or_default().iter().any(|m| {
            let (p, s) = (m.position(), m.size());
            px >= p.x && py >= p.y && px < p.x + s.width as i32 && py < p.y + s.height as i32
        });
        if on_screen {
            w.set_position(PhysicalPosition::new(x, y)).or_log("place the pet where it was");
            return;
        }
    }
    if let Ok(Some(m)) = w.primary_monitor() {
        let area = m.work_area();
        let size = window_size(cfg).to_physical::<i32>(m.scale_factor());
        let x = area.position.x + area.size.width as i32 - size.width - 24;
        // The status line just above the bottom of the work area.
        let y = area.position.y + area.size.height as i32
            - (feet(Layout::of(cfg), m.scale_factor()) + LABEL_SPACE * m.scale_factor()).round() as i32;
        w.set_position(PhysicalPosition::new(x, y)).or_log("place the pet");
    }
}

/// Folders watched out of the box: Desktop, Downloads, Documents and Pictures\Screenshots.
fn default_folders(app: &AppHandle) -> Vec<String> {
    let p = app.path();
    [p.desktop_dir(), p.download_dir(), p.document_dir(), p.picture_dir().map(|d| d.join("Screenshots"))]
        .into_iter()
        .flatten()
        .filter(|d| d.is_dir())
        .map(|d| d.to_string_lossy().into_owned())
        .collect()
}

/// Hides the pet while a full-screen game or video has its monitor, and brings it
/// back afterwards. A pet the user hid themselves stays hidden.
fn step_aside(app: &AppHandle, st: &AppState, w: &WebviewWindow) {
    // Copied out: asking for the window's position off the main thread waits for the
    // main thread, which may be waiting for the config (a move).
    let (exclude, layout) = {
        let cfg = st.config.locked();
        (cfg.hide_in_fullscreen.then(|| cfg.fullscreen_exclude.clone()), Layout::of(&cfg))
    };
    let covered = exclude.is_some_and(|exclude| {
        w.outer_position().ok().zip(w.outer_size().ok()).is_some_and(|(p, s)| {
            let (x, y) = on_pet(layout, p.x, p.y, s.width as i32, w.scale_factor().unwrap_or(1.0));
            sysmon::fullscreen_at(x, y, &exclude)
        })
    });
    // Going by what is actually on screen, so that a pet that something else showed
    // again while its monitor is still taken hides again.
    let show = if covered && w.is_visible().unwrap_or(false) {
        false
    } else if !covered && st.stepped_aside.load(Ordering::SeqCst) {
        true
    } else {
        return;
    };
    // Both ways go straight to the system rather than through hide() / show(): those
    // record the user's own choice, and show() would take the keyboard focus from
    // whatever the user has just switched to.
    #[cfg(windows)]
    if let Ok(hwnd) = w.hwnd() {
        sysmon::set_shown(hwnd.0 as _, show);
    }
    st.stepped_aside.store(!show, Ordering::SeqCst);
    tell_shown(app, show);
    refresh_tray(app);
}

/// How often the cursor is looked at: often while it is near the pet, rarely otherwise.
const POLL_NEAR: Duration = Duration::from_millis(40);
const POLL_FAR: Duration = Duration::from_millis(200);
/// "Near" is within this many logical pixels of the pet's window.
const NEAR_MARGIN: f64 = 200.0;

/// Watches the cursor and toggles click-through so only the pet and its bubbles
/// catch the mouse. Also notices the end of a drag and flushes the config to disk.
fn spawn_background_loop(app: AppHandle) {
    std::thread::spawn(move || {
        let Some(w) = main_window(&app) else { return };
        // Where the cursor is relative to the window, and the window's size, in
        // logical pixels; None while the window is hidden.
        #[cfg(windows)]
        let pointer = {
            let hwnd = w.hwnd().map_or(std::ptr::null_mut(), |h| h.0);
            move || sysmon::cursor_in(hwnd)
        };
        #[cfg(not(windows))]
        let pointer = || {
            if !w.is_visible().unwrap_or(false) {
                return None;
            }
            let (cur, pos, size) = (w.cursor_position().ok()?, w.outer_position().ok()?, w.outer_size().ok()?);
            let scale = w.scale_factor().ok()?;
            let px = |n: f64| n / scale;
            Some((px(cur.x - pos.x as f64), px(cur.y - pos.y as f64), px(size.width as f64), px(size.height as f64)))
        };

        let st = app.state::<AppState>();
        let mut through: Option<bool> = None;
        // The last switch of click-through failed, and the log says so already.
        let mut through_failed = false;
        // Where the pet would look for the cursor, as last told to the page.
        let mut gazed: Option<gaze::Gaze> = None;
        let mut nap = POLL_NEAR;
        let mut saved = Instant::now();
        loop {
            std::thread::sleep(nap);
            if saved.elapsed() >= Duration::from_secs(2) {
                saved = Instant::now();
                if st.dirty.swap(false, Ordering::SeqCst) {
                    st.save();
                }
                memory::flush();
                recap::flush();
                collection::flush(false);
            }
            let dragging = st.dragging.load(Ordering::SeqCst);
            if dragging && !sysmon::left_button_down() {
                st.dragging.store(false, Ordering::SeqCst);
                app.emit("drag-end", ()).or_log("emit drag-end");
                // It may have been dropped on a monitor that something full-screen has.
                step_aside(&app, &st, &w);
            }
            let Some((x, y, width, height)) = pointer() else {
                nap = POLL_FAR;
                gazed = None;
                continue;
            };
            if let Some(body) = edges::body() {
                let g = gaze::look(x, y, body, gazed.is_some_and(|g| g.near));
                if gazed != Some(g) {
                    gazed = Some(g);
                    w.emit_to("main", "gaze", g).or_log("emit gaze");
                }
            }
            let inside = st.hit_rects.locked().iter().any(|r| x >= r[0] && y >= r[1] && x <= r[0] + r[2] && y <= r[1] + r[3]);
            if through != Some(!inside) {
                // Files may be what the cursor brings: ready for them before it is caught.
                #[cfg(windows)]
                if inside {
                    let pet = w.clone();
                    app.run_on_main_thread(move || drops::cover(&pet)).or_log("get ready for files");
                }
                // Not done: tried again the next time round, the cursor where it is; said in
                // the log once, not at every turn while it keeps failing.
                match w.set_ignore_cursor_events(!inside) {
                    Ok(()) => {
                        through = Some(!inside);
                        through_failed = false;
                        // Click-through from here on, the page may never see the cursor leave
                        // what it is on: told, it can stop showing what goes with the cursor.
                        if !inside {
                            w.emit_to("main", "cursor-out", ()).or_log("emit cursor-out");
                        }
                    }
                    Err(e) if !through_failed => {
                        through_failed = true;
                        log::error(format_args!("let clicks through or not: {e}"));
                    }
                    Err(_) => {}
                }
            }
            let near = x > -NEAR_MARGIN && y > -NEAR_MARGIN && x < width + NEAR_MARGIN && y < height + NEAR_MARGIN;
            nap = if near || dragging { POLL_NEAR } else { POLL_FAR };
        }
    });
}

/// What the pet put into other programs' settings, taken out again: for the uninstaller
/// (installer/hooks.nsh), which runs the exe with `--uninstall`. Its own folder, with the
/// settings and what it remembers, stays.
fn clean_up() {
    let Some(dir) = std::env::home_dir().map(|h| h.join(".clawd-pet")) else { return };
    log::init(&dir);
    quota::clean_up(&dir).or_log("put the status line back");
    // Only a file with our hooks in it is written.
    if hooks::is_installed() {
        hooks::uninstall().or_log("take out the hooks");
    }
    git::uninstall(&dir.join("git-trace")).or_log("take out the git settings");
}

/// Has the pages in it, so there is one of it only.
fn context() -> tauri::Context {
    tauri::generate_context!()
}

fn main() {
    if std::env::args().any(|a| a == "--uninstall") {
        return clean_up();
    }
    // Run only to take the text out of a PDF for the pet that is running.
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some(ai::pictures::SERVE_WRITTEN) {
        return ai::pictures::serve_written();
    }
    // Before there is a window, whose page would go on without the rest, or a port for Claude
    // Code's hooks to wait on.
    while let Some(file) = std::env::home_dir().and_then(|home| store::held(&home.join(".clawd-pet"))) {
        let dialog = rfd::MessageDialog::new().set_title("Clawd Pet").set_description(store::unreadable(&file));
        if dialog.set_buttons(rfd::MessageButtons::OkCancel).show() != rfd::MessageDialogResult::Ok {
            return;
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            get_config,
            set_config,
            set_hit_rects,
            get_edges,
            focus_claude,
            claude_answer,
            chime,
            ai_test,
            ai_usage,
            drag_started,
            quit_now,
            set_peek,
            resolve_permission,
            permission_hotkeys,
            hotkeys_pause,
            hotkey_check,
            menu_items,
            menu_pick,
            set_bubble_need,
            set_chat_room,
            hooks_installed,
            hooks_set,
            quota_get,
            claude_running,
            statusline_get,
            statusline_set,
            autostart_get,
            autostart_set,
            update_get,
            update_check,
            update_idle,
            update_install,
            open_settings,
            pick_folder,
            pick_program,
            git_watch_get,
            git_watch_set,
            ai_providers,
            ai_personas,
            ai_prompts,
            ai_chat,
            ai_files,
            ai_files_gone,
            ai_picture,
            ai_picture_get,
            site_icon,
            copied_files,
            ai_cancel,
            ai_models,
            ai_key_page,
            ai_keys,
            ai_key_set,
            open_link,
            open_data_folder,
            open_log,
            chat_focus,
            memory_event,
            memory_reflect,
            memory_dream,
            memory_topic,
            memory_get,
            memory_edit,
            memory_unchange,
            memory_change,
            recap_event,
            recap_get,
            recap_card,
            recap_open,
            tokens_get,
            collection::collection_known,
            collection::collection_seen,
            collection::collection_cheered,
            collection::collection_get,
            collection::collection_visit
        ])
        .setup(|app| {
            // The port doubles as a single-instance lock.
            let Ok(listener) = server::bind() else {
                eprintln!("clawd-pet: port {} busy, another instance is probably running", server::PORT);
                std::process::exit(0);
            };
            let handle = app.handle().clone();
            // Our files live under the user profile, not AppData: Claude Desktop runs Claude
            // Code in an MSIX container that redirects AppData writes, so a pet started from
            // there (`npm run dev`) would get a config of its own, and git run from there
            // would report to a folder the pet never sees. The user profile itself is shared.
            let data_dir = app.path().home_dir()?.join(".clawd-pet");
            std::fs::create_dir_all(&data_dir).or_log("create the data folder");
            log::init(&data_dir);
            let config_path = data_dir.join("config.json");
            let presets: Vec<(&str, &str)> = ai::PERSONAS.iter().map(|p| (p.id, p.prompt)).collect();
            let mut cfg = Config::load(&config_path, &presets);
            secrets::load_bindings(&data_dir);
            if cfg.sys.folders.is_none() {
                cfg.sys.folders = Some(default_folders(&handle));
                cfg.save(&config_path);
            }
            let config = Arc::new(Mutex::new(cfg.clone()));
            // Before anything writes hooks or the relay, which carry it.
            token::init(&data_dir);
            hooks::upgrade();
            memory::load(data_dir.join("memory"), config.clone());
            ai::usage::load(data_dir.join("usage.json"));
            quota::init(handle.clone(), data_dir.clone());
            quota::refresh_relay();
            collection::load(data_dir.join("collection.json"));
            recap::load(data_dir.join("recap.json"));
            tokens::load(data_dir.join("tokens.json"));
            let shared = Arc::new(Shared::default());
            shared.bubbles.store(cfg.bubbles, Ordering::SeqCst);
            transcript::show_replies(cfg.replies);
            let events = sysmon::Events::new(handle.clone());
            let git_trace = data_dir.join("git-trace");
            std::fs::create_dir_all(&git_trace).or_log("create the git-trace folder");
            git::clear(&git_trace);
            app.manage(AppState {
                config: config.clone(),
                config_path,
                shared: shared.clone(),
                events: events.clone(),
                watcher: Mutex::new(None),
                downloads: app.path().download_dir().ok(),
                git_trace,
                hit_rects: Mutex::new(Vec::new()),
                dragging: AtomicBool::new(false),
                dirty: AtomicBool::new(false),
                stepped_aside: AtomicBool::new(false),
            });
            app.state::<AppState>().rewatch();
            autostart::refresh();
            update::init(&data_dir, save_all);
            update::spawn(handle.clone(), {
                let config = config.clone();
                move || config.locked().auto_update
            });
            sysmon::spawn_poller(events.clone(), config.clone());
            transcript::init(handle.clone());
            hotkeys::start(handle.clone(), &cfg.hotkeys);
            server::serve(listener, handle.clone(), shared);

            let w = main_window(&handle).expect("main window");
            place_initially(&w, &cfg);
            edges::restore(cfg.peek);
            edges::install(&handle, &w);
            // The one show() (everywhere else it is sysmon::set_shown): tao has to note the
            // window as shown. Made hidden (tauri.conf.json), it would otherwise hide it again
            // at whatever next changes the window's flags, which the cursor loop's first
            // switch of click-through does, and the pet would be gone as it starts.
            w.show()?;

            TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().expect("icon"))
                .tooltip("Clawd Pet")
                .menu(&build_menu(&handle, false)?)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, e| on_tray_event(tray.app_handle(), e))
                .build(app)?;

            spawn_background_loop(handle.clone());
            sysmon::watch_foreground(events, config, move || {
                if let Some(w) = main_window(&handle) {
                    step_aside(&handle, &handle.state::<AppState>(), &w);
                }
            });
            Ok(())
        })
        .on_menu_event(|app, e| on_menu(app, e.id().as_ref()))
        .on_window_event(|window, event| {
            // Closed while taking a new hotkey.
            if window.label() == "settings" && matches!(event, tauri::WindowEvent::Destroyed) {
                hotkeys::pause(false);
            }
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::Moved(p) = event {
                let st = window.state::<AppState>();
                let scale = window.scale_factor().unwrap_or(1.0);
                let mut cfg = st.config.locked();
                // Where it would be without the room for the chat's bigger boxes and a tall
                // bubble, which the window starts without.
                let width = window_width(&cfg, ROOM_WIDTH);
                cfg.x = Some(p.x + half_shift(window_size(&cfg).width, width, scale));
                cfg.y = Some(p.y + ((bubble_room(&cfg) - start_room(&cfg)) * scale).round() as i32);
                cfg.width = Some(width);
                st.dirty.store(true, Ordering::SeqCst);
            }
            if let Some(w) = main_window(window.app_handle()) {
                // A DPI change is fitted in edges.rs, after tao has moved the window.
                if let tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) = event {
                    edges::tell(&w);
                }
            }
        })
        .run(context())
        .expect("error while running clawd-pet");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quit_now_only_from_the_pet_while_leaving() {
        assert!(takes_quit_now("main", true));
        assert!(!takes_quit_now("main", false));
        assert!(!takes_quit_now("settings", true));
    }

    #[test]
    fn room_grows_in_steps_for_a_tall_bubble() {
        assert_eq!(grown(0.0, 150.0, 210.0, 800.0), 0.0);
        assert_eq!(grown(0.0, 211.0, 210.0, 800.0), 40.0);
        assert_eq!(grown(0.0, 500.0, 210.0, 800.0), 320.0);
        // Gone, or never there.
        assert_eq!(grown(320.0, 0.0, 210.0, 800.0), 0.0);
        assert_eq!(grown(320.0, f64::NAN, 210.0, 800.0), 0.0);
    }

    #[test]
    fn room_gets_wider_for_a_wide_bubble() {
        for none in [0.0, 300.0, ROOM_WIDTH, f64::NAN] {
            assert_eq!(widened(none).to_bits(), 0.0f64.to_bits());
        }
        assert_eq!(widened(ROOM_WIDTH + 500.0), 500.0);
        assert_eq!(widened(f64::INFINITY), EXTRA_WIDTH_MAX);
        // With the body against a side of the screen, that much is still on it.
        let cfg = Config::default();
        let (size, width) = (cfg.size as f64, window_width(&cfg, ROOM_WIDTH + 500.0));
        assert_eq!(width / 2.0 + BODY_SHARE * size / 2.0, ROOM_WIDTH + 500.0);
    }

    #[test]
    fn the_chat_has_room_for_its_biggest_box_in_whole_pixels() {
        let start = BUBBLE_SPACE + CHAT_SPACE;
        for none in [0.0, 200.0, start, f64::NAN] {
            assert_eq!(heightened(none).to_bits(), 0.0f64.to_bits());
        }
        assert_eq!(heightened(start + 1.0), ROOM_STEP);
        assert_eq!(heightened(f64::INFINITY), EXTRA_MAX);
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25] {
            for high in [466.0, 568.0, 910.0, 1404.0] {
                assert!(start + heightened(high) >= high);
                assert_eq!((heightened(high) * scale).fract(), 0.0, "{scale} {high}");
            }
        }
    }

    #[test]
    fn wider_and_back_leaves_the_pet_where_it_was() {
        let cfg = Config::default();
        let base = window_width(&cfg, ROOM_WIDTH);
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for extra in [0.0, 1.0, 199.0, 286.0, 333.0, EXTRA_WIDTH_MAX] {
                let wide = window_width(&cfg, ROOM_WIDTH + extra);
                let (out, back) = (half_shift(base, wide, scale), half_shift(wide, base, scale));
                assert_eq!(out + back, 0, "{scale} {extra}");
                // What is saved while wide is where it went from.
                let x = 100 + out;
                assert_eq!(x + half_shift(wide, base, scale), 100, "{scale} {extra}");
            }
        }
    }

    #[test]
    fn room_shrinks_only_by_more_than_a_step() {
        assert_eq!(grown(320.0, 480.0, 210.0, 800.0), 320.0);
        assert_eq!(grown(320.0, 440.0, 210.0, 800.0), 240.0);
        assert_eq!(grown(40.0, 100.0, 210.0, 800.0), 0.0);
    }

    #[test]
    fn room_grows_no_more_than_the_screen_shows() {
        // A 1080p screen at 150%: 720 px of work area, with the pet in the middle of it.
        assert_eq!(grown(0.0, 2000.0, 210.0, 250.0), 40.0);
        assert_eq!(grown(0.0, 2000.0, 320.0, 250.0), 0.0);
        assert_eq!(grown(0.0, 5000.0, 210.0, f64::INFINITY), EXTRA_MAX);
        // The pet moved to where less shows: down to that, even by less than a step.
        assert_eq!(grown(320.0, 2000.0, 210.0, 500.0), 290.0);
    }
}
