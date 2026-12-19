//! API keys, kept in the Windows Credential Manager: one generic credential per key,
//! under `clawd-pet/<provider id>`, and `clawd-pet/exa` for Exa's. The front end never
//! sees a key: `status` tells the settings page which keys there are, by their last
//! characters.
//!
//! A provider's key goes only to the address it was saved for (`bind`, in
//! `~/.clawd-pet/key-urls.json`, which the front end can't write): the address can be
//! changed through `set_config`, and a page that got to call that could otherwise have
//! the key sent wherever it likes. After a change of address the key is filled in again.

use crate::lock::Locked;
use crate::log::OrLog;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What `which` is for Exa's key; anything else is a provider id.
pub const EXA: &str = "exa";

const PREFIX: &str = "clawd-pet/";

/// One change to the vault at a time from this process: a key is written and read back
/// with no other change landing in between.
static VAULT: Mutex<()> = Mutex::new(());

/// Where each key may go: the file, and provider id -> address.
static BOUND: Mutex<Option<(PathBuf, Map<String, Value>)>> = Mutex::new(None);

fn target(which: &str) -> String {
    format!("{PREFIX}{which}")
}

/// The key for `which`; empty for none.
pub fn key(which: &str) -> String {
    cred::read(&target(which)).or_log(&format!("read the key for {which}")).flatten().unwrap_or_default().trim().to_owned()
}

/// Writes `key` for `which` and reads it back: only a key the vault gives back as
/// written counts as kept.
fn store(which: &str, key: &str) -> Result<(), String> {
    let target = target(which);
    cred::write(&target, key)?;
    match cred::read(&target)? {
        Some(back) if back == key => Ok(()),
        Some(_) => Err("写进去的和读出来的对不上".into()),
        None => Err("写进去了，却读不出来".into()),
    }
}

/// Puts `key` in the vault for `which`, or with an empty one, takes it out.
pub fn set(which: &str, key: &str) -> Result<(), String> {
    let _vault = VAULT.locked();
    let key = key.trim();
    if key.is_empty() {
        return cred::delete(&target(which)).map_err(|e| {
            crate::log::error(format_args!("delete the key for {which}: {e}"));
            format!("没能从 Windows 凭据管理器里删掉：{e}")
        });
    }
    store(which, key).map_err(|e| {
        crate::log::error(format_args!("store the key for {which}: {e}"));
        format!("没能存进 Windows 凭据管理器：{e}")
    })
}

/// Reads where the keys may go, from `dir`.
pub fn load_bindings(dir: &Path) {
    let path = dir.join("key-urls.json");
    let map: Map<String, Value> = crate::store::load(&path);
    *BOUND.locked() = Some((path, map));
}

/// The address `which`'s key was saved for, if it is known.
pub fn bound(which: &str) -> Option<String> {
    let bound = BOUND.locked();
    bound.as_ref()?.1.get(which)?.as_str().map(str::to_owned)
}

/// Lets `which`'s key go to `base` (and nowhere else) from now on; "" is the provider's
/// built-in address.
pub fn bind(which: &str, base: &str) {
    change_bindings(|m| {
        m.insert(which.to_owned(), json!(same_base_form(base)));
    });
}

pub fn unbind(which: &str) {
    change_bindings(|m| {
        m.remove(which);
    });
}

static SAVER: crate::store::Saver = crate::store::Saver::new();

/// As the pet quits: waits for a write under way.
pub fn settle() {
    SAVER.settle();
}

/// Written out of `BOUND`'s lock, which every request with a key waits for.
fn change_bindings(f: impl FnOnce(&mut Map<String, Value>)) {
    let job = {
        let mut bound = BOUND.locked();
        let Some((path, map)) = bound.as_mut() else { return };
        f(map);
        serde_json::to_string_pretty(map).ok().map(|text| (path.clone(), SAVER.number(), text))
    };
    // A failure is logged there; the bindings in memory still hold.
    if let Some((path, n, text)) = job {
        SAVER.write(n, &path, &text, || {});
    }
}

/// An address as compared: no surrounding spaces or trailing slashes, any case.
fn same_base_form(base: &str) -> String {
    base.trim().trim_end_matches('/').to_ascii_lowercase()
}

/// Whether a key saved for `bound` may go to `base`.
pub fn may_go(bound: &str, base: &str) -> bool {
    same_base_form(bound) == same_base_form(base)
}

/// The last four characters of a key long enough not to give much away by them.
fn tail(key: &str) -> String {
    let chars: Vec<char> = key.trim().chars().collect();
    if chars.len() < 12 {
        return String::new();
    }
    chars[chars.len() - 4..].iter().collect()
}

/// The keys there are, for the settings page: `{ keys: { <which>: { tail } }, trouble }`,
/// where `trouble` says why the vault couldn't be read (then `keys` is empty, but there
/// may well be keys in it).
pub fn status() -> Value {
    let mut keys = Map::new();
    let trouble = match cred::list(PREFIX) {
        Ok(list) => {
            for (which, key) in list {
                keys.insert(which, json!({ "tail": tail(&key) }));
            }
            None
        }
        Err(e) => {
            crate::log::error(format_args!("list the keys: {e}"));
            Some(e)
        }
    };
    json!({ "keys": keys, "trouble": trouble })
}

/// The Win32 credential calls. A key goes in as UTF-16, as cmdkey writes one.
#[cfg(windows)]
mod cred {
    use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_MAX_CREDENTIAL_BLOB_SIZE,
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// The last error, worded for the settings page: "拒绝访问，错误码 5".
    fn last_error() -> String {
        let e = std::io::Error::last_os_error();
        let text = e.to_string();
        let text = text.split(" (os error").next().unwrap_or_default().trim().trim_end_matches(['。', '.']);
        format!("{text}，错误码 {}", e.raw_os_error().unwrap_or_default())
    }

