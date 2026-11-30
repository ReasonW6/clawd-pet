//! Installs / removes the pet's HTTP hooks in the user's Claude Code settings.
//! Our entries are recognised by their URL prefix, so other hooks are never touched.

use crate::server::PORT;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// Held from reading settings.json to writing it back, by everything that changes it
/// (the hooks here, the status line relay in quota.rs): two changes at once would
/// otherwise each write back what they read, and one would be lost.
static SETTINGS: Mutex<()> = Mutex::new(());

pub fn lock_settings() -> MutexGuard<'static, ()> {
    SETTINGS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Events forwarded to `/event`. PermissionRequest goes to `/permission` separately.
const STATE_EVENTS: &[&str] = &[
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "Stop",
    "StopFailure",
    "SubagentStart",
    "SubagentStop",
    "PreCompact",
    "PostCompact",
    "Notification",
    "Elicitation",
    "ElicitationResult",
];

fn base_url() -> String {
    format!("http://127.0.0.1:{PORT}/clawd-pet/")
}

/// Claude Code's own folder: `CLAUDE_CONFIG_DIR`, or `~/.claude`.
pub fn claude_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .unwrap_or_default();
    PathBuf::from(home).join(".claude")
}

pub fn settings_path() -> PathBuf {
    claude_dir().join("settings.json")
}

fn hook(route: &str, timeout: u32) -> Value {
    let mut headers = Map::new();
    headers.insert("X-Clawd-Entry".into(), json!("$CLAUDE_CODE_ENTRYPOINT"));
    headers.insert(crate::token::HEADER.into(), json!(crate::token::get()));
    json!({
        "type": "http",
        "url": format!("{}{route}", base_url()),
        "timeout": timeout,
        // The entry lets the pet tell terminal / Desktop app / IDE sessions apart; the
        // token tells the server the request comes from a hook (token.rs).
        "headers": headers,
        "allowedEnvVars": ["CLAUDE_CODE_ENTRYPOINT"]
    })
}

/// Puts the current token on each of our hooks that lacks it. Gives back whether
/// one did.
fn add_token(hooks: &mut Map<String, Value>) -> bool {
    let mut changed = false;
    let ours = hooks
        .values_mut()
        .filter_map(Value::as_array_mut)
        .flatten()
        .filter_map(|g| g.get_mut("hooks").and_then(Value::as_array_mut))
        .flatten()
        .filter(|h| is_ours(h));
    for h in ours {
        let Some(o) = h.as_object_mut() else { continue };
        let headers = o.entry("headers").or_insert_with(|| json!({}));
        if !headers.is_object() {
            *headers = json!({});
        }
        if headers[crate::token::HEADER] != crate::token::get() {
            headers[crate::token::HEADER] = json!(crate::token::get());
            changed = true;
        }
    }
    changed
}

/// At start: hooks the user installed with an older pet, or before the token file was
/// made again, get the token. The only change made to settings.json without the user
/// turning a setting on or off, and only to hooks they have turned on. Gives back
/// whether there were such hooks: sessions running now still send what they read
/// when they started (token.rs).
pub fn upgrade() -> bool {
    let _lock = lock_settings();
    let Ok(mut v) = read_settings() else { return false };
    let Some(hooks) = v.get_mut("hooks").and_then(Value::as_object_mut) else { return false };
    if !add_token(hooks) {
        return false;
    }
    if let Err(e) = write_settings(&v) {
        eprintln!("clawd-pet: could not add the token to the hooks: {e}");
    }
    true
}

fn is_ours(h: &Value) -> bool {
    h.get("url")
        .and_then(Value::as_str)
        .is_some_and(|u| u.starts_with(&base_url()))
}

