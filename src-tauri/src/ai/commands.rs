//! The chat's commands, for the pages.

use crate::layout::{on_pet, Layout};
use crate::lock::Locked;
use crate::state::{main_window, AppState};
use std::path::PathBuf;
use tauri::{AppHandle, State};

// ---------- AI chat ----------

#[tauri::command]
pub fn ai_providers() -> &'static [super::Provider] {
    super::PROVIDERS
}

#[tauri::command]
pub fn ai_personas() -> &'static [super::Persona] {
    super::PERSONAS
}

/// The chat's prompt besides the user's instructions and the persona's own words, part by
/// part with the defaults, in the order they go out; the user's rewrites are in the config
/// (`ai.prompts`).
#[tauri::command]
pub fn ai_prompts() -> &'static [super::PromptPart] {
    super::prompts()
}

/// Answers the chat `history` (ending with the user's message) as answer `id`, in `ai`
/// events. `chat` numbers the chat the message is in; `now` is the day it started, in words,
/// and `day` that day as memory counts it; `clock`, the time, when it is worth saying again;
/// `looked`, that the chat has looked at the screen before; `opener`, what the pet said to
/// start the chat, when it did. Gives back what goes after the message in `history` from now
/// on (`ai::Turn::tail`).
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn ai_chat(
    id: u64,
    chat: u64,
    mut history: Vec<super::Turn>,
    now: String,
    day: String,
    clock: Option<String>,
    looked: bool,
    opener: Option<String>,
    carry: Option<String>,
    app: AppHandle,
    state: State<AppState>,
) -> String {
    let cfg = state.config.locked().clone();
    // Where the pet is, if the model may look at the screen it is on.
    let eye = main_window(&app).filter(|_| cfg.ai.screen).and_then(|w| {
        let (p, s) = (w.outer_position().ok()?, w.outer_size().ok()?);
        #[cfg(windows)]
        let hwnd = w.hwnd().ok()?.0 as isize;
        #[cfg(not(windows))]
        let hwnd = 0;
        let (x, y) = on_pet(Layout::of(&cfg), p.x, p.y, s.width as i32, w.scale_factor().ok()?);
        Some(super::Eye { hwnd, x, y })
    });
    let memory = crate::memory::for_chat(chat, &day);
    // Going on with an answer, the message stays as it went out.
    let tail = match history.last() {
        Some(last) if carry.is_some() => last.tail.clone(),
        _ => super::reminder(&cfg.ai, chat, &history, &clock.unwrap_or_default(), looked),
    };
    if let Some(last) = history.last_mut() {
        last.tail = tail.clone();
    }
    let talk = super::Talk {
        chat,
        nickname: cfg.nickname,
        birthday: cfg.birthday,
        now,
        opener: opener.unwrap_or_default(),
        memory: memory.notes,
        memory_whole: memory.whole,
        memory_more: memory.more,
        known: memory.known,
        today: memory.today,
    };
    super::start(app, cfg.ai, id, talk, history, eye, looked, carry);
    tail
}

/// Takes the files the user gives chat number `chat`: `paths`, dropped on the pet, and those
/// written out in `text`, the message they are sending. Only names and sizes come back.
#[tauri::command(async)]
pub fn ai_files(chat: u64, paths: Vec<PathBuf>, text: String) -> Vec<super::files::Shown> {
    let mut files: Vec<_> = paths.iter().map(|path| super::files::attach(chat, path)).collect();
    files.extend(super::files::attach_said(chat, &text));
    files
}

/// The files and folders in the clipboard, pasted into the chat.
#[tauri::command(async)]
pub fn copied_files() -> Vec<PathBuf> {
    crate::drops::copied()
}

/// Takes a picture pasted into chat number `chat` (a header, the picture itself being what is
/// sent), one that is in no file: a screenshot, or copied from a web page.
#[tauri::command(async)]
pub fn ai_picture(request: tauri::ipc::Request) -> Result<super::files::Shown, String> {
    let chat = request.headers().get("chat").and_then(|v| v.to_str().ok()?.parse().ok()).ok_or("no chat")?;
    let tauri::ipc::InvokeBody::Raw(picture) = request.body() else { return Err("no picture".into()) };
    if picture.len() > super::files::MAX_PASTED {
        return Err("这张图太大了".into());
    }
    Ok(super::files::paste(chat, picture.clone()))
}

/// Picture `id` of chat number `chat`, for the page to show: one the user gave it, or a
/// screenshot it looked at. None once it is gone.
#[tauri::command(async)]
pub fn ai_picture_get(chat: u64, id: u64) -> Option<String> {
    super::files::picture_of(chat, id)
}

/// The icon of the site that page `url` is on, which a search of chat number `chat` found or
/// which it read; none for any other page.
#[tauri::command]
pub async fn site_icon(chat: u64, url: String) -> Option<String> {
    super::icons::icon_of(chat, &url).await
}

/// Chat number `chat` is over: its files are let go of.
#[tauri::command]
pub fn ai_files_gone(chat: u64) {
    super::files::close(chat);
}

#[tauri::command]
pub fn ai_cancel() {
    super::stop();
}

/// The models a provider offers, going by the saved settings: a key only ever goes to the
/// address saved with it, not to one a page passes in.
#[tauri::command]
pub async fn ai_models(provider: String, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let ai = state.config.locked().ai.clone();
    super::models(ai, provider).await
}

/// The settings page's "试一下": a hello with the saved provider, key and model.
#[tauri::command]
pub async fn ai_test(state: State<'_, AppState>) -> Result<String, String> {
    let ai = state.config.locked().ai.clone();
    super::test(&ai).await
}

/// The tokens used this month, for the settings page.
#[tauri::command]
pub fn ai_usage() -> super::usage::Month {
    super::usage::this()
}

#[tauri::command]
pub fn ai_key_page(provider: String) {
    // Off the main thread, as every link is opened: starting a browser can take a moment.
    if let Some(url) = super::key_page(&provider) {
        crate::shell::shell_open(url.to_owned());
    }
}

/// Which API keys there are, for the settings page (`secrets::status`), each provider's with
/// `moved` when the address set for it isn't the one it was saved for any more: it isn't sent
/// until it is filled in again, and the page can say so before a request fails on it.
#[tauri::command]
pub fn ai_keys(state: State<'_, AppState>) -> serde_json::Value {
    keys_status(&state)
}

fn keys_status(state: &AppState) -> serde_json::Value {
    let mut status = crate::secrets::status();
    let ai = state.config.locked().ai.clone();
    for (which, key) in status["keys"].as_object_mut().into_iter().flatten() {
        if which != crate::secrets::EXA {
            key["moved"] = (!super::target::key_goes(&ai, which)).into();
        }
    }
    status
}

/// Saves the API key for `which` (a provider id, or "exa") in the Credential Manager;
/// an empty one removes it. Gives back the keys there are then.
#[tauri::command(async)]
pub fn ai_key_set(which: String, key: String, state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    // The key goes only to the address set when it was filled in (the Exa key has no
    // address to set). Without one there's nothing to tie it to. The config's lock let go at
    // once: the vault and the disk may take a while, and moving the pet waits for that lock.
    let address = (which != crate::secrets::EXA).then(|| super::key_address(&state.config.locked().ai, &which));
    if !key.trim().is_empty() && address == Some(None) {
        return Err("先填上 API 地址，再存密钥吧～".into());
    }
    crate::secrets::set(&which, &key)?;
    match address.flatten() {
        Some(address) if !key.trim().is_empty() => crate::secrets::bind(&which, &address),
        _ => crate::secrets::unbind(&which),
    }
    Ok(keys_status(&state))
}
