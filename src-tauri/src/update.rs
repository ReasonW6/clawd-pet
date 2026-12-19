//! Updates from GitHub Releases (tauri-plugin-updater): the release workflow publishes a
//! signed NSIS installer and `latest.json`; this checks it, downloads a newer version
//! and runs its installer, which restarts the pet.
//!
//! With `autoUpdate` on, a check runs a minute after start, every 6 hours and when the
//! switch is turned on, and what it downloads is installed by the page once the pet has
//! nothing going on (pet.js, `idle`). The About page checks and installs on a click either
//! way.

use crate::lock::Locked;
use crate::log::OrLog;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;

const FIRST_CHECK: Duration = Duration::from_secs(60);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
/// What an automatic install gets back while something would be cut off (`idle`).
pub const BUSY: &str = "busy";

/// A dev build runs next to its dev server; the installer would put a release over it.
pub fn available() -> bool {
    cfg!(windows) && !cfg!(debug_assertions)
}

#[derive(Clone, serde::Serialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum Phase {
    Idle,
    Checking,
    Latest,
    Downloading { version: String, got: u64, total: Option<u64> },
    Ready { version: String, notes: String },
    Failed { error: String },
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    current: String,
    available: bool,
    /// When the last check finished, in ms since the epoch.
    checked: Option<u64>,
    #[serde(flatten)]
    phase: Phase,
}

/// Where a downloaded installer waits: a few MB, so on disk rather than in memory, unless
/// writing it failed.
enum Held {
    File(PathBuf),
    Memory(Vec<u8>),
}

/// What runs a downloaded installer: the updater's `Update`, and a stand-in in the tests.
trait Installer: Send {
    fn version(&self) -> &str;
    /// Whether `bytes` are the installer, as signed.
    fn verify(&self, bytes: &[u8]) -> Result<(), String>;
    /// Runs it. Returns only if it didn't start: on success the process exits in there.
    fn install(&self, bytes: &[u8]) -> Result<(), String>;
}

impl Installer for tauri_plugin_updater::Update {
    fn version(&self) -> &str {
        &self.version
    }
    fn verify(&self, bytes: &[u8]) -> Result<(), String> {
        tauri_plugin_updater::Update::verify(self, bytes).map_err(|e| e.to_string())
    }
    fn install(&self, bytes: &[u8]) -> Result<(), String> {
        tauri_plugin_updater::Update::install(self, bytes).map_err(|e| e.to_string())
    }
}

struct State {
    phase: Phase,
    checked: Option<u64>,
    /// The update downloaded and its installer, held until it is installed.
    ready: Option<(Box<dyn Installer>, Held)>,
}

static STATE: Mutex<State> = Mutex::new(State { phase: Phase::Idle, checked: None, ready: None });

/// What to save before the installer takes over: the process exits without the usual quit.
static FLUSH: OnceLock<fn(&AppHandle)> = OnceLock::new();
/// The file a downloaded installer is kept in (`~/.clawd-pet/update.bin`).
static FILE: OnceLock<PathBuf> = OnceLock::new();

/// `dir` is the data folder. An installer left there by the last run is gone: either it
/// was installed, or the next check downloads it again.
pub fn init(dir: &Path, flush: fn(&AppHandle)) {
    FLUSH.set(flush).ok();
    let file = dir.join("update.bin");
    if file.exists() {
        std::fs::remove_file(&file).or_log("remove the old update download");
    }
    FILE.set(file).ok();
}

/// Keeps the downloaded installer in `FILE`, written to a `.tmp` first and renamed.
fn hold(bytes: Vec<u8>) -> Held {
    let Some(file) = FILE.get() else {
        return Held::Memory(bytes);
    };
    let tmp = file.with_extension("tmp");
    match std::fs::write(&tmp, &bytes).and_then(|()| std::fs::rename(&tmp, file)) {
        Ok(()) => Held::File(file.clone()),
        Err(e) => {
            crate::log::error(format_args!("keep the update download: {e}"));
            std::fs::remove_file(&tmp).ok();
            Held::Memory(bytes)
        }
    }
}

pub fn status(app: &AppHandle) -> Status {
    let st = STATE.locked();
    Status { current: app.package_info().version.to_string(), available: available(), checked: st.checked, phase: st.phase.clone() }
}

