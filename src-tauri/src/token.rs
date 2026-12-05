//! The secret that callers of the local HTTP server have to show: anything on the
//! machine can reach 127.0.0.1:23490, a web page included, and only Claude Code's hooks
//! and the status line relay are meant to. Kept in `~/.clawd-pet/hook-token`, made at
//! the first start; the hooks carry it as `X-Clawd-Token`, the relay script has it
//! written in.

use std::path::Path;
use std::sync::OnceLock;

pub const HEADER: &str = "X-Clawd-Token";
const FILE: &str = "hook-token";

static TOKEN: OnceLock<String> = OnceLock::new();

/// Reads the token from `dir`, or makes one and writes it there. Without a file to
/// keep it in, the token lives for this run only; hooks written now then fail after a
/// restart, which writes them again.
pub fn init(dir: &Path) {
    let _ = TOKEN.set(load_or_make(dir));
}

fn load_or_make(dir: &Path) -> String {
    let path = dir.join(FILE);
    let t = crate::store::load_text(&path);
    if valid(t.trim()) {
        return t.trim().to_string();
    }
    let t = fresh();
    // store::write makes the folder and logs a failure itself.
    let _ = crate::store::write(&path, &t);
    t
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

/// Whether a request carrying `header` (the value of `X-Clawd-Token`, if any) may in.
pub fn admits(header: Option<&str>) -> bool {
    admits_with(get(), header)
}

fn admits_with(token: &str, header: Option<&str>) -> bool {
    header.is_some_and(|h| !token.is_empty() && same(h.trim().as_bytes(), token.as_bytes()))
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
        assert!(admits_with(T, Some(T)));
        assert!(admits_with(T, Some(&format!(" {T} "))));
        assert!(!admits_with(T, Some(&T[1..])));
        assert!(!admits_with(T, Some(&T.to_uppercase())));
        assert!(!admits_with(T, Some("")));
        assert!(!admits_with(T, None));
        // Before `init` nothing gets in, not even an empty header.
        assert!(!admits_with("", Some("")));
    }
}
