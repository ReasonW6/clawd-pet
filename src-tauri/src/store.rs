//! The pet's files on disk: read without ever losing what is there, and written whole or
//! not at all.
//!
//! A file that can't be used would start the pet afresh, and the next save would then put
//! the defaults over it. So one that doesn't parse is set aside first (`config.json.bad`),
//! and while one can't be read (held by a virus scan or a sync), the pet doesn't start
//! (`held`).

use crate::lock::Locked;
use serde::de::DeserializeOwned;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

/// Whatever holds a file is usually done with it in a moment: tried again this often, this
/// far apart.
const TRIES: u32 = 20;
const TRY_EVERY: Duration = Duration::from_millis(100);

fn read_patiently(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut tried = 1;
    loop {
        match std::fs::read(path) {
            Err(e) if e.kind() != ErrorKind::NotFound && tried < TRIES => {
                tried += 1;
                std::thread::sleep(TRY_EVERY);
            }
            done => return done,
        }
    }
}

/// A file in the pet's folder that it starts from and that is there, but can't be read.
pub fn held(dir: &Path) -> Option<PathBuf> {
    let folders = [dir.to_owned(), dir.join("memory")];
    // The rest (the log, a downloaded update, copies set aside) it can start without.
    let needed = |p: &PathBuf| p.is_file() && p.extension().is_none_or(|e| e == "json" || e == "md");
    let mut files = folders.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().map(|e| e.path()).filter(needed);
    files.find(|path| read_patiently(path).is_err_and(|e| e.kind() != ErrorKind::NotFound))
}

/// The text in `path`, if there is such a file.
pub fn read_text(path: &Path) -> Result<Option<String>, String> {
    match read_patiently(path) {
        Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|e| e.to_string()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// The UTF-8 byte order mark, which Windows PowerShell 5's `Set-Content -Encoding UTF8` and
/// older Notepads put at the start of a file, and serde_json doesn't take.
const BOM: &[u8] = "\u{FEFF}".as_bytes();

fn json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    serde_json::from_slice(bytes.strip_prefix(BOM).unwrap_or(bytes)).map_err(|e| why(&e))
}

/// What is wrong with a file, without what it says: serde's own words quote the value that
/// didn't fit ("invalid type: string \"...\""), and the pet's files hold the user's notes,
/// persona and instructions, which stay out of the log.
fn why(e: &serde_json::Error) -> String {
    use serde_json::error::Category;
    let kind = match e.classify() {
        Category::Io => "can't be read",
        Category::Syntax => "isn't JSON",
        Category::Data => "has a value of the wrong kind",
        Category::Eof => "ends too soon",
    };
    format!("{kind} (line {}, column {})", e.line(), e.column())
}

/// The JSON in `path`, if there is such a file.
pub fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    let text = read_text(path)?;
    text.map(|t| json(t.as_bytes())).transpose()
}

/// At start: the JSON in `path`; the default when there is no such file, or it doesn't
/// parse.
pub fn load<T: Default + DeserializeOwned>(path: &Path) -> T {
    load_as(path, json)
}

/// The text in `path`, as `load`.
pub fn load_text(path: &Path) -> String {
    load_as(path, |bytes| std::str::from_utf8(bytes.strip_prefix(BOM).unwrap_or(bytes)).map(str::to_owned).map_err(|e| e.to_string()))
}

