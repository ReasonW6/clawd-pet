//! The error log: `~/.clawd-pet/clawd-pet.log`, errors and panics only, never what the
//! user said, read or did. When it reaches `MAX` it moves to `clawd-pet.log.old` (the
//! one before goes) and a new one starts, so the two together stay under 1 MiB.
//!
//! Most of what fails in the pet is best effort (an event to a window that's closing, a
//! file a virus scanner holds for a moment) and the pet goes on without it; the log is
//! what's left to tell afterwards why something didn't happen.

use std::fmt::Display;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const FILE: &str = "clawd-pet.log";
/// Each of the two files; together they stay under 1 MiB.
const MAX: u64 = 512 * 1024;
/// The same message again within this long is counted instead of written: something
/// retried every couple of seconds would otherwise push everything else out.
const QUIET: Duration = Duration::from_secs(60);

static PATH: OnceLock<PathBuf> = OnceLock::new();
static LAST: Mutex<Option<Last>> = Mutex::new(None);

struct Last {
    text: String,
    at: Instant,
    repeats: u32,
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
        // try_lock: the panic may have come from inside `error` itself.
        if let Ok(mut last) = LAST.try_lock() {
            write(&mut last, &format!("panic in thread {}{at}: {what}", thread.name().unwrap_or("?")));
        }
        default(info);
    }));
}

/// Logs `what` as an error.
pub fn error(what: impl Display) {
    let text = what.to_string();
    eprintln!("clawd-pet: {text}");
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = last.as_mut().filter(|l| l.text == text && l.at.elapsed() < QUIET) {
        l.repeats += 1;
        return;
    }
    write(&mut last, &text);
}

fn write(last: &mut Option<Last>, text: &str) {
    let mut lines = String::new();
    if let Some(l) = last.take().filter(|l| l.repeats > 0) {
        lines += &format!("{} (the line before, {} more times)\n", stamp(SystemTime::now()), l.repeats);
    }
    // One entry, one line, so that the file reads as a list.
    lines += &format!("{} {}\n", stamp(SystemTime::now()), text.replace(['\r', '\n'], " "));
    *last = Some(Last { text: text.to_string(), at: Instant::now(), repeats: 0 });
    if let Some(path) = PATH.get() {
        append(path, &lines, MAX);
    }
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
fn stamp(t: SystemTime) -> String {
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

    #[test]
    fn a_full_log_moves_aside_and_the_one_before_goes() {
        let dir = std::env::temp_dir().join(format!("clawd-pet-log-test-{}", std::process::id()));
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
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn repeats_are_counted_then_written_once() {
        let mut last = None;
        write(&mut last, "a");
        last.as_mut().unwrap().repeats = 3;
        write(&mut last, "b");
        let l = last.unwrap();
        assert_eq!((l.text.as_str(), l.repeats), ("b", 0));
    }
}
