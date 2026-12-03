//! The pet's files on disk: read without ever losing what is there, and written whole or
//! not at all.
//!
//! A file that can't be used would start the pet afresh, and the next save would then put
//! the defaults over it. So one that doesn't parse is set aside first (`config.json.bad`),
//! and while one can't be read (held by a virus scan or a sync), the pet doesn't start
//! (`held`).

use serde::de::DeserializeOwned;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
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

/// The JSON in `path`, if there is such a file.
pub fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    let text = read_text(path)?;
    text.map(|t| serde_json::from_str(&t).map_err(|e| e.to_string())).transpose()
}

/// At start: the JSON in `path`; the default when there is no such file, or it doesn't
/// parse.
pub fn load<T: Default + DeserializeOwned>(path: &Path) -> T {
    load_as(path, |bytes| serde_json::from_slice(bytes).map_err(|e| e.to_string()))
}

/// The text in `path`, as `load`.
pub fn load_text(path: &Path) -> String {
    load_as(path, |bytes| std::str::from_utf8(bytes).map(str::to_owned).map_err(|e| e.to_string()))
}

fn load_as<T: Default>(path: &Path, parse: impl Fn(&[u8]) -> Result<T, String>) -> T {
    let loaded = match read_patiently(path) {
        Ok(bytes) => parse(&bytes).or_else(|e| {
            crate::log::error(format_args!("{} doesn't parse, set aside as .bad: {e}", path.display()));
            let aside = (1..).map(|n| aside(path, n)).find(|p| !p.exists()).unwrap_or_else(|| aside(path, 1));
            std::fs::rename(path, &aside).or_else(|_| std::fs::write(&aside, &bytes)).map(|()| T::default())
        }),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e),
    };
    loaded.unwrap_or_else(|e| {
        // `held` found it readable just now. Better no pet than one that writes over it.
        crate::log::error(format_args!("{} can't be read, the pet quits: {e}", path.display()));
        std::process::exit(1)
    })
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
