//! Installs / removes the pet's HTTP hooks in the user's Claude Code settings.
//! Our entries are recognised by their URL prefix, so other hooks are never touched.

use crate::lock::Locked;
use crate::log::OrLog;
use crate::server::PORT;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// Held from reading settings.json to writing it back, by everything that changes it
/// (the hooks here, the status line relay in quota.rs): two changes at once would
/// otherwise each write back what they read, and one would be lost.
static SETTINGS: Mutex<()> = Mutex::new(());

pub fn lock_settings() -> MutexGuard<'static, ()> {
    SETTINGS.locked()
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
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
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

/// At start: hooks the user installed before the token file was made again get the
/// token. The only change made to settings.json without the user turning a setting on
/// or off, and only to hooks they have turned on.
pub fn upgrade() {
    let _lock = lock_settings();
    let Ok(mut v) = read_settings() else { return };
    let Some(hooks) = v.get_mut("hooks").and_then(Value::as_object_mut) else { return };
    if add_token(hooks) {
        write_settings(&v).or_log("add the token to the hooks");
    }
}

/// Every hook the pet installs, with the event it is for.
fn wanted() -> impl Iterator<Item = (&'static str, Value)> {
    STATE_EVENTS.iter().map(|event| (*event, hook("event", 5))).chain([("PermissionRequest", hook("permission", 600))])
}

fn is_ours(h: &Value) -> bool {
    h.get("url").and_then(Value::as_str).is_some_and(|u| u.starts_with(&base_url()))
}

pub fn read_settings() -> Result<Value, String> {
    match crate::store::read_text(&settings_path()).map_err(|e| format!("读取 settings.json 失败：{e}"))? {
        Some(s) if !s.trim().is_empty() => serde_json::from_str(&s).map_err(|e| format!("settings.json 解析失败：{e}")),
        _ => Ok(json!({})),
    }
}

pub fn write_settings(v: &Value) -> Result<(), String> {
    let path = settings_path();
    // The backup is the file from before the pet first changed it: written once, not
    // over by each change after (the hooks and the status line relay share it).
    let backup = path.with_extension("json.clawd-pet.bak");
    if path.exists() && !backup.exists() {
        std::fs::copy(&path, backup).map_err(|e| format!("备份失败：{e}"))?;
    }
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    crate::store::write(&path, &text).map_err(|e| format!("写入 settings.json 失败：{e}"))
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

/// Takes our hooks out and puts in the ones the pet installs now.
fn renew(hooks: &mut Map<String, Value>) {
    strip(hooks);
    for (event, h) in wanted() {
        let groups = hooks.entry(event).or_insert_with(|| json!([]));
        if let Some(arr) = groups.as_array_mut() {
            arr.push(json!({ "hooks": [h] }));
        }
    }
}

/// How much of what the pet installs is in settings.json.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HookState {
    Missing,
    /// Some of it: an event has no hook of ours (taken out by hand, or new in this version),
    /// or one from before the hooks were changed. The settings page offers to put them in
    /// again; settings.json isn't changed on its own.
    Outdated,
    Installed,
}

/// Whether `have` does what `want`, one of `wanted`, is there for. Its timeout is left out: one
/// set to another by hand works all the same.
fn does(have: &Value, want: &Value) -> bool {
    have["type"] == want["type"]
        && have["url"] == want["url"]
        && want["headers"].as_object().into_iter().flatten().all(|(name, value)| have["headers"].get(name) == Some(value))
        && want["allowedEnvVars"]
            .as_array()
            .into_iter()
            .flatten()
            .all(|var| have["allowedEnvVars"].as_array().is_some_and(|vars| vars.contains(var)))
}

fn state_in(hooks: &Map<String, Value>) -> HookState {
    let groups = |event: &str| hooks.get(event).and_then(Value::as_array).into_iter().flatten();
    let list = |group: &Value| group.get("hooks").and_then(Value::as_array).cloned().unwrap_or_default();
    if !hooks.keys().any(|event| groups(event).flat_map(list).any(|h| is_ours(&h))) {
        return HookState::Missing;
    }
    // A group with a matcher runs for some tools only.
    let for_all = |group: &&Value| matches!(group.get("matcher").and_then(Value::as_str), None | Some("" | "*"));
    let all = wanted().all(|(event, want)| groups(event).filter(for_all).flat_map(list).any(|h| does(&h, &want)));
    if all {
        HookState::Installed
    } else {
        HookState::Outdated
    }
}

pub fn state() -> HookState {
    let Ok(v) = read_settings() else { return HookState::Missing };
    v.get("hooks").and_then(Value::as_object).map_or(HookState::Missing, state_in)
}