fn load_as<T: Default>(path: &Path, parse: impl Fn(&[u8]) -> Result<T, String>) -> T {
    loop {
        let bytes = match read_patiently(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return T::default(),
            // `held` found it readable just now. Better no pet than one that writes over it.
            Err(e) => {
                crate::log::error(format_args!("{} can't be read: {e}", path.display()));
                if ask(unreadable(path), true) {
                    continue;
                }
                quit(path)
            }
        };
        let e = match parse(&bytes) {
            Ok(v) => return v,
            Err(e) => e,
        };
        crate::log::error(format_args!("{} doesn't parse: {e}", path.display()));
        let aside = (1..).map(|n| aside(path, n)).find(|p| !p.exists()).unwrap_or_else(|| aside(path, 1));
        match std::fs::rename(path, &aside).or_else(|_| std::fs::write(&aside, &bytes)) {
            Ok(()) => return T::default(),
            Err(e) => {
                crate::log::error(format_args!("{} doesn't parse, and can't be set aside as {}: {e}", path.display(), aside.display()));
                let text = format!(
                    "{} 坏了，读不出来。本想另存一份 {} 再从头开始，可是存不下（可能是没有写入权限，或者磁盘满了）。\n为了不丢里面的东西，桌宠先不启动。",
                    path.display(),
                    aside.display()
                );
                ask(text, false);
                quit(path)
            }
        }
    }
}

/// What the pet says of a file it needs and can't read, before it starts.
pub fn unreadable(path: &Path) -> String {
    format!("读不到 {}，可能正被杀毒或同步软件占着。\n为了不丢里面的东西，桌宠先不启动。\n\n点「确定」再试一次。", path.display())
}

/// Shows `text` before the pet quits for a file; with `again`, it may try once more
/// (gives back whether the user wants that).
fn ask(text: String, again: bool) -> bool {
    let dialog = rfd::MessageDialog::new().set_title("Clawd Pet").set_description(text).set_level(rfd::MessageLevel::Error);
    let buttons = if again { rfd::MessageButtons::OkCancel } else { rfd::MessageButtons::Ok };
    let answer = dialog.set_buttons(buttons).show();
    again && answer == rfd::MessageDialogResult::Ok
}

fn quit(path: &Path) -> ! {
    crate::log::error(format_args!("the pet quits for {}", path.display()));
    crate::log::flush();
    std::process::exit(1)
}

/// Where the `n`th file at `path` that didn't parse goes: `config.json.bad`, `.bad2`, ...
fn aside(path: &Path, n: u32) -> PathBuf {
    path.with_added_extension(if n == 1 { "bad".to_owned() } else { format!("bad{n}") })
}

/// The files once at `path` that were set aside and are still there.
pub fn set_aside(path: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else { return Vec::new() };
    let bad = format!("{name}.bad");
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries.filter(|e| e.file_name().to_string_lossy().starts_with(&bad)).map(|e| e.path()).collect()
}

