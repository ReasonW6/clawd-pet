//! Updates from GitHub Releases (tauri-plugin-updater): the release workflow publishes a
//! signed NSIS installer and `latest.json`; this checks it, downloads a newer version
//! and runs its installer, which restarts the pet.
//!
//! With `autoUpdate` on, a check runs a minute after start and every 6 hours, and what it
//! downloads is installed by the page once the pet has nothing going on (pet.js). The
//! About page checks and installs on a click either way.

use crate::lock::Locked;
use crate::log::OrLog;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

const FIRST_CHECK: Duration = Duration::from_secs(60);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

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

struct State {
    phase: Phase,
    checked: Option<u64>,
    /// The update downloaded and its installer, held until it is installed.
    ready: Option<(tauri_plugin_updater::Update, Vec<u8>)>,
}

static STATE: Mutex<State> = Mutex::new(State { phase: Phase::Idle, checked: None, ready: None });

/// What to save before the installer takes over: the process exits without the usual quit.
static FLUSH: OnceLock<fn(&AppHandle)> = OnceLock::new();

pub fn init(flush: fn(&AppHandle)) {
    FLUSH.set(flush).ok();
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
        if matches!(st.phase, Phase::Checking | Phase::Downloading { .. } | Phase::Ready { .. }) {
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
    // The installer restarts the pet (`/R`) after it is replaced.
    let handle = app.clone();
    let updater = app
        .updater_builder()
        .installer_arg("/R")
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
                let step = total.map_or(256 * 1024, |t| (t / 100).max(1));
                if got / step != told / step {
                    told = got;
                    set(app, Phase::Downloading { version: version.clone(), got, total });
                }
            },
            || {},
        )
        .await?;
    STATE.locked().ready = Some((update, bytes));
    Ok(Phase::Ready { version, notes })
}

/// Runs the downloaded installer. On success the process exits in there, after `FLUSH`.
pub fn install() -> Result<(), String> {
    let Some((update, bytes)) = STATE.locked().ready.take() else {
        return Err("还没有下载好的新版本".into());
    };
    let result = update.install(&bytes).map_err(|e| e.to_string());
    // Still here: the installer didn't start. It stays downloaded, to try again.
    if let Err(e) = &result {
        crate::log::error(format_args!("install update {}: {e}", update.version));
        STATE.locked().ready = Some((update, bytes));
    }
    result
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
