//! Showing and hiding the pet: by the user (the menu, the tray), and stepping aside for
//! something full-screen. Always straight to the system (`sysmon::set_shown`), then told to
//! the page (`tell_shown`).

use crate::layout::{on_pet, Layout};
use crate::lock::Locked;
use crate::log::OrLog;
use crate::state::{main_window, AppState};
use crate::tray::refresh_tray;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, WebviewWindow};

/// Shows the pet if it is hidden.
pub fn come_out(app: &AppHandle) {
    if main_window(app).is_some_and(|w| !w.is_visible().unwrap_or(true)) {
        toggle_visible(app);
        refresh_tray(app);
    }
}

pub fn toggle_visible(app: &AppHandle) {
    if let Some(w) = main_window(app) {
        let show = !w.is_visible().unwrap_or(false);
        // Straight to the system, as in step_aside: show() would take the keyboard focus,
        // and keys typed after it would go to the pet without the user looking.
        #[cfg(windows)]
        if let Ok(hwnd) = w.hwnd() {
            crate::sysmon::set_shown(hwnd.0 as _, show);
        }
        #[cfg(not(windows))]
        (if show { w.show() } else { w.hide() }).or_log("show or hide the pet");
        tell_shown(app, show);
    }
}

/// The page stops drawing while the pet is hidden; the webview wouldn't by itself.
/// Shown again, the cursor loop looks at once (it naps while the pet is hidden).
pub fn tell_shown(app: &AppHandle, shown: bool) {
    app.emit("shown", shown).or_log("emit shown");
    if shown {
        crate::cursor::wake();
    }
}

/// Hides the pet while a full-screen game or video has its monitor, and brings it
/// back afterwards. A pet the user hid themselves stays hidden.
pub fn step_aside(app: &AppHandle, st: &AppState, w: &WebviewWindow) {
    // Copied out: asking for the window's position off the main thread waits for the
    // main thread, which may be waiting for the config (a move).
    let (exclude, layout) = {
        let cfg = st.config.locked();
        (cfg.hide_in_fullscreen.then(|| cfg.fullscreen_exclude.clone()), Layout::of(&cfg))
    };
    let covered = exclude.is_some_and(|exclude| {
        w.outer_position().ok().zip(w.outer_size().ok()).is_some_and(|(p, s)| {
            let (x, y) = on_pet(layout, p.x, p.y, s.width as i32, w.scale_factor().unwrap_or(1.0));
            crate::sysmon::fullscreen_at(x, y, &exclude)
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
        crate::sysmon::set_shown(hwnd.0 as _, show);
    }
    st.stepped_aside.store(!show, Ordering::SeqCst);
    tell_shown(app, show);
    refresh_tray(app);
}