    /// The last error, unless it is that there is no such credential.
    fn failed() -> Option<String> {
        (std::io::Error::last_os_error().raw_os_error() != Some(ERROR_NOT_FOUND as i32)).then(last_error)
    }

    unsafe fn secret(c: &CREDENTIALW) -> String {
        if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
            return String::new();
        }
        let blob = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
        let units: Vec<u16> = blob.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
        String::from_utf16_lossy(&units)
    }

    unsafe fn text(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let len = (0..).take_while(|&i| *p.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }

    pub fn read(target: &str) -> Result<Option<String>, String> {
        let name = wide(target);
        let mut c: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut c) == 0 {
                return failed().map_or(Ok(None), Err);
            }
            let s = secret(&*c);
            CredFree(c.cast());
            Ok(Some(s))
        }
    }

    pub fn write(target: &str, secret: &str) -> Result<(), String> {
        let mut blob: Vec<u8> = secret.encode_utf16().flat_map(u16::to_le_bytes).collect();
        if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return Err("密钥太长了".into());
        }
        let (mut name, mut user) = (wide(target), wide("clawd-pet"));
        let c = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            UserName: user.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        if unsafe { CredWriteW(&c, 0) } == 0 {
            return Err(last_error());
        }
        Ok(())
    }

    /// Deleting one there isn't counts as done.
    pub fn delete(target: &str) -> Result<(), String> {
        let name = wide(target);
        if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
            return failed().map_or(Ok(()), Err);
        }
        Ok(())
    }

    /// Every generic credential under `prefix`: (the rest of its target, its secret).
    pub fn list(prefix: &str) -> Result<Vec<(String, String)>, String> {
        let filter = wide(&format!("{prefix}*"));
        let (mut n, mut all): (u32, *mut *mut CREDENTIALW) = (0, std::ptr::null_mut());
        unsafe {
            if CredEnumerateW(filter.as_ptr(), 0, &mut n, &mut all) == 0 {
                return failed().map_or(Ok(Vec::new()), Err);
            }
            let list = std::slice::from_raw_parts(all, n as usize)
                .iter()
                .map(|&c| &*c)
                .filter(|c| c.Type == CRED_TYPE_GENERIC)
                .filter_map(|c| Some((text(c.TargetName).strip_prefix(prefix)?.to_owned(), secret(c))))
                .collect();
            CredFree(all.cast());
            Ok(list)
        }
    }
}

#[cfg(not(windows))]
mod cred {
    const NONE: &str = "只有 Windows 上有凭据管理器";

    pub fn read(_: &str) -> Result<Option<String>, String> {
        Err(NONE.into())
    }

    pub fn write(_: &str, _: &str) -> Result<(), String> {
        Err(NONE.into())
    }

    pub fn delete(_: &str) -> Result<(), String> {
        Err(NONE.into())
    }

    pub fn list(_: &str) -> Result<Vec<(String, String)>, String> {
        Err(NONE.into())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// The tests that use the real vault run one after another: it is one store for the
    /// whole machine, and on the Windows runner a key written while another test wrote,
    /// read and deleted its own sometimes read back as missing.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// A provider id of the test's own, so that tests running side by side don't meet.
    fn which(name: &str) -> String {
        format!("test-{}-{name}", std::process::id())
    }

    /// Deletes the test's credentials when the test ends, failed or not.
    struct Cleanup<'a>(&'a [&'a str]);

    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            for n in self.0 {
                let _ = cred::delete(&target(n));
            }
        }
    }

    #[test]
    fn round_trip() {
        let _serial = SERIAL.locked();
        let w = which("round");
        let _cleanup = Cleanup(&[&w]);
        assert_eq!(cred::read(&target(&w)), Ok(None));
        cred::write(&target(&w), "sk-ünï-密钥-0123").unwrap();
        assert_eq!(cred::read(&target(&w)).unwrap().as_deref(), Some("sk-ünï-密钥-0123"));
        assert!(cred::list(PREFIX).unwrap().iter().any(|(t, k)| *t == w && k == "sk-ünï-密钥-0123"));
        cred::delete(&target(&w)).unwrap();
        assert_eq!(cred::read(&target(&w)), Ok(None));
        // Deleting one there isn't is no failure.
        cred::delete(&target(&w)).unwrap();
        assert!(cred::write(&target(&w), &"k".repeat(2000)).is_err());
    }

    #[test]
    fn sets_and_removes() {
        let _serial = SERIAL.locked();
        let w = which("set");
        let _cleanup = Cleanup(&[&w]);
        set(&w, " sk-abcdefghijklmnop ").unwrap();
        assert_eq!(key(&w), "sk-abcdefghijklmnop");
        assert_eq!(status()["keys"][&w], json!({ "tail": "mnop" }));
        set(&w, "").unwrap();
        assert_eq!(key(&w), "");
        assert_eq!(tail("short"), "");
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;

    #[test]
    fn a_key_goes_only_where_it_was_saved_for() {
        assert!(may_go("https://api.openai.com/v1", "https://API.openai.com/v1/ "));
        assert!(may_go("https://api.openai.com/v1/", "https://api.openai.com/v1"));
        assert!(!may_go("https://api.openai.com/v1", "http://api.openai.com/v1"));
        assert!(!may_go("https://api.openai.com/v1", "https://api.openai.com.evil.example/v1"));
    }
}
