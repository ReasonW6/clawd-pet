//! The time as a number, for what is kept as one: the hour of quiet (tray.rs), when memory was
//! last put in order (memory/run.rs); and how far ahead a day the page sends may be.

/// Milliseconds since 1970.
pub fn epoch_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Whether a day (as days since 1970, `memory::day_number`) the page sends may be today where
/// the user is: one after tomorrow in UTC can only come from a clock set wrong, and kept as the
/// latest day it would hold back all that goes by days (memory, the recap) until it came.
pub fn not_ahead(day: i64) -> bool {
    day <= (epoch_ms() / 86_400_000) as i64 + 1
}
