#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod autostart;
mod claude_app;
mod clock;
mod collection;
mod config;
mod cursor;
mod desktop_sessions;
mod drops;
mod edges;
mod gaze;
mod git;
mod handoff;
mod hooks;
mod hotkeys;
mod layout;
mod lock;
mod log;
mod memory;
mod quit;
mod quota;
mod recap;
mod screen;
mod secrets;
mod server;
mod settings_window;
mod shell;
mod shown;
mod state;
mod store;
mod sysmon;
mod token;
mod tokens;
mod transcript;
mod tray;
mod update;

use crate::lock::Locked;
use crate::log::OrLog;
use config::Config;
use server::Shared;
use state::{main_window, AppState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};

/// Folders watched out of the box: Desktop, Downloads, Documents and Pictures\Screenshots.
fn default_folders(app: &AppHandle) -> Vec<String> {
    let p = app.path();
    [p.desktop_dir(), p.download_dir(), p.document_dir(), p.picture_dir().map(|d| d.join("Screenshots"))]
        .into_iter()
        .flatten()
        .filter(|d| d.is_dir())
        .map(|d| d.to_string_lossy().into_owned())
        .collect()
}

/// Has the pages in it, so there is one of it only.
fn context() -> tauri::Context {
    tauri::generate_context!()
}