pub fn read_settings() -> Result<Value, String> {
    let path = settings_path();
    match std::fs::read_to_string(&path) {
        Ok(s) if s.trim().is_empty() => Ok(json!({})),
        Ok(s) => serde_json::from_str(&s).map_err(|e| format!("settings.json 解析失败：{e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(format!("读取 settings.json 失败：{e}")),
    }
}

pub fn write_settings(v: &Value) -> Result<(), String> {
    let path = settings_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // The backup is the file from before the pet first changed it: written once, not
    // over by each change after (the hooks and the status line relay share it).
    let backup = path.with_extension("json.clawd-pet.bak");
    if path.exists() && !backup.exists() {
        std::fs::copy(&path, backup).map_err(|e| format!("备份失败：{e}"))?;
    }
    let tmp = path.with_extension("json.clawd-pet.tmp");
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("写入 settings.json 失败：{e}"))
}

/// Remove our handlers; drops matcher groups / events that become empty because of it.
fn strip(hooks: &mut Map<String, Value>) {
    hooks.retain(|_, groups| {
        let Some(arr) = groups.as_array_mut() else { return true };
        arr.retain_mut(|group| {
            let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            let before = list.len();
            list.retain(|h| !is_ours(h));
            !(list.is_empty() && before > 0)
        });
        !arr.is_empty()
    });
}

pub fn is_installed() -> bool {
    let Ok(v) = read_settings() else { return false };
    v.get("hooks")
        .and_then(Value::as_object)
        .is_some_and(|h| {
            h.values()
                .filter_map(Value::as_array)
                .flatten()
                .filter_map(|g| g.get("hooks").and_then(Value::as_array))
                .flatten()
                .any(is_ours)
        })
}

pub fn install() -> Result<(), String> {
    let _lock = lock_settings();
    let mut v = read_settings()?;
    let root = v.as_object_mut().ok_or("settings.json 不是 JSON 对象")?;
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("settings.json 里的 hooks 不是对象")?;
    strip(hooks);
    let mut add = |event: &str, h: Value| {
        let groups = hooks.entry(event).or_insert_with(|| json!([]));
        if let Some(arr) = groups.as_array_mut() {
            arr.push(json!({ "hooks": [h] }));
        }
    };
    for event in STATE_EVENTS {
        add(event, hook("event", 5));
    }
    add("PermissionRequest", hook("permission", 600));
    write_settings(&v)
}

pub fn uninstall() -> Result<(), String> {
    let _lock = lock_settings();
    let mut v = read_settings()?;
    let Some(root) = v.as_object_mut() else { return Ok(()) };
    if let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) {
        strip(hooks);
        if hooks.is_empty() {
            root.remove("hooks");
        }
    }
    write_settings(&v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_goes_on_our_hooks_only() {
        let mut v = json!({
            "PreToolUse": [
                { "hooks": [
                    { "type": "http", "url": format!("{}event", base_url()), "headers": { "X-Clawd-Entry": "$CLAUDE_CODE_ENTRYPOINT" } },
                    { "type": "command", "command": "echo hi" }
                ] }
            ],
            "PermissionRequest": [ { "hooks": [ { "type": "http", "url": format!("{}permission", base_url()) } ] } ],
            "Stop": [ { "hooks": [ { "type": "http", "url": "http://example.com/hook" } ] } ]
        });
        let hooks = v.as_object_mut().unwrap();
        assert!(add_token(hooks));
        let token = crate::token::get();
        assert_eq!(v["PreToolUse"][0]["hooks"][0]["headers"][crate::token::HEADER], token);
        assert_eq!(v["PreToolUse"][0]["hooks"][0]["headers"]["X-Clawd-Entry"], "$CLAUDE_CODE_ENTRYPOINT");
        assert_eq!(v["PreToolUse"][0]["hooks"][1], json!({ "type": "command", "command": "echo hi" }));
        assert_eq!(v["PermissionRequest"][0]["hooks"][0]["headers"][crate::token::HEADER], token);
        assert_eq!(v["Stop"][0]["hooks"][0].get("headers"), None);
        // Already there: nothing to write.
        assert!(!add_token(v.as_object_mut().unwrap()));
    }
}
