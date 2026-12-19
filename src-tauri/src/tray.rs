//! The menus: the tray's and the pet's own (which the page draws), what their items do,
//! and the hour of quiet one of them starts.

use crate::lock::Locked;
use crate::log::OrLog;
use crate::settings_window::show_settings;
use crate::shown::{come_out, toggle_visible};
use crate::state::{main_window, AppState};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

/// Until when the pet keeps quiet (ms since 1970), from the menu: no scenes, chatter or
/// reactions of its own, no words over its head; requests from Claude still show.
static QUIET_UNTIL: AtomicU64 = AtomicU64::new(0);
const QUIET_MS: u64 = 60 * 60 * 1000;

pub fn epoch_ms() -> u64 {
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
    let peek = if crate::edges::peeking().is_some() { "从边上出来" } else { "躲到屏幕边上" };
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
pub fn menu_items(app: AppHandle) -> Vec<Option<serde_json::Value>> {
    menu_entries(&app, true).into_iter().map(|e| e.map(|(id, text)| serde_json::json!({ "id": id, "text": text }))).collect()
}

/// An item picked in the pet's own menu, as if from the tray's.
#[tauri::command]
pub fn menu_pick(id: String, app: AppHandle) {
    on_menu(&app, &id);
}

pub fn refresh_tray(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), build_menu(app, false)) {
        tray.set_menu(Some(menu)).or_log("refresh the tray menu");
    }
}

/// Brings Claude forward, if it runs. If not, the pet asks whether to open it, and where, with
/// both the desktop app and the command line there and neither remembered (`claude_answer`).
fn open_claude(app: &AppHandle) {
    let chosen = crate::handoff::End::parse(&app.state::<AppState>().config.locked().claude_end);
    match crate::handoff::way(chosen) {
        crate::handoff::Way::To(end) => crate::handoff::open(end),
        crate::handoff::Way::Ask(ends) => {
            come_out(app);
            app.emit_to("main", "claude-pick", ends).or_log("emit claude-pick");
        }
        crate::handoff::Way::Nowhere => {
            come_out(app);
            app.emit_to("main", "claude-none", ()).or_log("emit claude-none");
        }
    }
}

pub fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "quit" => crate::quit::from_menu(app),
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
        "recap" => crate::recap::open(app, String::new()),
        // The page knows where to cut the pet, so it does the tucking in (`set_peek`).
        "peek" => {
            if let Some(w) = main_window(app) {
                if crate::edges::peeking().is_some() {
                    w.emit_to("main", "peek", None::<crate::edges::Side>).or_log("emit peek");
                } else if let Some(side) = crate::edges::side_for(&w) {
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
    let interval = crate::sysmon::double_click_time();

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

/// The tray's icon, with its menu.
pub fn create(app: &tauri::App) -> tauri::Result<()> {
    let handle = app.handle();
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("icon"))
        .tooltip("Clawd Pet")
        .menu(&build_menu(handle, false)?)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, e| on_tray_event(tray.app_handle(), e))
        .build(app)?;
    Ok(())
}
