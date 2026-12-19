//! The time as a number, for what is kept as one: the hour of quiet (tray.rs), when memory was
//! last put in order (memory/run.rs).

/// Milliseconds since 1970.
pub fn epoch_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
