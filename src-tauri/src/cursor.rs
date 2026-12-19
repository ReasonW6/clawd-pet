//! The cursor loop: click-through only off the pet and its bubbles, where the pet looks,
//! and the end of a drag. Saving what changed every couple of seconds is a loop of its own
//! (`spawn_saver`), so that a slow disk doesn't hold up click-through.

use crate::lock::Locked;
use crate::log::OrLog;
use crate::shown::step_aside;
use crate::state::{main_window, AppState};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// How often the cursor is looked at: often while it is near the pet, rarely otherwise.
const POLL_NEAR: Duration = Duration::from_millis(40);
const POLL_FAR: Duration = Duration::from_millis(200);
/// While the pet is hidden there is nothing to look at but the end of a drag, which can't be.
const POLL_HIDDEN: Duration = Duration::from_secs(1);
/// "Near" is within this many logical pixels of the pet's window.
const NEAR_MARGIN: f64 = 200.0;

/// Watches the cursor and toggles click-through so only the pet and its bubbles
/// catch the mouse. Also notices the end of a drag.
pub fn spawn_background_loop(app: AppHandle) {
    let looping = std::thread::spawn(move || {
        let Some(w) = main_window(&app) else { return };
        // Where the cursor is relative to the window, and the window's size, in
        // logical pixels; None while the window is hidden.
        #[cfg(windows)]
        let pointer = {
            let hwnd = w.hwnd().map_or(std::ptr::null_mut(), |h| h.0);
            move || crate::sysmon::cursor_in(hwnd)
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
        let mut gazed: Option<crate::gaze::Gaze> = None;
        let mut nap = POLL_NEAR;
        loop {
            // Woken early as the pet is shown again (`wake`).
            std::thread::park_timeout(nap);
            // The system's move loop ending says so first (edges.rs, WM_EXITSIZEMOVE); this is
            // for a drag the page started that the move loop never took up.
            let dragging = st.dragging.load(Ordering::SeqCst);
            if dragging && !crate::sysmon::main_button_down() {
                drag_ended(&app);
            }
            let Some((x, y, width, height)) = pointer() else {
                nap = POLL_HIDDEN;
                // Shown again, click-through is set afresh at once, wherever the cursor is.
                through = None;
                gazed = None;
                continue;
            };
            if let Some(body) = crate::edges::body() {
                let g = crate::gaze::look(x, y, body, gazed.is_some_and(|g| g.near));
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
                    app.run_on_main_thread(move || crate::drops::cover(&pet)).or_log("get ready for files");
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
                        crate::log::error(format_args!("let clicks through or not: {e}"));
                    }
                    Err(_) => {}
                }
            }
            let near = x > -NEAR_MARGIN && y > -NEAR_MARGIN && x < width + NEAR_MARGIN && y < height + NEAR_MARGIN;
            nap = if near || dragging { POLL_NEAR } else { POLL_FAR };
        }
    });
    LOOP.set(looping.thread().clone()).ok();
}

/// The pet was let go: the page hears so once, however the drag ended (the button let go,
/// Esc in the system's move loop).
pub fn drag_ended(app: &AppHandle) {
    let st = app.state::<AppState>();
    if !st.dragging.swap(false, Ordering::SeqCst) {
        return;
    }
    app.emit("drag-end", ()).or_log("emit drag-end");
    // It may have been dropped on a monitor that something full-screen has.
    if let Some(w) = main_window(app) {
        step_aside(app, &st, &w);
    }
}

/// The cursor loop's thread, to wake.
static LOOP: std::sync::OnceLock<std::thread::Thread> = std::sync::OnceLock::new();

/// Wakes the cursor loop from its nap.
pub fn wake() {
    if let Some(t) = LOOP.get() {
        t.unpark();
    }
}

/// Writes what changed every couple of seconds: the config (not while the pet is dragged:
/// once, where it is let go), what the pet remembers, the recap and the collection.
pub fn spawn_saver(app: AppHandle) {
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        loop {
            std::thread::sleep(SAVE_EVERY);
            if !st.dragging.load(Ordering::SeqCst) && st.dirty.swap(false, Ordering::SeqCst) {
                st.save();
            }
            crate::memory::flush();
            crate::recap::flush();
            crate::collection::flush(false);
        }
    });
}

/// How often what changed is written.
const SAVE_EVERY: Duration = Duration::from_secs(2);
