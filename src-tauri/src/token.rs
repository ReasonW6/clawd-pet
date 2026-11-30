//! The secret that callers of the local HTTP server have to show: anything on the
//! machine can reach 127.0.0.1:23490, a web page included, and only Claude Code's hooks
//! and the status line relay are meant to. Kept in `~/.clawd-pet/hook-token`, made at
//! the first start; the hooks carry it as `X-Clawd-Token`, the relay script has it
//! written in.
//!
//! Hooks installed before the token existed send none. They are brought up to date at
//! start (`hooks::upgrade`), but a Claude Code session reads its hooks when it starts,
//! so the ones already running keep sending none: for a while after such an upgrade
//! (`allow_missing`), a request without the header still counts, until the first one
//! with the token shows that sessions have the new hooks.

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const HEADER: &str = "X-Clawd-Token";
const FILE: &str = "hook-token";
/// How long requests without the header count after the hooks were upgraded.
pub const GRACE: Duration = Duration::from_secs(12 * 60 * 60);

static TOKEN: OnceLock<String> = OnceLock::new();
/// Until when a request without the header counts.
static MISSING_OK_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

/// Reads the token from `dir`, or makes one and writes it there. Without a file to
/// keep it in, the token lives for this run only; hooks written now then fail after a
/// restart, which writes them again.
pub fn init(dir: &Path) {
    let _ = TOKEN.set(load_or_make(dir));
}

fn load_or_make(dir: &Path) -> String {
    let path = dir.join(FILE);
    match std::fs::read_to_string(&path) {
        Ok(t) if valid(t.trim()) => t.trim().to_string(),
        _ => {
            let t = fresh();
            let _ = std::fs::create_dir_all(dir);
            if let Err(e) = crate::memory::write(&path, &t) {
                eprintln!("clawd-pet: could not save {}: {e}", path.display());
            }
            t
        }
    }
}

/// The token; empty before `init`.
pub fn get() -> &'static str {
    TOKEN.get().map_or("", String::as_str)
}

fn valid(t: &str) -> bool {
    t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

/// 32 random bytes from the system, as hex.
fn fresh() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("system random numbers");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Lets requests without the header count for `GRACE` from now.
pub fn allow_missing() {
    *MISSING_OK_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + GRACE);
}

/// Whether a request carrying `header` (the value of `X-Clawd-Token`, if any) may in.
pub fn admits(header: Option<&str>) -> bool {
    admits_with(get(), header, &MISSING_OK_UNTIL, Instant::now())
}

fn admits_with(token: &str, header: Option<&str>, missing_ok: &Mutex<Option<Instant>>, now: Instant) -> bool {
    let mut until = missing_ok.lock().unwrap_or_else(|e| e.into_inner());
    match header {
        Some(h) if !token.is_empty() && same(h.trim().as_bytes(), token.as_bytes()) => {
            // Sessions have the new hooks: no more need to let in requests without it.
            *until = None;
            true
        }
        Some(_) => false,
        None => until.is_some_and(|t| now < t),
    }
}

/// Compares without stopping at the first difference, so how long it takes doesn't
/// tell how much of a guess was right.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn makes_a_token_once_and_keeps_it() {
        let dir = std::env::temp_dir().join(format!("clawd-pet-token-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = load_or_make(&dir);
        assert!(valid(&a));
        assert_eq!(load_or_make(&dir), a);
        std::fs::write(dir.join(FILE), "not a token").unwrap();
        let b = load_or_make(&dir);
        assert!(valid(&b) && b != a);
        std::fs::write(dir.join(FILE), format!("{T}\n")).unwrap();
        assert_eq!(load_or_make(&dir), T);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_token_gets_in() {
        let none = Mutex::new(None);
        let now = Instant::now();
        assert!(admits_with(T, Some(T), &none, now));
        assert!(admits_with(T, Some(&format!(" {T} ")), &none, now));
        assert!(!admits_with(T, Some(&T[1..]), &none, now));
        assert!(!admits_with(T, Some(&T.to_uppercase()), &none, now));
        assert!(!admits_with(T, Some(""), &none, now));
        assert!(!admits_with(T, None, &none, now));
        // Before `init` nothing gets in, not even an empty header.
        assert!(!admits_with("", Some(""), &none, now));
    }

    #[test]
    fn missing_header_counts_only_in_the_grace_and_until_the_token_is_seen() {
        let now = Instant::now();
        let grace = Mutex::new(Some(now + GRACE));
        assert!(admits_with(T, None, &grace, now));
        assert!(!admits_with(T, None, &grace, now + GRACE));
        // A wrong token doesn't end it, the right one does.
        assert!(!admits_with(T, Some("nope"), &grace, now));
        assert!(admits_with(T, None, &grace, now));
        assert!(admits_with(T, Some(T), &grace, now));
        assert!(!admits_with(T, None, &grace, now));
    }
}