fn set(app: &AppHandle, phase: Phase) {
    STATE.locked().phase = phase;
    app.emit("update", status(app)).or_log("emit update");
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Checks for a newer version and downloads it. Does nothing while a check or a download
/// is under way, or once one is downloaded.
pub async fn check(app: AppHandle) {
    if !available() {
        return;
    }
    {
        let mut st = STATE.locked();
        if !may_check(&st.phase) {
            return;
        }
        st.phase = Phase::Checking;
    }
    app.emit("update", status(&app)).or_log("emit update");
    let phase = match fetch(&app).await {
        Ok(phase) => phase,
        Err(e) => {
            crate::log::error(format_args!("check for updates: {e}"));
            Phase::Failed { error: e.to_string() }
        }
    };
    STATE.locked().checked = Some(now_ms());
    set(&app, phase);
}

async fn fetch(app: &AppHandle) -> tauri_plugin_updater::Result<Phase> {
    // In passive mode the plugin runs the installer with `/R` itself, which starts the pet
    // again once it is replaced.
    let handle = app.clone();
    let updater = app
        .updater_builder()
        .on_before_exit(move || {
            if let Some(flush) = FLUSH.get() {
                flush(&handle);
            }
        })
        .build()?;
    let Some(update) = updater.check().await? else {
        return Ok(Phase::Latest);
    };
    let version = update.version.clone();
    let notes = update.body.clone().unwrap_or_default();
    set(app, Phase::Downloading { version: version.clone(), got: 0, total: None });
    // A progress event every whole percent (every 256 KiB when the size isn't known).
    let (mut got, mut told) = (0u64, 0u64);
    let bytes = update
        .download(
            |chunk, total| {
                got += chunk as u64;
                if worth_telling(told, got, total) {
                    told = got;
                    set(app, Phase::Downloading { version: version.clone(), got, total });
                }
            },
            || {},
        )
        .await?;
    let held = hold(bytes);
    STATE.locked().ready = Some((Box::new(update), held));
    Ok(Phase::Ready { version, notes })
}

/// A check may start: none is under way, nothing is being downloaded or waits to be installed.
fn may_check(phase: &Phase) -> bool {
    !matches!(phase, Phase::Checking | Phase::Downloading { .. } | Phase::Ready { .. })
}

/// A download that had `told` bytes when the page last heard has `got` now, of `total`: worth
/// telling every whole percent, or every 256 KiB when the size isn't known.
fn worth_telling(told: u64, got: u64, total: Option<u64>) -> bool {
    let step = total.map_or(256 * 1024, |t| (t / 100).max(1));
    got / step != told / step
}

/// Whether an automatic install would cut nothing off: no rewrite of the memory note
/// under way or waiting (a chat just closed hands its log to one, and only in memory), and
/// no settings window open. The About page's button doesn't ask.
pub fn idle(app: &AppHandle) -> bool {
    !crate::memory::busy() && app.get_webview_window("settings").is_none()
}

/// How running a held installer went, short of the process exiting in there.
#[derive(Debug, PartialEq)]
enum Ran {
    /// It took over (on Windows the process exits in there, and this never comes back).
    Started,
    /// Gone from disk or changed there (cut short, or by another program): to be dropped, so
    /// that the next check downloads it again instead of trying this one every time.
    Broken(String),
    /// The installer didn't start. It stays downloaded, to try again.
    Failed(String),
}

/// Runs `update`'s installer as `held`: from disk, checked against its signature again first,
/// as another program may have changed it there since; from memory as it came.
fn run(update: &dyn Installer, held: &Held) -> Ran {
    let bytes = match held {
        Held::File(path) => match std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| update.verify(&b).map(|()| b)) {
            Ok(bytes) => bytes,
            Err(e) => return Ran::Broken(e),
        },
        Held::Memory(bytes) => bytes.clone(),
    };
    match update.install(&bytes) {
        Ok(()) => Ran::Started,
        Err(e) => Ran::Failed(e),
    }
}

/// Runs the downloaded installer. On success the process exits in there, after `FLUSH`.
pub fn install(app: &AppHandle) -> Result<(), String> {
    let Some((update, held)) = STATE.locked().ready.take() else {
        return Err("还没有下载好的新版本".into());
    };
    match run(update.as_ref(), &held) {
        Ran::Started => Ok(()),
        Ran::Broken(e) => {
            crate::log::error(format_args!("read the update download: {e}"));
            if let Held::File(path) = &held {
                std::fs::remove_file(path).ok();
            }
            set(app, Phase::Idle);
            Err(format!("下载好的安装包读不出来或坏了，再检查一次更新就会重新下载：{e}"))
        }
        Ran::Failed(e) => {
            crate::log::error(format_args!("install update {}: {e}", update.version()));
            STATE.locked().ready = Some((update, held));
            Err(e)
        }
    }
}

