//! The pet's window: how big it is (room for bubbles above the pet and under its status
//! line, the pet, its status line), where it goes, and keeping the pet where it is as the
//! window grows or shrinks. docs/dev/window.md has the why.

use crate::config::Config;
use crate::lock::Locked;
use crate::log::OrLog;
use crate::state::AppState;
use crate::tray::refresh_tray;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, State, WebviewWindow};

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
#[derive(Clone, Copy, PartialEq)]
pub struct Layout {
    size: f64,
    room: f64,
}

impl Layout {
    pub fn of(cfg: &Config) -> Self {
        Self { size: cfg.size as f64, room: bubble_room(cfg) }
    }
}

/// How far down the window (physical px) the bottom of the pet's drawing is.
fn feet(l: Layout, scale: f64) -> f64 {
    (l.room + l.size) * scale
}

/// A point on the pet's body (physical px) for a window at (x, y) `width` wide: across
/// the middle, a little above its feet.
pub fn on_pet(l: Layout, x: i32, y: i32, width: i32, scale: f64) -> (i32, i32) {
    (x + width / 2, y + (feet(l, scale) - 36.0 * scale).round() as i32)
}

/// `body`: where the pet itself is, which is kept on the screen (edges.rs).
#[tauri::command]
pub fn set_hit_rects(rects: Vec<[f64; 4]>, body: [f64; 4], window: WebviewWindow, state: State<AppState>) {
    *state.hit_rects.locked() = rects;
    crate::edges::set_body(&window, body);
}

/// How much of the pet's window is off its screen on each side.
#[tauri::command]
pub fn get_edges(window: WebviewWindow) -> crate::edges::Edges {
    crate::edges::current(&window)
}

#[tauri::command]
pub fn drag_started(app: AppHandle, state: State<AppState>) {
    state.dragging.store(true, Ordering::SeqCst);
    // Dragged out of peeking at a side of the screen.
    crate::edges::drag_started();
    if state.config.locked().peek.take().is_some() {
        state.dirty.store(true, Ordering::SeqCst);
        refresh_tray(&app);
    }
}

