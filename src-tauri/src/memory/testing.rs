//! What the tests of memory's parts share: a store of their own, in a folder of its own.

use super::notes::{State, Store};
use crate::store;

pub const TODAY: &str = "2026-12-04";

pub fn store_in(name: &str) -> Store {
    let dir = std::env::temp_dir().join(format!("clawd-pet-memory-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Store { dir, state: State::default(), dirty: false, dropped: None, forgot: 0, unchange: None }
}

/// The notes as "path: line | line".
pub fn notes(s: &Store) -> Vec<String> {
    s.state
        .notes
        .iter()
        .map(|n| format!("{}: {}", n.path, n.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" | ")))
        .collect()
}

/// Applies what a model wrote, having seen the notes as they are.
pub fn look_back(s: &mut Store, text: &str, day: &str) -> u32 {
    let (_, seen) = s.numbered(false);
    s.apply(text, &seen, day, false)
}

/// Writes what was saved, as `memory::flush` does once the store's lock is let go.
pub fn written(s: &mut Store) {
    if let Some((path, _, text)) = s.take_text() {
        store::write(&path, &text).unwrap();
    }
}
