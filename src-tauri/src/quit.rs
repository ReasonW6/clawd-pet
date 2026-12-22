//! Quitting: from the menu after a way of leaving, or at once; saving everything first.
//! And taking out what the pet put into other programs' settings, for the uninstaller.

use crate::log::OrLog;
use crate::state::{main_window, AppState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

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
    before_exit(app);
    app.exit(0);
}

/// Before the process ends, by quitting or for an update's installer: everything saved, and
/// what the pet registered with the shell taken out.
pub fn before_exit(app: &AppHandle) {
    save_all(app);
    crate::sysmon::leave();
}

/// The way of leaving has played out. Taken from the pet's own window only, and only after
/// the menu asked it to leave: no other page, and no other time, can quit the app.
#[tauri::command]
pub fn quit_now(window: WebviewWindow, app: AppHandle) {
    if takes_quit_now(window.label(), LEAVING.load(Ordering::SeqCst)) {
        quit(&app);
    }
}

fn takes_quit_now(label: &str, leaving: bool) -> bool {
    label == "main" && leaving
}

/// Everything kept in memory, to disk: before quitting, and before an update's installer.
pub fn save_all(app: &AppHandle) {
    // Each waiting first for a write the saving thread has under way.
    app.state::<AppState>().save();
    crate::memory::settle();
    crate::recap::settle();
    crate::collection::settle();
    crate::ai::usage::settle();
    crate::tokens::settle();
    crate::secrets::settle();
    crate::log::flush();
}

/// What the pet put into other programs' settings, taken out again: for the uninstaller
/// (installer/hooks.nsh), which runs the exe with `--uninstall`. Its own folder, with the
/// settings and what it remembers, stays.
pub fn clean_up() {
    let Some(dir) = std::env::home_dir().map(|h| h.join(".clawd-pet")) else { return };
    crate::log::init(&dir);
    crate::quota::clean_up(&dir).or_log("put the status line back");
    // Only a file with our hooks in it is written.
    if crate::hooks::state() != crate::hooks::HookState::Missing {
        crate::hooks::uninstall().or_log("take out the hooks");
    }
    crate::git::uninstall(&dir.join("git-trace")).or_log("take out the git settings");
}

/// "退出" from the menu: the pet on screen plays a way of leaving first (`quit_now`), unless
/// the menu asked once already.
pub fn from_menu(app: &AppHandle) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quit_now_only_from_the_pet_while_leaving() {
        assert!(takes_quit_now("main", true));
        assert!(!takes_quit_now("main", false));
        assert!(!takes_quit_now("settings", true));
    }
}