/// Tucks the pet behind `side` of the screen, the screen's edge at `cut` (logical px
/// from the window's left), or brings it back out with no side. Remembered across
/// restarts. False if it can't tuck in there.
#[tauri::command]
pub fn set_peek(side: Option<crate::edges::Side>, cut: f64, window: WebviewWindow, app: AppHandle, state: State<AppState>) -> bool {
    let ok = crate::edges::peek(&window, side, cut);
    let now = crate::edges::peeking();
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

/// Lets the chat's text box take the keyboard.
#[tauri::command]
pub fn chat_focus(window: WebviewWindow) {
    window.set_focus().or_log("focus the chat");
}

/// The size and layout the window was last given (`place_initially`, `refit`); None before it
/// is placed.
static FITTED: Mutex<Option<(LogicalSize<f64>, Layout)>> = Mutex::new(None);

/// The one way the window's size changes once it is placed: to what `cfg` and the room asked
/// for now (`EXTRA_ROOM`, `CHAT_ROOM`, `CHAT_WIDTH`) come to, the pet's bottom-center staying
/// put. A new config (settings, on a thread of their own), a bubble and the chat's room (the
/// page's commands, on the main thread) may all come at once: one at a time, each from the
/// size the window was last given rather than one it works out for itself from what it read,
/// which another may have changed meanwhile. Whoever comes last fits the window to all of it.
///
/// Only on the main thread (the page's commands are; `apply_config` hands it there): asking
/// for the window's position and scale off it waits for the main thread, which may itself be
/// waiting for `FITTED` in a command, and the pet would hang.
pub fn refit(w: &WebviewWindow, cfg: &Config) {
    let mut fitted = FITTED.locked();
    let Some(old) = *fitted else { return };
    let new = (window_size(cfg), Layout::of(cfg));
    if new != old && move_anchored(w, old, new) {
        *fitted = Some(new);
    }
}

/// From one window size and layout to another, the pet's bottom-center staying put. False
/// if the window's place couldn't be read: nothing changed, and the size it has is the old one.
fn move_anchored(w: &WebviewWindow, old: (LogicalSize<f64>, Layout), new: (LogicalSize<f64>, Layout)) -> bool {
    let scale = w.scale_factor().unwrap_or(1.0);
    let Some(pos) = w.outer_position().or_log("read where the window is, to resize it") else { return false };
    crate::edges::widened((new.0.width - old.0.width) / 2.0);
    let x = pos.x + half_shift(old.0.width, new.0.width, scale);
    let y = pos.y as f64 + feet(old.1, scale) - feet(new.1, scale);
    w.set_size(new.0).or_log("resize the window");
    w.set_position(PhysicalPosition::new(x, y.round() as i32)).or_log("move the resized window");
    crate::edges::resized(w);
    true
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
pub fn set_bubble_need(px: f64, window: WebviewWindow, state: State<'_, AppState>) {
    // Not while the pet is dragged: the system's move loop goes on from the window's rect
    // as it was, and would cut it short or let the pet jump. The page asks again when
    // it's dropped.
    if state.dragging.load(Ordering::SeqCst) {
        return;
    }
    let cfg = state.config.locked().clone();
    let now = Layout::of(&cfg);
    // The pet stays put as the room grows, so where the work area is from its top and
    // from under its status line doesn't change with it.
    let most = crate::edges::work_span(&window)
        .map_or(f64::INFINITY, |(top, bottom)| (now.room - top).max(bottom - now.room - now.size - LABEL_SPACE));
    let extra = grown(extra_room(), px, base_room(&cfg), most);
    EXTRA_ROOM.store(extra.to_bits(), Ordering::SeqCst);
    refit(&window, &cfg);
}

/// From the page: the room the biggest box of a reply takes on this screen (logical px), above
/// the pet and across. The page says so as it starts and on another screen, whether or not the
/// chat is on: the window has that room only while it is. The pet stays where it is.
#[tauri::command]
pub fn set_chat_room(high: f64, wide: f64, window: WebviewWindow, state: State<'_, AppState>) {
    // As above.
    if state.dragging.load(Ordering::SeqCst) {
        return;
    }
    CHAT_ROOM.store(heightened(high).to_bits(), Ordering::SeqCst);
    CHAT_WIDTH.store(widened(wide).to_bits(), Ordering::SeqCst);
    let cfg = state.config.locked().clone();
    refit(&window, &cfg);
}

pub fn place_initially(w: &WebviewWindow, cfg: &Config) {
    *FITTED.locked() = Some((window_size(cfg), Layout::of(cfg)));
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

/// The pet's window moved to `p`: where it is saved for, which is where it would be without
/// the room for the chat's bigger boxes and a tall bubble, which the window starts without.
/// Not while it is tucked behind a side of the screen: sliding out from there under the cursor
/// and back is no move to save, at every hover. Where it was before it tucked in is kept,
/// with the side (`config.peek`), and it is tucked in again from there as it starts.
pub fn moved(window: &tauri::Window, p: PhysicalPosition<i32>) {
    if crate::edges::peeking().is_some() {
        return;
    }
    let st = window.state::<AppState>();
    let scale = window.scale_factor().unwrap_or(1.0);
    let mut cfg = st.config.locked();
    // As big as it was last made; worked out again while that is being changed (not waited
    // for, under the config's lock).
    let (size, layout) = FITTED.try_lock().ok().and_then(|f| *f).unwrap_or_else(|| (window_size(&cfg), Layout::of(&cfg)));
    let width = window_width(&cfg, ROOM_WIDTH);
    cfg.x = Some(p.x + half_shift(size.width, width, scale));
    cfg.y = Some(p.y + ((layout.room - start_room(&cfg)) * scale).round() as i32);
    cfg.width = Some(width);
    st.dirty.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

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
