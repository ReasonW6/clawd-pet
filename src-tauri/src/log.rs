//! The error log: `~/.clawd-pet/clawd-pet.log`, errors and panics only: which step
//! failed and why, never what the user said, read or did on purpose (a path, or what a
//! service said went wrong, cut short, can still name things). When it reaches `MAX` it moves to `clawd-pet.log.old` (the
//! one before goes) and a new one starts, so the two together stay under 1 MiB.
//!
//! Most of what fails in the pet is best effort (an event to a window that's closing, a
//! file a virus scanner holds for a moment) and the pet goes on without it; the log is
//! what's left to tell afterwards why something didn't happen.

use std::fmt::Display;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, TryLockError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const FILE: &str = "clawd-pet.log";
/// Each of the two files; together they stay under 1 MiB.
const MAX: u64 = 512 * 1024;
/// The same message again within this long is counted instead of written: something
/// retried every couple of seconds would otherwise push everything else out.
const QUIET: Duration = Duration::from_secs(60);
/// How many different messages are kept track of for that: two or three things failing
/// in turn (the memory and the recap files both unwritable) still each count as one.
const RECENT: usize = 32;
/// How much of a panic's message goes in. Rust's own messages quote the value they were
/// about (a string cut off mid-character, the error an `unwrap` met), which can be what
/// the user wrote; `panic_text` keeps the names of code and leaves out the values.
const PANIC_CHARS: usize = 120;

static PATH: OnceLock<PathBuf> = OnceLock::new();
static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

/// A message written lately, and how often it came again since without being written.
struct Seen {
    text: String,
    /// When it was last written.
    at: Instant,
    repeats: u32,
    /// When it last came again.
    last: SystemTime,
}

impl Seen {
    /// "… (12 more times since it was last written): text", stamped with the last time.
    fn repeats_line(&self) -> Option<String> {
        (self.repeats > 0).then(|| format!("{} ({} more times since it was last written): {}\n", stamp(self.last), self.repeats, self.text))
    }
}

/// Where the log is, whether or not anything has been written to it yet.
pub fn path() -> Option<&'static Path> {
    PATH.get().map(PathBuf::as_path)
}

/// From startup, once the data folder is known. Errors before that only go to stderr.
pub fn init(dir: &Path) {
    let _ = PATH.set(dir.join(FILE));
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let at = info.location().map(|l| format!(" at {}:{}", l.file(), l.line())).unwrap_or_default();
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".into());
        let line = one_line(&format!("panic in thread {}{at}: {}", thread.name().unwrap_or("?"), panic_text(&what)));
        if let Some(path) = PATH.get() {
            // Counted like any error, so a command that panics on every call doesn't fill
            // the log; but never waited for: a panic inside `error` (or on another thread
            // holding the table for a moment) goes straight to the file instead.
            let lines = match SEEN.try_lock() {
                Ok(mut seen) => note(&mut seen, &line, Instant::now(), SystemTime::now()),
                Err(TryLockError::Poisoned(e)) => note(&mut e.into_inner(), &line, Instant::now(), SystemTime::now()),
                Err(TryLockError::WouldBlock) => Some(format!("{} {line}\n", stamp(SystemTime::now()))),
            };
            if let Some(lines) = lines {
                append(path, &lines, MAX);
            }
        }
        default(info);
    }));
}

/// A panic's message with its values left out, at most `PANIC_CHARS` long. In backticks,
/// names of code (`Option::unwrap()`, `None`) stay and anything else becomes `…`; a quoted
/// character ('密') becomes '…'; whatever follows "value:" (the error an `unwrap` met,
/// printed in full) goes.
fn panic_text(what: &str) -> String {
    let mut out = String::new();
    for (i, part) in what.split('`').enumerate() {
        if i % 2 == 0 {
            out += &hide_chars(part);
        } else if is_code_name(part) {
            out += &format!("`{part}`");
        } else {
            out += "`…`";
        }
    }
    let mut cut = false;
    if let Some(at) = out.find("value:").map(|i| i + "value:".len()) {
        cut = !out[at..].trim().is_empty();
        out.truncate(at);
    }
    let out = out.trim_end();
    let mut short: String = out.chars().take(PANIC_CHARS).collect();
    if cut || short.len() < out.len() {
        short.push('…');
    }
    short
}

