//! The app's state shared by every window and thread (`AppState`), and putting a new
//! config in place: from the settings page, or the few settings the chat may change.

use crate::config::Config;
use crate::lock::Locked;
use crate::log::OrLog;
use crate::server::Shared;
use crate::shown::step_aside;
use crate::tray::refresh_tray;
use notify::RecommendedWatcher;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

const SIZE_RANGE: (u32, u32) = (120, 360);

pub struct AppState {
    pub config: Arc<Mutex<Config>>,
    pub config_path: PathBuf,
    pub shared: Arc<Shared>,
    pub events: crate::sysmon::Events,
    pub watcher: Mutex<Option<RecommendedWatcher>>,
    pub downloads: Option<PathBuf>,
    /// Where git reports the commands it runs, once the user has turned that on.
    pub git_trace: PathBuf,
    /// Interactive regions (x, y, w, h) in logical px; everything else is click-through.
    pub hit_rects: Mutex<Vec<[f64; 4]>>,
    /// The user is dragging the pet around.
    pub dragging: AtomicBool,
    pub dirty: AtomicBool,
    /// The pet hid itself because something full-screen took over its monitor.
    pub stepped_aside: AtomicBool,
}

impl AppState {
    /// Not under the config's lock: the window's moves wait for that one, and a write
    /// waits for the disk. One at a time, so that the newest comes last. False if it didn't
    /// go through: the next round of saving tries again.
    pub fn save(&self) -> bool {
        static SAVING: Mutex<()> = Mutex::new(());
        let _saving = SAVING.locked();
        let config = self.config.locked().clone();
        let saved = config.save(&self.config_path);
        if !saved {
            self.dirty.store(true, Ordering::SeqCst);
        }
        saved
    }

    /// One at a time, each reading the config as it is by then: the first runs on a thread of
    /// its own as the pet starts, and the settings may change meanwhile.
    pub fn rewatch(&self) {
        static REWATCHING: Mutex<()> = Mutex::new(());
        let _one = REWATCHING.locked();
        let cfg = self.config.locked().clone();
        let watcher = crate::sysmon::watch(&self.events, &cfg, self.downloads.clone(), &self.git_trace);
        *self.watcher.locked() = watcher;
    }
}

pub fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

/// Makes the pet's window, as tauri.conf.json has it (`"create": false` there, so that it is
/// made here): kept to its own pages, as the settings window is, since it shows what models
/// write. A link it doesn't catch goes to the browser, not over the pet.
#[allow(dead_code)] // TEMP bisect
pub fn make_main_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let config = app.config().app.windows.iter().find(|w| w.label == "main").cloned().ok_or(tauri::Error::WindowNotFound)?;
    tauri::WebviewWindowBuilder::from_config(app, &config)?
        .on_navigation(crate::shell::own_page)
        .on_new_window(crate::shell::no_new_window)
        .build()
}

// ---------- commands ----------

#[tauri::command]
pub fn get_config(state: State<AppState>) -> Config {
    state.config.locked().clone()
}

/// Off the main thread, as the other commands that write a file: it waits for the disk.
#[tauri::command(async)]
/// In place whether or not it went to disk; the page says so when it didn't, which a save
/// every couple of seconds tries again meanwhile.
pub fn set_config(config: Config, app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if apply_config(&app, &state, config, false) {
        Ok(())
    } else {
        Err("写不进 config.json（可能被杀毒软件或同步程序占着），隔几秒会自己再试".into())
    }
}

/// Puts a new config in place: the settings page's, or one the chat changed. The page
/// hears of it only for the chat's (`settings`): it has what it saved itself. Whether it was
/// written to disk.
pub fn apply_config(app: &AppHandle, state: &AppState, mut config: Config, settings: bool) -> bool {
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
    crate::transcript::show_replies(config.replies);
    crate::hotkeys::configure(&config.hotkeys);
    if let Some(w) = main_window(app) {
        crate::layout::refit(&w, &config);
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
        tauri::async_runtime::spawn(crate::update::check(app.clone()));
    }
    let saved = state.save();
    if settings { app.emit("config", config) } else { app.emit_to("main", "config", config) }.or_log("emit config");
    if let Some(w) = main_window(app) {
        step_aside(app, state, &w);
    }
    saved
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
    // Not written is tried again in a couple of seconds; the change is in place either way.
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