fn main() {
    if std::env::args().any(|a| a == "--uninstall") {
        return quit::clean_up();
    }
    // Run only to take the text out of a PDF for the pet that is running.
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some(ai::pictures::SERVE_WRITTEN) {
        return ai::pictures::serve_written();
    }
    // Before there is a window, whose page would go on without the rest, or a port for Claude
    // Code's hooks to wait on.
    while let Some(file) = std::env::home_dir().and_then(|home| store::held(&home.join(".clawd-pet"))) {
        let dialog = rfd::MessageDialog::new().set_title("Clawd Pet").set_description(store::unreadable(&file));
        if dialog.set_buttons(rfd::MessageButtons::OkCancel).show() != rfd::MessageDialogResult::Ok {
            return;
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Every window kept to the pet's own pages (`shell::own_page`): the main window shows
        // what models write, and a page elsewhere could call the pet's commands from there.
        .plugin(tauri::plugin::Builder::<_, ()>::new("own-pages").on_navigation(|_, url| shell::own_page(url)).build())
        .invoke_handler(tauri::generate_handler![
            state::get_config,
            state::set_config,
            layout::set_hit_rects,
            layout::get_edges,
            claude_app::focus_claude,
            handoff::claude_answer,
            shell::chime,
            ai::commands::ai_test,
            ai::commands::ai_usage,
            layout::drag_started,
            quit::quit_now,
            layout::set_peek,
            server::permissions::resolve_permission,
            hotkeys::permission_hotkeys,
            hotkeys::hotkeys_pause,
            hotkeys::hotkey_check,
            tray::menu_items,
            tray::menu_pick,
            layout::set_bubble_need,
            layout::set_chat_room,
            hooks::hooks_installed,
            hooks::hooks_set,
            quota::quota_get,
            claude_app::claude_running,
            quota::statusline_get,
            quota::statusline_set,
            autostart::autostart_get,
            autostart::autostart_set,
            update::update_get,
            update::update_check,
            update::update_idle,
            update::update_install,
            settings_window::open_settings,
            shell::pick_folder,
            shell::pick_program,
            git::git_watch_get,
            git::git_watch_set,
            ai::commands::ai_providers,
            ai::commands::ai_personas,
            ai::commands::ai_prompts,
            ai::commands::ai_chat,
            ai::commands::ai_files,
            ai::commands::ai_files_gone,
            ai::commands::ai_picture,
            ai::commands::ai_picture_get,
            ai::commands::site_icon,
            ai::commands::copied_files,
            ai::commands::ai_cancel,
            ai::commands::ai_models,
            ai::commands::ai_key_page,
            ai::commands::ai_keys,
            ai::commands::ai_key_set,
            shell::open_link,
            shell::open_data_folder,
            shell::open_log,
            layout::chat_focus,
            memory::memory_event,
            memory::memory_reflect,
            memory::memory_dream,
            memory::memory_topic,
            memory::memory_get,
            memory::memory_edit,
            memory::memory_unchange,
            memory::memory_change,
            recap::recap_event,
            recap::recap_get,
            recap::recap_card,
            recap::recap_open,
            tokens::tokens_get,
            collection::collection_known,
            collection::collection_seen,
            collection::collection_cheered,
            collection::collection_get,
            collection::collection_visit
        ])
        .setup(|app| {
            // The port doubles as a single-instance lock.
            let listener = match server::bind() {
                Ok(listener) => listener,
                Err(e) => {
                    // Most likely another pet. If not (another program on the port), the log
                    // says why this one never showed. Not written while that other pet logs
                    // to the same file: only when it isn't answering as one.
                    if !server::pet_answers() {
                        if let Some(dir) = std::env::home_dir().map(|h| h.join(".clawd-pet")) {
                            log::init(&dir);
                            log::error(format_args!("port {} is taken, and not by another pet: {e}", server::PORT));
                            log::flush();
                        }
                    }
                    eprintln!("clawd-pet: port {} busy, another instance is probably running", server::PORT);
                    std::process::exit(0);
                }
            };
            let handle = app.handle().clone();
            // Our files live under the user profile, not AppData: Claude Desktop runs Claude
            // Code in an MSIX container that redirects AppData writes, so a pet started from
            // there (`npm run dev`) would get a config of its own, and git run from there
            // would report to a folder the pet never sees. The user profile itself is shared.
            let data_dir = app.path().home_dir()?.join(".clawd-pet");
            std::fs::create_dir_all(&data_dir).or_log("create the data folder");
            log::init(&data_dir);
            let config_path = data_dir.join("config.json");
            let presets: Vec<(&str, &str)> = ai::PERSONAS.iter().map(|p| (p.id, p.prompt)).collect();
            let mut cfg = Config::load(&config_path, &presets);
            secrets::load_bindings(&data_dir);
            if cfg.sys.folders.is_none() {
                cfg.sys.folders = Some(default_folders(&handle));
                cfg.save(&config_path);
            }
            let config = Arc::new(Mutex::new(cfg.clone()));
            // Before anything writes hooks or the relay, which carry it.
            token::init(&data_dir);
            hooks::upgrade();
            memory::load(data_dir.join("memory"), config.clone());
            ai::usage::load(data_dir.join("usage.json"));
            quota::init(handle.clone(), data_dir.clone());
            quota::refresh_relay();
            collection::load(data_dir.join("collection.json"));
            recap::load(data_dir.join("recap.json"));
            tokens::load(data_dir.join("tokens.json"));
            let shared = Arc::new(Shared::default());
            shared.bubbles.store(cfg.bubbles, Ordering::SeqCst);
            transcript::show_replies(cfg.replies);
            let events = sysmon::Events::new(handle.clone());
            let git_trace = data_dir.join("git-trace");
            std::fs::create_dir_all(&git_trace).or_log("create the git-trace folder");
            git::clear(&git_trace);
            app.manage(AppState {
                config: config.clone(),
                config_path,
                shared: shared.clone(),
                events: events.clone(),
                watcher: Mutex::new(None),
                downloads: app.path().download_dir().ok(),
                git_trace,
                hit_rects: Mutex::new(Vec::new()),
                dragging: AtomicBool::new(false),
                dirty: AtomicBool::new(false),
                stepped_aside: AtomicBool::new(false),
            });
            // Off the main thread: looking for the recycle bins may wait on a slow disk, and
            // nothing shows of the pet until setup is over.
            let watching = handle.clone();
            std::thread::spawn(move || watching.state::<AppState>().rewatch());
            autostart::refresh();
            update::init(&data_dir, quit::before_exit);
            update::spawn(handle.clone(), {
                let config = config.clone();
                move || config.locked().auto_update
            });
            sysmon::spawn_poller(events.clone(), config.clone());
            transcript::init(handle.clone());
            hotkeys::start(handle.clone(), &cfg.hotkeys);
            server::serve(listener, handle.clone(), shared);

            let w = main_window(&handle).expect("main window");
            layout::place_initially(&w, &cfg);
            edges::restore(cfg.peek);
            edges::install(&handle, &w);
            // The one show() (everywhere else it is sysmon::set_shown): tao has to note the
            // window as shown. Made hidden (tauri.conf.json), it would otherwise hide it again
            // at whatever next changes the window's flags, which the cursor loop's first
            // switch of click-through does, and the pet would be gone as it starts.
            w.show()?;

            tray::create(app)?;

            cursor::spawn_background_loop(handle.clone());
            cursor::spawn_saver(handle.clone());
            sysmon::watch_foreground(events, config, move || {
                if let Some(w) = main_window(&handle) {
                    shown::step_aside(&handle, &handle.state::<AppState>(), &w);
                }
            });
            Ok(())
        })
        .on_menu_event(|app, e| tray::on_menu(app, e.id().as_ref()))
        .on_window_event(|window, event| {
            // Closed while taking a new hotkey.
            if window.label() == "settings" && matches!(event, tauri::WindowEvent::Destroyed) {
                hotkeys::pause(false);
            }
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::Moved(p) = event {
                layout::moved(window, *p);
            }
            if let Some(w) = main_window(window.app_handle()) {
                // A DPI change is fitted in edges.rs, after tao has moved the window.
                if let tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) = event {
                    edges::tell(&w);
                }
            }
        })
        .run(context())
        .expect("error while running clawd-pet");
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    fn ui() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui")
    }

    /// The quoted names that follow each `before` in `text`: `invoke("name"`, `src="x.js"`,
    /// `from "./x.js"`, `import("./x.js")`.
    fn after(text: &str, before: &str) -> Vec<String> {
        text.split(before)
            .skip(1)
            .filter_map(|part| {
                let part = part.trim_start();
                let quote = part.chars().next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
                Some(part[1..].chars().take_while(|c| *c != quote).collect())
            })
            .collect()
    }

    /// The scripts a page runs: those it loads, and every module they import, also later on
    /// (`import(...)`). Only imports with the path written out are followed: a module imported
    /// by a path the code puts together would be passed over, and a command only it calls
    /// would go unchecked here (none does so now).
    fn scripts_of(page: &str) -> BTreeSet<String> {
        let html = std::fs::read_to_string(ui().join(page)).unwrap();
        let mut todo = after(&html, "src=");
        let mut seen = BTreeSet::new();
        while let Some(script) = todo.pop() {
            let script = script.trim_start_matches("./").to_string();
            if !script.ends_with(".js") || !seen.insert(script.clone()) {
                continue;
            }
            let text = std::fs::read_to_string(ui().join(&script)).unwrap();
            todo.extend(after(&text, "from "));
            todo.extend(after(&text, "import("));
        }
        seen
    }

    /// The commands a page's scripts call (`invoke("name"`, as all of them do: none passes a
    /// name it worked out).
    fn called(page: &str) -> BTreeSet<String> {
        scripts_of(page).iter().flat_map(|s| after(&std::fs::read_to_string(ui().join(s)).unwrap(), "invoke(")).collect()
    }

    /// The app commands a window's capability lets it call, as command names.
    fn allowed(capability: &str) -> BTreeSet<String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities").join(capability);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        v["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p.as_str()?.strip_prefix("allow-"))
            .map(|c| c.replace('-', "_"))
            .collect()
    }

    #[test]
    fn each_window_may_call_what_its_pages_call_and_no_more() {
        let pet = scripts_of("index.html");
        assert!(["pet.js", "chat.js", "sessions.js", "markdown.js"].iter().all(|s| pet.contains(*s)), "{pet:?}");
        let settings = scripts_of("settings.html");
        assert!(
            ["settings.js", "settings-ai.js", "settings-memory.js", "settings-recap.js", "settings-gallery.js", "levels.js"]
                .iter()
                .all(|s| settings.contains(*s)),
            "{settings:?}"
        );
        assert_eq!(called("index.html"), allowed("main.json"));
        assert_eq!(called("settings.html"), allowed("settings.json"));
    }
}
