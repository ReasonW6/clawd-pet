//! The pet's files on disk: read without ever losing what is there, and written whole or
//! not at all.
//!
//! A file that can't be used starts the pet afresh, and the next save would then put the
//! defaults over it. So one that doesn't parse is set aside first (`config.json.bad`), and
//! one that can't be read (held by a virus scan or a sync) isn't written until the next
//! start.

use crate::lock::Locked;
use serde::de::DeserializeOwned;
use std::collections::HashSet;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

/// Files that couldn't be read, left as they are till the next start.
static HANDS_OFF: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

/// Whatever holds a file is usually done with it in a moment: tried again this often, this
/// far apart.
const TRIES: u32 = 5;
const TRY_EVERY: Duration = Duration::from_millis(100);

/// The JSON in `path`; the default when there is no such file, or none that can be used.
pub fn load<T: Default + DeserializeOwned>(path: &Path) -> T {
    read(path, |bytes| serde_json::from_slice(&bytes).map_err(|e| e.to_string()))
}

/// The text in `path`, as `load`.
pub fn load_text(path: &Path) -> String {
    read(path, |bytes| String::from_utf8(bytes).map_err(|e| e.utf8_error().to_string()))
}

fn read<T: Default>(path: &Path, parse: impl Fn(Vec<u8>) -> Result<T, String>) -> T {
    let mut tried = 1;
    let bytes = loop {
        match std::fs::read(path) {
            Ok(bytes) => break bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return T::default(),
            Err(_) if tried < TRIES => {
                tried += 1;
                std::thread::sleep(TRY_EVERY);
            }
            Err(e) => {
                crate::log::error(format_args!("{} can't be read, left alone until the next start: {e}", path.display()));
                HANDS_OFF.locked().insert(path.to_owned());
                return T::default();
            }
        }
    };
    parse(bytes).unwrap_or_else(|e| {
        crate::log::error(format_args!("{} doesn't parse, set aside as .bad: {e}", path.display()));
        if std::fs::rename(path, path.with_added_extension("bad")).is_err() {
            HANDS_OFF.locked().insert(path.to_owned());
        }
        T::default()
    })
}

/// Writes `text` to `path` whole or not at all. A failure is logged here, so callers only
/// decide whether to try again.
pub fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if HANDS_OFF.locked().contains(path) {
        // Said once, as it was read.
        return Err(std::io::Error::other("it couldn't be read, so it isn't written over"));
    }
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
    fn a_file_that_does_not_parse_is_kept() {
        let dir = dir("bad");
        let path = dir.join("config.json");
        let text = r#"{ "nickname": "小王", "size": 200.5 }"#;
        std::fs::write(&path, text).unwrap();
        let cfg = load::<Config>(&path);
        assert_eq!(cfg.nickname, "");
        // The defaults are saved; what the user had is beside them.
        cfg.save(&path);
        assert!(path.exists());
        assert_eq!(std::fs::read_to_string(dir.join("config.json.bad")).unwrap(), text);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_written_over() {
        let dir = dir("held");
        // A folder of that name can't be read as a file, whoever runs the test.
        let path = dir.join("note.md");
        std::fs::create_dir(&path).unwrap();
        assert_eq!(load_text(&path), "");
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, "笔记").unwrap();
        assert!(write(&path, "").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "笔记");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