/// A name in code rather than a value: `Option::unwrap()`, `Err`, `None`.
fn is_code_name(text: &str) -> bool {
    !text.is_empty() && text.len() <= 40 && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '(' | ')' | '_'))
}

/// Replaces a quoted character, as Rust prints one ('密', '\n'), with '…'.
fn hide_chars(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\'' {
            // The closing quote within a few characters, around one character or an escape.
            let close = (i + 2..chars.len().min(i + 12)).find(|&j| chars[j] == '\'');
            if let Some(j) = close.filter(|&j| j == i + 2 || chars[i + 1] == '\\') {
                out += "'…'";
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// Logs `what` as an error.
pub fn error(what: impl Display) {
    let text = one_line(&what.to_string());
    eprintln!("clawd-pet: {text}");
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(lines) = note(&mut seen, &text, Instant::now(), SystemTime::now()) {
        if let Some(path) = PATH.get() {
            append(path, &lines, MAX);
        }
    }
}

/// Writes out what came again and wasn't written yet; on the way out.
pub fn flush() {
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let lines: String = seen.drain(..).filter_map(|s| s.repeats_line()).collect();
    if let (Some(path), false) = (PATH.get(), lines.is_empty()) {
        append(path, &lines, MAX);
    }
}

/// Keeps track of `text` arriving at `now` (`wall` on the clock): None when it's only
/// counted, otherwise the lines to write (its repeats since it was last written, if any,
/// and it again; or a message pushed out of the table, with its repeats).
fn note(seen: &mut Vec<Seen>, text: &str, now: Instant, wall: SystemTime) -> Option<String> {
    let mut lines = String::new();
    if let Some(i) = seen.iter().position(|s| s.text == text) {
        let s = &mut seen[i];
        if now.duration_since(s.at) < QUIET {
            s.repeats += 1;
            s.last = wall;
            return None;
        }
        lines += &s.repeats_line().unwrap_or_default();
        seen.remove(i);
    } else if seen.len() >= RECENT {
        // The one written longest ago makes room.
        let oldest = seen.iter().enumerate().min_by_key(|(_, s)| s.at).map(|(i, _)| i).unwrap_or(0);
        lines += &seen.remove(oldest).repeats_line().unwrap_or_default();
    }
    lines += &format!("{} {text}\n", stamp(wall));
    seen.push(Seen { text: text.to_owned(), at: now, repeats: 0, last: wall });
    Some(lines)
}

/// What a service outside said went wrong, cut short for the log: some echo back part
/// of what was sent to them.
pub fn outside(text: &str) -> String {
    const CHARS: usize = 60;
    let mut out: String = text.chars().take(CHARS).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
}

/// Adds `lines` to the log at `path`, first moving it aside once it holds `max` bytes.
/// Nowhere to tell of a failure here, so it's let go.
fn append(path: &Path, lines: &str, max: u64) {
    if std::fs::metadata(path).is_ok_and(|m| m.len() >= max) {
        let _ = std::fs::rename(path, path.with_extension("log.old"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(lines.as_bytes());
    }
}

/// "2026-11-30 01:59:10Z". UTC: there's no time zone database without chrono, and the
/// log is for reading next to other logs, which are often in UTC anyway.
pub fn stamp(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Days since 1970-01-01 to a date (Howard Hinnant's civil_from_days).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// For results whose failure is logged and otherwise let go.
pub trait OrLog<T> {
    /// The value, or None after logging "`what`: the error".
    fn or_log(self, what: &str) -> Option<T>;
}

impl<T, E: Display> OrLog<T> for Result<T, E> {
    fn or_log(self, what: &str) -> Option<T> {
        self.map_err(|e| error(format_args!("{what}: {e}"))).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_read_as_utc_dates() {
        assert_eq!(stamp(UNIX_EPOCH), "1970-01-01 00:00:00Z");
        assert_eq!(stamp(UNIX_EPOCH + Duration::from_secs(951_782_400)), "2000-02-29 00:00:00Z");
        assert_eq!(stamp(UNIX_EPOCH + Duration::from_secs(1_796_003_950)), "2026-11-30 01:59:10Z");
    }

    /// Removes the test's folder when the test ends, failed or not.
    struct Cleanup(PathBuf);

    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_full_log_moves_aside_and_the_one_before_goes() {
        let dir = std::env::temp_dir().join(format!("clawd-pet-log-test-{}", std::process::id()));
        let _cleanup = Cleanup(dir.clone());
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        append(&path, "first\n", 10);
        append(&path, "second\n", 10);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first\nsecond\n");
        append(&path, "third\n", 10);
        append(&path, "fourth\n", 10);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "third\nfourth\n");
        assert_eq!(std::fs::read_to_string(path.with_extension("log.old")).unwrap(), "first\nsecond\n");
        append(&path, "fifth\n", 10);
        assert_eq!(std::fs::read_to_string(path.with_extension("log.old")).unwrap(), "third\nfourth\n");
    }

    #[test]
    fn messages_taking_turns_are_each_counted() {
        let mut seen = Vec::new();
        let t0 = Instant::now();
        let w0 = UNIX_EPOCH + Duration::from_secs(1_796_003_950);
        let at = |s: u64| (t0 + Duration::from_secs(s), w0 + Duration::from_secs(s));
        let (t, w) = at(0);
        assert_eq!(note(&mut seen, "a", t, w).unwrap(), "2026-11-30 01:59:10Z a\n");
        assert!(note(&mut seen, "b", t, w).is_some());
        for s in [2, 4, 6] {
            let (t, w) = at(s);
            assert!(note(&mut seen, "a", t, w).is_none());
            assert!(note(&mut seen, "b", t, w).is_none());
        }
        // Past the quiet minute, the count goes in, stamped with the last time it came.
        let (t, w) = at(70);
        assert_eq!(
            note(&mut seen, "a", t, w).unwrap(),
            "2026-11-30 01:59:16Z (3 more times since it was last written): a\n2026-11-30 02:00:20Z a\n"
        );
        let left: Vec<String> = seen.iter().filter_map(Seen::repeats_line).collect();
        assert_eq!(left, ["2026-11-30 01:59:16Z (3 more times since it was last written): b\n"]);
    }

    #[test]
    fn a_full_table_lets_the_oldest_go_with_its_count() {
        let mut seen = Vec::new();
        let (t0, w) = (Instant::now(), UNIX_EPOCH);
        for i in 0..RECENT {
            note(&mut seen, &format!("m{i}"), t0 + Duration::from_millis(i as u64), w);
        }
        assert!(note(&mut seen, "m0", t0 + Duration::from_secs(1), w).is_none());
        let lines = note(&mut seen, "new", t0 + Duration::from_secs(2), w).unwrap();
        assert!(lines.starts_with("1970-01-01 00:00:00Z (1 more times since it was last written): m0\n"), "{lines}");
        assert_eq!(seen.len(), RECENT);
    }

    #[test]
    fn panic_messages_stop_before_quoted_values() {
        let cut = "byte index 4 is not a char boundary; it is inside '密' (bytes 3..6) of `我的密钥`";
        assert_eq!(panic_text(cut), "byte index 4 is not a char boundary; it is inside '…' (bytes 3..6) of `…`");
        assert_eq!(panic_text("called `Option::unwrap()` on a `None` value"), "called `Option::unwrap()` on a `None` value");
        let err = "called `Result::unwrap()` on an `Err` value: Custom { kind: Other, error: \"我的密钥\" }";
        assert_eq!(panic_text(err), "called `Result::unwrap()` on an `Err` value:…");
        assert_eq!(panic_text("it's '\\n' here"), "it's '…' here");
        assert_eq!(panic_text("plain  "), "plain");
        assert_eq!(panic_text(&"x".repeat(121)), format!("{}…", "x".repeat(120)));
        assert_eq!(panic_text("plain"), "plain");
        assert_eq!(outside(&"x".repeat(61)), format!("{}…", "x".repeat(60)));
    }
}
