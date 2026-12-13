//! Files dropped on the pet, and files copied to be pasted into the chat.
//!
//! wry, the webview library under Tauri, takes drops for the page: it gives each window the
//! webview is made of a drop target, once, as the webview is created, and has the webview itself
//! take none. The pet's window is hidden and unfocused at that time, and the webview's windows
//! on top, which the cursor is over, are only made later: they refuse everything, with the "no"
//! cursor (tauri-apps/tauri#14643, tauri-apps/wry#1638). So the ones left out are given a target
//! here, which tells the page what wry's would. Once wry sees to them itself, `cover` can go.
//! A window given a target here has it taken back as it is destroyed (`watch`): the system
//! would hold on to it otherwise. One that won't take a target isn't tried again.

#[cfg(windows)]
pub use imp::{copied, cover};

#[cfg(windows)]
mod imp {
    use crate::log::OrLog;
    use serde_json::{json, Value};
    use std::cell::{Cell, RefCell};
    use std::collections::{HashMap, HashSet};
    use std::path::PathBuf;
    use tauri::{Emitter, WebviewWindow};
    use windows::core::{implement, w, Ref, Result, BOOL};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, POINTL, WPARAM};
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::System::Com::{CoTaskMemFree, IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
    use windows::Win32::System::Ole::{
        IDropTarget, IDropTarget_Impl, OleGetClipboard, OleInitialize, OleUninitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
        CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
    };
    use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
    use windows::Win32::UI::Shell::{DragQueryFileW, IShellItemArray, SHCreateShellItemArrayFromDataObject, HDROP, SIGDN_FILESYSPATH};
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, EnumChildWindows, GetPropW, GetWindowLongPtrW, GetWindowThreadProcessId, SetWindowLongPtrW, GWLP_WNDPROC,
        WM_DESTROY, WM_NCDESTROY, WNDPROC,
    };
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;

    thread_local! {
        /// Windows that wouldn't take a target, by handle: not tried again.
        static REFUSED: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
        /// What the windows given a target here did with their messages before (`watch`).
        static BEFORE: RefCell<HashMap<isize, WNDPROC>> = RefCell::new(HashMap::new());
    }

    /// Has every window of the webview in `w` take files. On the main thread, which the drops
    /// then come in on.
    pub fn cover(w: &WebviewWindow) {
        let Ok(hwnd) = w.hwnd() else { return };
        let mut bare: Vec<HWND> = Vec::new();
        // Safety: the list outlives the call, which is over once it comes back. What it gives
        // back means nothing, its documentation says.
        unsafe {
            EnumChildWindows(Some(hwnd), Some(list_bare), LPARAM(&raw mut bare as isize)).as_bool();
            for child in bare {
                let target: IDropTarget = Target { page: w.clone(), hwnd, takes: Cell::new(false) }.into();
                match RegisterDragDrop(child, &target) {
                    Ok(()) => watch(child),
                    Err(e) => {
                        REFUSED.with_borrow_mut(|r| r.insert(child.0 as isize));
                        crate::log::error(format_args!("take files dropped on the pet: {e}"));
                    }
                }
            }
        }
    }

    /// Adds `hwnd` to the list at `to` if it has no drop target, and hasn't refused one.
    unsafe extern "system" fn list_bare(hwnd: HWND, to: LPARAM) -> BOOL {
        unsafe {
            let refused = REFUSED.with_borrow(|r| r.contains(&(hwnd.0 as isize)));
            if !refused && GetPropW(hwnd, w!("OleDropTargetInterface")).is_invalid() {
                (*(to.0 as *mut Vec<HWND>)).push(hwnd);
            }
        }
        true.into()
    }

    /// Takes the target back from `hwnd` as it is destroyed (WebView2 makes its windows anew
    /// at times): the system holds on to it until then, and never lets go by itself. Only a
    /// window of this thread can be watched; one of another (none so far) keeps it.
    unsafe fn watch(hwnd: HWND) {
        unsafe {
            if GetWindowThreadProcessId(hwnd, None) != GetCurrentThreadId() {
                return;
            }
            let ours: WNDPROC = Some(destroyed);
            let before = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, ours.map_or(0, |f| f as usize as isize));
            if before != 0 {
                // Safety: a window procedure is what GWLP_WNDPROC holds.
                BEFORE.with_borrow_mut(|b| b.insert(hwnd.0 as isize, std::mem::transmute::<isize, WNDPROC>(before)));
            }
        }
    }

    /// The window procedure `watch` puts in front of the window's own.
    unsafe extern "system" fn destroyed(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe {
            let key = hwnd.0 as isize;
            let before = match msg {
                WM_DESTROY => {
                    RevokeDragDrop(hwnd).or_log("let go of a window's drop target");
                    REFUSED.with_borrow_mut(|r| r.remove(&key));
                    BEFORE.with_borrow(|b| b.get(&key).copied())
                }
                // The last message the window gets: its own procedure goes back in front, and
                // has this one too.
                WM_NCDESTROY => {
                    let before = BEFORE.with_borrow_mut(|b| b.remove(&key));
                    // Unless another has come in front of this one since.
                    let ours: WNDPROC = Some(destroyed);
                    if GetWindowLongPtrW(hwnd, GWLP_WNDPROC) == ours.map_or(0, |f| f as usize as isize) {
                        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, before.flatten().map_or(0, |f| f as usize as isize));
                    }
                    before
                }
                _ => BEFORE.with_borrow(|b| b.get(&key).copied()),
            };
            CallWindowProcW(before.flatten(), hwnd, msg, wparam, lparam)
        }
    }

    /// Tells the page of files over the pet in Tauri's own events (`onDragDropEvent`).
    #[implement(IDropTarget)]
    struct Target {
        page: WebviewWindow,
        hwnd: HWND,
        /// What is being dragged over it is files.
        takes: Cell<bool>,
    }

    impl Target {
        fn tell(&self, event: &str, files: Option<&[PathBuf]>, at: &POINTL) {
            let mut p = POINT { x: at.x, y: at.y };
            unsafe { ScreenToClient(self.hwnd, &mut p) }.ok().or_log("place a drop");
            let mut payload = json!({ "position": { "x": p.x, "y": p.y } });
            if let Some(files) = files {
                payload["paths"] = json!(files);
            }
            self.page.emit_to("main", event, payload).or_log("emit a drop");
        }

        /// Copied is all they ever are: whatever else the program they come from would allow
        /// has it think they were moved.
        fn effect(&self) -> DROPEFFECT {
            if self.takes.get() {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            }
        }
    }

    #[allow(non_snake_case)]
    impl IDropTarget_Impl for Target_Impl {
        fn DragEnter(&self, data: Ref<'_, IDataObject>, _: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
            let files = data.as_ref().map(files_in).unwrap_or_default();
            self.takes.set(!files.is_empty());
            if self.takes.get() {
                self.tell("tauri://drag-enter", Some(&files), at);
            }
            unsafe { *effect = self.effect() };
            Ok(())
        }

        fn DragOver(&self, _: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
            if self.takes.get() {
                self.tell("tauri://drag-over", None, at);
            }
            unsafe { *effect = self.effect() };
            Ok(())
        }

        fn DragLeave(&self) -> Result<()> {
            if self.takes.replace(false) {
                self.page.emit_to("main", "tauri://drag-leave", Value::Null).or_log("emit a drop");
            }
            Ok(())
        }

        fn Drop(&self, data: Ref<'_, IDataObject>, _: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
            unsafe { *effect = self.effect() };
            if self.takes.replace(false) {
                let files = data.as_ref().map(files_in).unwrap_or_default();
                self.tell("tauri://drag-drop", Some(&files), at);
            }
            Ok(())
        }
    }

    /// How long the clipboard's owner has to hand over what is in it.
    const CLIPBOARD_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

    /// The files and folders in the clipboard. On a thread of its own: the program the
    /// clipboard came from answers for it, and one that hangs mustn't take the pet with it.
    /// None for one that doesn't answer in time.
    pub fn copied() -> Vec<PathBuf> {
        let (tell, told) = std::sync::mpsc::channel();
        let read = move || {
            // Safety: OLE is set up for this thread, and let go of once it's done with.
            unsafe {
                if OleInitialize(None).or_log("set up OLE for the clipboard").is_none() {
                    return;
                }
                let files = OleGetClipboard().or_log("read the clipboard").map(|data| files_in(&data)).unwrap_or_default();
                OleUninitialize();
                tell.send(files).or_log("hand over the clipboard");
            }
        };
        if std::thread::Builder::new().name("clipboard".into()).spawn(read).or_log("start reading the clipboard").is_none() {
            return Vec::new();
        }
        told.recv_timeout(CLIPBOARD_WAIT).or_log("wait for the clipboard").unwrap_or_default()
    }

    /// Where the files and folders in `data` are; none for anything else.
    fn files_in(data: &IDataObject) -> Vec<PathBuf> {
        let format = FORMATETC {
            cfFormat: CF_HDROP.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        unsafe {
            // Explorer has no such list when a path is too long for it.
            let Ok(mut medium) = data.GetData(&format) else { return items_in(data) };
            let list = HDROP(medium.u.hGlobal.0);
            let path = |i| {
                let mut path = vec![0u16; DragQueryFileW(list, i, None) as usize + 1];
                let n = DragQueryFileW(list, i, Some(&mut path)) as usize;
                PathBuf::from(String::from_utf16_lossy(&path[..n]))
            };
            let paths = (0..DragQueryFileW(list, u32::MAX, None)).map(path).collect();
            ReleaseStgMedium(&mut medium);
            paths
        }
    }

    /// The same by the shell's own list, which also has things that are no files.
    fn items_in(data: &IDataObject) -> Vec<PathBuf> {
        unsafe {
            let Ok(items) = SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(data) else { return Vec::new() };
            let path = |i| {
                let name = items.GetItemAt(i).and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH)).ok()?;
                let path = name.to_string().ok();
                CoTaskMemFree(Some(name.0 as _));
                path.map(PathBuf::from)
            };
            (0..items.GetCount().unwrap_or(0)).filter_map(path).collect()
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::core::HSTRING;
        use windows::Win32::System::Ole::OleInitialize;
        use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName};

        /// As Explorer hands a file over.
        fn explorer(path: &std::path::Path) -> IDataObject {
            unsafe {
                OleInitialize(None).unwrap();
                let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).unwrap();
                item.BindToHandler(None, &BHID_DataObject).unwrap()
            }
        }

        /// A folder of the test's own, gone with it, failed or not.
        struct Dir(std::path::PathBuf);

        impl Drop for Dir {
            fn drop(&mut self) {
                std::fs::remove_dir_all(&self.0).ok();
            }
        }

        /// Where they really are: the temporary folder may be named the short way
        /// (`RUNNER~1`), and what Explorer hands over never is.
        fn real(paths: Vec<std::path::PathBuf>) -> Vec<std::path::PathBuf> {
            paths.iter().map(|p| std::fs::canonicalize(p).unwrap()).collect()
        }

        #[test]
        fn files_are_found_in_what_explorer_hands_over() {
            let dir = Dir(std::env::temp_dir().join(format!("clawd-drops-{}", std::process::id())));
            std::fs::create_dir_all(&dir.0).unwrap();
            let file = dir.0.join("拖 我.txt");
            std::fs::write(&file, "x").unwrap();
            let data = explorer(&file);
            assert_eq!(real(files_in(&data)), real(vec![file.clone()]));
            assert_eq!(real(items_in(&data)), real(vec![file]));
            assert_eq!(real(files_in(&explorer(&dir.0))), real(vec![dir.0.clone()]));
        }
    }
}

#[cfg(not(windows))]
pub fn copied() -> Vec<std::path::PathBuf> {
    Vec::new()
}