pub fn install() -> Result<(), String> {
    let _lock = lock_settings();
    let mut v = read_settings()?;
    let root = v.as_object_mut().ok_or("settings.json 不是 JSON 对象")?;
    let hooks = root.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or("settings.json 里的 hooks 不是对象")?;
    renew(hooks);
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

// ---------- commands ----------

#[tauri::command(async)]
pub fn hooks_state() -> HookState {
    state()
}

#[tauri::command(async)]
pub fn hooks_set(install: bool) -> Result<HookState, String> {
    if install { self::install() } else { self::uninstall() }.inspect_err(|e| crate::log::error(format_args!("change the hooks: {e}")))?;
    Ok(state())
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

    #[test]
    fn hooks_missing_or_from_before_are_outdated() {
        let mine = json!({ "hooks": [ { "type": "command", "command": "echo hi" } ] });
        let mut fresh = json!({ "PreToolUse": [ mine.clone() ] }).as_object().unwrap().clone();
        assert_eq!(state_in(&Map::new()), HookState::Missing);
        assert_eq!(state_in(&fresh), HookState::Missing);
        renew(&mut fresh);
        assert_eq!(state_in(&fresh), HookState::Installed);

        let after = |change: fn(&mut Map<String, Value>)| {
            let mut hooks = fresh.clone();
            change(&mut hooks);
            let was = state_in(&hooks);
            // Putting them in again always puts it right, and the user's own stays.
            renew(&mut hooks);
            assert_eq!(state_in(&hooks), HookState::Installed);
            assert!(hooks["PreToolUse"].as_array().unwrap().contains(&mine));
            was
        };
        // An event of ours gone, or the permission one.
        assert_eq!(after(|h| drop(h.remove("Stop"))), HookState::Outdated);
        assert_eq!(after(|h| drop(h.remove("PermissionRequest"))), HookState::Outdated);
        // Ours for some tools only.
        assert_eq!(after(|h| h["PostToolUse"][0]["matcher"] = json!("Bash")), HookState::Outdated);
        // As an older version wrote it: no entry, no token, another route.
        assert_eq!(after(|h| h["Stop"][0]["hooks"][0]["allowedEnvVars"] = json!([])), HookState::Outdated);
        assert_eq!(after(|h| h["Stop"][0]["hooks"][0]["headers"] = json!({})), HookState::Outdated);
        assert_eq!(after(|h| h["Stop"][0]["hooks"][0]["url"] = json!(format!("{}stop", base_url()))), HookState::Outdated);
        // What makes no difference: a matcher for everything, another timeout, a header more.
        assert_eq!(after(|h| h["PostToolUse"][0]["matcher"] = json!("*")), HookState::Installed);
        assert_eq!(after(|h| h["PermissionRequest"][0]["hooks"][0]["timeout"] = json!(60)), HookState::Installed);
        assert_eq!(after(|h| h["Stop"][0]["hooks"][0]["headers"]["X-Mine"] = json!("1")), HookState::Installed);
    }

    #[test]
    fn taking_ours_out_leaves_the_users_hooks() {
        let ours = |path: &str| json!({ "type": "http", "url": format!("{}{path}", base_url()) });
        let mine = json!({ "type": "command", "command": "echo hi" });
        let mut v = json!({
            // Ours beside one of the user's: only ours goes.
            "PreToolUse": [ { "matcher": "Bash", "hooks": [ ours("event"), mine.clone() ] } ],
            // Only ours: the group goes, and the event with it.
            "Stop": [ { "hooks": [ ours("event") ] } ],
            // A group of ours and one of the user's: the user's stays.
            "PermissionRequest": [ { "hooks": [ ours("permission") ] }, { "matcher": "Edit", "hooks": [ mine.clone() ] } ],
            // Someone else's server, and a group that was empty already, stay as they are.
            "Notification": [ { "hooks": [ { "type": "http", "url": "http://example.com/hook" } ] }, { "hooks": [] } ]
        });
        let before = v.clone();
        strip(v.as_object_mut().unwrap());
        assert_eq!(v["PreToolUse"], json!([ { "matcher": "Bash", "hooks": [ mine.clone() ] } ]));
        assert!(v.get("Stop").is_none());
        assert_eq!(v["PermissionRequest"], json!([ { "matcher": "Edit", "hooks": [ mine ] } ]));
        assert_eq!(v["Notification"], before["Notification"]);
        // Again: nothing more to take out.
        let once = v.clone();
        strip(v.as_object_mut().unwrap());
        assert_eq!(v, once);
    }
}