/// Writes `text` to `path` whole or not at all. A failure is logged here, so callers only
/// decide whether to try again.
pub fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let result = (|| {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_added_extension("clawd-pet.tmp");
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        // On the disk before it takes the old one's place: a power cut could otherwise
        // leave the new name with nothing but zeros behind it.
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = &result {
        crate::log::error(format_args!("write {}: {e}", path.display()));
    }
    result
}

/// Saves a file whose data is kept under a lock that others wait on, the main thread's
/// commands among them: the text is made under that lock, numbered there (`number`), and
/// written once the lock is let go (`write`), so that nobody waits on the disk for it. Writes
/// go one at a time, and a text older than one already written is left out: two saves made
/// in one order may reach the disk in the other. `AppState::save` does the same for the
/// config.
pub struct Saver {
    made: AtomicU64,
    written: Mutex<u64>,
}

impl Saver {
    pub const fn new() -> Self {
        Self { made: AtomicU64::new(0), written: Mutex::new(0) }
    }

    /// The number of a text made now, under the data's lock.
    pub fn number(&self) -> u64 {
        self.made.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Writes text number `n` to `path` unless a newer one is there already. If it doesn't go
    /// through (logged in `write`), `failed` marks the data to be saved again, while this still
    /// holds the writes: a `settle` waiting on it then finds the data marked.
    pub fn write(&self, n: u64, path: &Path, text: &str, failed: impl FnOnce()) {
        let mut written = self.written.locked();
        if n <= *written {
            return;
        }
        if write(path, text).is_ok() {
            *written = n;
        } else {
            failed();
        }
    }

    /// Waits for a write under way to be over, as the pet quits: one taken from the data just
    /// before, by the saving thread, would otherwise be cut off with the process, and the data
    /// looks saved meanwhile. Then saving again writes whatever is still to be.
    pub fn settle(&self) {
        drop(self.written.locked());
    }
}

/// Deletes `path`, if it is there. A failure is logged here.
pub fn remove(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        if e.kind() != ErrorKind::NotFound {
            crate::log::error(format_args!("delete {}: {e}", path.display()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("clawd-pet-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_and_reads_back() {
        let dir = dir("round");
        let path = dir.join("config.json");
        assert_eq!(load::<Config>(&path).nickname, "");
        Config { nickname: "小王".into(), ..Config::default() }.save(&path);
        assert_eq!(load::<Config>(&path).nickname, "小王");
        // Only the file itself is left.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_older_save_never_goes_over_a_newer_one() {
        let dir = dir("saver");
        let path = dir.join("state.json");
        let saver = Saver::new();
        let failed = std::cell::Cell::new(false);
        let mark = || failed.set(true);
        let (older, newer) = (saver.number(), saver.number());
        saver.write(newer, &path, "new", mark);
        // Made first, written last: left out, and nothing to try again.
        saver.write(older, &path, "old", mark);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert!(!failed.get());
        // Didn't go through: marked, and the next one is written still.
        let (lost, again) = (saver.number(), saver.number());
        saver.write(lost, &dir.join("no-such-folder").join("x").join("\0"), "lost", mark);
        assert!(failed.get());
        saver.write(again, &path, "again", || unreachable!());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "again");
        saver.settle();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_a_file_says_stays_out_of_why_it_does_not_parse() {
        // serde's own words would be: invalid type: string "我的秘密", expected u32.
        let e = json::<u32>(r#""我的秘密""#.as_bytes()).unwrap_err();
        assert!(!e.contains("我的秘密") && e.contains("line 1"), "{e}");
        let e = json::<Vec<u32>>(b"[1, ").unwrap_err();
        assert!(e.starts_with("ends too soon"), "{e}");
    }

    #[test]
    fn files_that_do_not_parse_are_all_kept() {
        let dir = dir("bad");
        let path = dir.join("config.json");
        assert!(set_aside(&path).is_empty());
        let texts = [r#"{ "nickname": "小王", "size": 200.5 }"#, "\0\0\0\0"];
        for text in texts {
            std::fs::write(&path, text).unwrap();
            let cfg = load::<Config>(&path);
            assert_eq!(cfg.nickname, "");
            // The defaults are saved; what the user had is beside them.
            cfg.save(&path);
            assert!(path.exists());
        }
        assert_eq!(["config.json.bad", "config.json.bad2"].map(|n| std::fs::read_to_string(dir.join(n)).unwrap()), texts);
        assert_eq!(set_aside(&path).len(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_byte_order_mark_is_no_reason_to_start_afresh() {
        let dir = dir("bom");
        let path = dir.join("config.json");
        std::fs::write(&path, "\u{FEFF}{ \"nickname\": \"小王\" }").unwrap();
        assert_eq!(load::<Config>(&path).nickname, "小王");
        assert_eq!(read::<Config>(&path).unwrap().unwrap().nickname, "小王");
        std::fs::write(&path, "\u{FEFF}笔记").unwrap();
        assert_eq!(load_text(&path), "笔记");
        assert!(set_aside(&path).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_is_found() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = dir("held");
        std::fs::create_dir(dir.join("memory")).unwrap();
        let path = dir.join("memory").join("note.md");
        std::fs::write(&path, "笔记").unwrap();
        assert_eq!(held(&dir), None);
        let alone = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        assert_eq!(held(&dir), Some(path.clone()));
        assert!(read::<String>(&path).is_err());
        drop(alone);
        assert_eq!(held(&dir), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