/// The checks with `autoUpdate` on.
pub fn spawn(app: AppHandle, auto: impl Fn() -> bool + Send + 'static) {
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            if auto() {
                tauri::async_runtime::block_on(check(app.clone()));
            }
            std::thread::sleep(CHECK_EVERY);
        }
    });
}

// ---------- commands ----------

#[tauri::command]
pub fn update_get(app: AppHandle) -> Status {
    status(&app)
}

#[tauri::command]
pub async fn update_check(app: AppHandle) {
    check(app).await
}

/// Whether an automatic install would cut nothing off (`idle`).
#[tauri::command]
pub fn update_idle(app: AppHandle) -> bool {
    idle(&app)
}

/// Returns only if the installer didn't start. `auto`: put in by the pet on its own, which
/// waits (`BUSY`) while something would be cut off; the About page's button doesn't.
#[tauri::command]
pub fn update_install(app: AppHandle, auto: bool) -> Result<(), String> {
    if auto && !idle(&app) {
        return Err(BUSY.into());
    }
    install(&app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Takes `good` as the signed installer; `starts`: whether running it takes over.
    struct Fake {
        good: Vec<u8>,
        starts: bool,
        ran: AtomicUsize,
    }

    impl Installer for Fake {
        fn version(&self) -> &str {
            "9.9.9"
        }
        fn verify(&self, bytes: &[u8]) -> Result<(), String> {
            if bytes == self.good {
                Ok(())
            } else {
                Err("signature".into())
            }
        }
        fn install(&self, bytes: &[u8]) -> Result<(), String> {
            assert_eq!(bytes, self.good);
            self.ran.fetch_add(1, Ordering::SeqCst);
            if self.starts {
                Ok(())
            } else {
                Err("blocked".into())
            }
        }
    }

    fn fake(starts: bool) -> Fake {
        Fake { good: b"installer".to_vec(), starts, ran: AtomicUsize::new(0) }
    }

    #[test]
    fn an_installer_changed_or_gone_on_disk_is_not_run() {
        let dir = std::env::temp_dir().join(format!("clawd-pet-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("update.bin");
        let f = fake(false);
        // Gone.
        assert!(matches!(run(&f, &Held::File(path.clone())), Ran::Broken(_)));
        // Changed since it was downloaded.
        std::fs::write(&path, b"something else").unwrap();
        assert_eq!(run(&f, &Held::File(path.clone())), Ran::Broken("signature".into()));
        assert_eq!(f.ran.load(Ordering::SeqCst), 0);
        // As downloaded: run, and kept when it doesn't start.
        std::fs::write(&path, b"installer").unwrap();
        assert_eq!(run(&f, &Held::File(path.clone())), Ran::Failed("blocked".into()));
        assert_eq!(run(&f, &Held::Memory(b"installer".to_vec())), Ran::Failed("blocked".into()));
        assert_eq!(f.ran.load(Ordering::SeqCst), 2);
        assert_eq!(run(&fake(true), &Held::Memory(b"installer".to_vec())), Ran::Started);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn one_check_at_a_time_and_none_over_a_download() {
        assert!(may_check(&Phase::Idle) && may_check(&Phase::Latest) && may_check(&Phase::Failed { error: String::new() }));
        assert!(!may_check(&Phase::Checking));
        assert!(!may_check(&Phase::Downloading { version: String::new(), got: 0, total: None }));
        assert!(!may_check(&Phase::Ready { version: String::new(), notes: String::new() }));
    }

    #[test]
    fn a_download_is_told_by_the_percent() {
        assert!(!worth_telling(0, 99, Some(10_000)));
        assert!(worth_telling(0, 100, Some(10_000)));
        assert!(!worth_telling(100, 150, Some(10_000)));
        // Size unknown: every 256 KiB. Tiny: every byte.
        assert!(!worth_telling(0, 200 * 1024, None) && worth_telling(0, 256 * 1024, None));
        assert!(worth_telling(0, 1, Some(50)));
    }
}
