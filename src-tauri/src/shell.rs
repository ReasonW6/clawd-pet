//! What the pet asks of Windows' shell for the pages: opening a link, a file or the pet's
//! folder, picking a folder or a program, and the notification sound.

use crate::log::OrLog;

/// The system's notification sound, as the user's sound scheme has it (none if it has
/// none), for a permission request that came in.
#[tauri::command]
pub fn chime() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT};
        let name: Vec<u16> = "Notification.Default\0".encode_utf16().collect();
        unsafe {
            PlaySoundW(name.as_ptr(), std::ptr::null_mut(), SND_ALIAS | SND_ASYNC | SND_NODEFAULT);
        }
    }
}

#[tauri::command(async)]
pub fn pick_folder() -> Option<String> {
    rfd::FileDialog::new().pick_folder().map(|p| p.to_string_lossy().into_owned())
}

/// Lets the user point at a program; returns its file name, e.g. "chrome.exe".
#[tauri::command(async)]
pub fn pick_program() -> Option<String> {
    let path = rfd::FileDialog::new().add_filter("程序", &["exe"]).pick_file()?;
    Some(path.file_name()?.to_string_lossy().to_lowercase())
}

/// Opens a link from a chat reply in the default browser; only web and mail links.
#[tauri::command]
pub fn open_link(url: String) {
    if let Some(url) = safe_link(&url) {
        shell_open(url);
    }
}

/// Whether a window may go to `url`: only to the pet's own pages. A link followed by mistake
/// (a click the page didn't catch) would otherwise take the window elsewhere, where another
/// site could call the pet's commands, or read the clipboard in the settings.
///
/// `tauri://localhost` (other systems), and `http(s)://tauri.localhost` with no port (Windows'
/// WebView2): `*.localhost` is the computer itself, and with a port it would be any server on it.
pub fn own_page(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        "http" | "https" => url.host_str() == Some("tauri.localhost") && url.port().is_none(),
        _ => false,
    }
}

/// A page asks for a new window, as a link clicked with the middle button or with Shift does:
/// none is made. A web or mail link goes to the default browser instead, as a click on it
/// does (`open_link`).
pub fn no_new_window<R: tauri::Runtime>(url: tauri::Url, _: tauri::webview::NewWindowFeatures) -> tauri::webview::NewWindowResponse<R> {
    open_link(url.into());
    tauri::webview::NewWindowResponse::Deny
}

/// Opens a link or a file in the program Windows has for it. On a thread of its own:
/// starting a browser or mail client can take a moment, and the main thread draws and
/// drags the pet.
pub fn shell_open(target: String) {
    std::thread::spawn(move || shell_execute(&target));
}

/// `shell_open` waiting for the answer: false, and logged, when Windows couldn't open it
/// (no program for the file type, or a policy stopping it). Only the error code goes in the
/// log, not what was being opened.
fn shell_execute(target: &str) -> bool {
    #[cfg(not(windows))]
    {
        let _ = target;
        false
    }
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        // ShellExecute may hand it to a shell extension, which wants COM.
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (verb, target) = (wide("open"), wide(target));
        // Not a real instance: a number above 32 for success, an error code otherwise.
        let code =
            ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) as isize;
        if com {
            CoUninitialize();
        }
        if code <= 32 {
            crate::log::error(format_args!("open a link or file: ShellExecute error {code}"));
        }
        code > 32
    }
}

/// Opens the pet's own folder (`~/.clawd-pet`, the log among its files) in Explorer, for the
/// about page.
#[tauri::command]
pub fn open_data_folder() {
    let Some(dir) = std::env::home_dir().map(|h| h.join(".clawd-pet")) else { return };
    std::process::Command::new("explorer.exe").arg(dir).spawn().or_log("open the pet's folder");
}

/// Opens the log itself, for the about page. `Ok(false)` when there is none: nothing has
/// gone wrong so far. Waits for Windows' answer, off the main thread and on a thread of its
/// own (COM), so the page can say when it couldn't be opened.
#[tauri::command(async)]
pub fn open_log() -> Result<bool, String> {
    let Some(path) = crate::log::path().filter(|p| p.is_file()) else { return Ok(false) };
    let path = path.to_string_lossy().into_owned();
    match std::thread::spawn(move || shell_execute(&path)).join() {
        Ok(true) => Ok(true),
        _ => Err("Windows 没能打开它，可以点「打开文件夹」自己找".into()),
    }
}

/// A link from a reply as it may be opened: parsed and written out again, http(s)
/// with a host, or mailto with only a subject and body (a mail client takes other
/// fields too, attachments among them). Those two keep their text as it was encoded:
/// written out again as a form, a space would come back as "+", which a mail client
/// shows as it is.
fn safe_link(raw: &str) -> Option<String> {
    if raw.len() > 4096 {
        return None;
    }
    let mut url = tauri::Url::parse(raw).ok()?;
    match url.scheme() {
        "http" | "https" if url.host_str().is_some_and(|h| !h.is_empty()) => {}
        "mailto" => {
            let field = |part: &&str| {
                let key = part.split('=').next().unwrap_or_default();
                key.eq_ignore_ascii_case("subject") || key.eq_ignore_ascii_case("body")
            };
            let kept: Vec<&str> = url.query().unwrap_or_default().split('&').filter(field).collect();
            let kept = kept.join("&");
            url.set_query((!kept.is_empty()).then_some(kept.as_str()));
            url.set_fragment(None);
        }
        _ => return None,
    }
    let out = url.to_string();
    (!out.chars().any(char::is_control)).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_pets_own_pages() {
        let own = |u: &str| own_page(&tauri::Url::parse(u).unwrap());
        assert!(own("tauri://localhost/index.html") && own("http://tauri.localhost/settings.html") && own("https://tauri.localhost/"));
        assert!(!own("http://tauri.localhost:1234/") && !own("https://tauri.localhost:8080/") && !own("tauri://evil.example/"));
        assert!(!own("https://example.com/") && !own("http://localhost/") && !own("file:///C:/x.html"));
    }
}
