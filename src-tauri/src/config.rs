use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Browsers and video players, excluded from hiding out of the box: full-screen in
/// one of these is usually a video, and the pet may keep the user company through it.
const BROWSERS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "zen.exe",
    "arc.exe",
    "chromium.exe",
    "floorp.exe",
    "librewolf.exe",
    "waterfox.exe",
    "thorium.exe",
    "360se.exe",
    "360chrome.exe",
    "360chromex.exe",
    "qqbrowser.exe",
    "sogouexplorer.exe",
    "2345explorer.exe",
    "quark.exe",
    "ego.exe",
];

const VIDEO_PLAYERS: &[&str] = &[
    "potplayermini64.exe",
    "potplayermini.exe",
    "vlc.exe",
    "mpv.exe",
    "mpc-hc64.exe",
    "mpc-hc.exe",
    "mpc-be64.exe",
    "mpc-be.exe",
    "kmplayer.exe",
    "wmplayer.exe",
    "microsoft.media.player.exe",
    "kodi.exe",
    "plex.exe",
    "qqplayer.exe",
    "xmp.exe",
    "qqlive.exe",
    "qyclient.exe",
    "qyplayer.exe",
    "youkudesktop.exe",
    "哔哩哔哩.exe",
];

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct SleepWindow {
    /// "HH:MM"; a window whose end is before its start wraps past midnight.
    pub start: String,
    pub end: String,
}

/// Reactions to things the user does outside Claude Code.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SysConfig {
    /// Files arriving in the watched folders (move-in, zip, download, screenshot).
    pub files: bool,
    /// `None` until the first launch fills in the default folders.
    pub folders: Option<Vec<String>>,
    pub trash: bool,
    pub clipboard: bool,
    pub power: bool,
    pub network: bool,
    pub theme: bool,
    pub holidays: bool,
    /// React to the foreground application (process name only).
    pub apps: bool,
}

impl Default for SysConfig {
    fn default() -> Self {
        Self {
            files: true,
            folders: None,
            trash: true,
            clipboard: true,
            power: true,
            network: true,
            theme: true,
            holidays: true,
            apps: false,
        }
    }
}

/// One AI provider's settings, kept per provider so that switching back keeps them.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiProfile {
    /// Empty = the provider's own address.
    pub base_url: String,
    /// Empty = the provider's default model.
    pub model: String,
    /// How hard the model thinks: "off" or one of the levels `ai::PROVIDERS` lists for
    /// the model; empty leaves it to the model, and nothing about it is sent.
    pub reasoning: String,
    /// The model `reasoning` was picked for, as it was named then. A model the provider
    /// says nothing about (`ai::any`) gets the level only when it is that one: picked for
    /// another model, or kept from before this was written, it may not take it.
    pub reasoning_model: String,
}

/// A provider the user added: a name over an address and key of their own (kept in
/// `AiConfig::profiles` under its id, as for the built-in ones).
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CustomProvider {
    pub id: String,
    pub name: String,
    /// The built-in template it works like: "custom" (OpenAI-compatible) or
    /// "custom-anthropic".
    pub kind: String,
}

/// A persona the user added for the chat.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CustomPersona {
    pub id: String,
    pub name: String,
    pub prompt: String,
}

/// Chatting with an AI model in bubbles above the pet.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiConfig {
    /// A double click opens the chat instead of a random act.
    pub enabled: bool,
    /// An id from `ai::PROVIDERS`, or of one in `custom_providers`.
    pub provider: String,
    pub profiles: BTreeMap<String, AiProfile>,
    pub custom_providers: Vec<CustomProvider>,
    /// Give the model a tool that takes a screenshot of the pet's monitor.
    pub screen: bool,
    /// Turn on the provider's own web search, where it has one. Off by default, for
    /// configs from before it too: most providers bill each search.
    pub search: bool,
    /// Search through Exa instead, with a tool the pet runs itself. The settings page
    /// turns `search` off as this goes on and the other way round (unless the provider has
    /// no search of its own); with both on, the chat uses Exa.
    pub exa: bool,
    /// How many times in a row a request that went wrong in passing (the network, the
    /// provider's side: `ai::fail::passing`) is sent again by itself; 0 for never.
    pub retries: u32,
    /// What the user wants of the chat in their own words, sent before everything else
    /// (ai/prompts.rs); empty for nothing.
    pub instructions: String,
    /// Who the pet believes it is, as the user rewrote it before that went to `prompts`
    /// ("identity"), where the settings page moves it; empty for nothing to move.
    pub identity: String,
    /// Who the pet chats as: an id from `ai::PERSONAS`, or of one in `custom_personas`.
    pub persona: String,
    /// Preset personas' prompts as the user rewrote them, by id.
    pub persona_prompts: BTreeMap<String, String>,
    pub custom_personas: Vec<CustomPersona>,
    /// The rest of the chat's prompt as the user rewrote it, by key (ai/prompts.md); empty
    /// leaves that part out, a missing key means the default.
    pub prompts: BTreeMap<String, String>,
    /// For each rewrite, a hash of the default it was written against (made by the
    /// settings page), so that the page can tell when that default has changed since.
    pub prompt_bases: BTreeMap<String, String>,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: "deepseek".into(),
            profiles: BTreeMap::new(),
            custom_providers: Vec::new(),
            screen: false,
            search: false,
            exa: false,
            retries: 3,
            instructions: String::new(),
            identity: String::new(),
            persona: "default".into(),
            persona_prompts: BTreeMap::new(),
            custom_personas: Vec::new(),
            prompts: BTreeMap::new(),
            prompt_bases: BTreeMap::new(),
        }
    }
}

/// What the pet remembers (memory.rs). Only works with the AI chat on as well.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MemoryConfig {
    pub enabled: bool,
    /// Bring up what it remembers in its own bubbles now and then.
    pub proactive: bool,
    /// Go over a chat once it closes for what to remember; off, it only uses what it has.
    pub learn: bool,
    /// Also remember private things the user tells of (health, beliefs...), which it
    /// otherwise leaves out.
    pub sensitive: bool,
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self { enabled: false, proactive: true, learn: true, sensitive: false }
    }
}

/// Global hotkeys that answer the permission bubble (hotkeys.rs), held only while it
/// shows a request. Combos are written like "Ctrl+Shift+Y"; empty for none.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HotkeyConfig {
    pub enabled: bool,
    pub allow: String,
    pub deny: String,
    pub always: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            // Ctrl+Alt: few programs use it, unlike Ctrl+Shift (Chrome's incognito window,
            // JetBrains' Find Action...), whose keys would be taken while the bubble shows.
            allow: "Ctrl+Alt+Y".into(),
            deny: "Ctrl+Alt+N".into(),
            // Always allowing writes a lasting rule: the user sets a combo for it, if any.
            always: String::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    /// Pet size in logical pixels.
    pub size: u32,
    pub x: Option<i32>,
    pub y: Option<i32>,
    /// The window's width (logical) when `x` was saved, so that a window of another width
    /// is placed with the pet where it was. None: saved by a version that didn't say.
    pub width: Option<f64>,
    /// The side of the screen the pet is tucked behind, peeking out; like the position,
    /// owned by the pet window.
    pub peek: Option<crate::edges::Side>,
    /// 0 = calm (no idle activities) … 3 = hyperactive.
    pub liveliness: u8,
    /// How the pet addresses the user in greetings.
    pub nickname: String,
    /// "MM-DD", or empty.
    pub birthday: String,
    /// Greetings, meal-time nudges and other small talk.
    pub chatty: bool,
    /// Once a week, a card in the bubble with what got done together (recap.rs).
    pub weekly_card: bool,
    /// Show Allow/Deny bubbles for Claude Code permission requests.
    pub bubbles: bool,
    /// Play the system's notification sound when one comes in.
    pub perm_sound: bool,
    /// Show the first line of what Claude says above the pet while it works.
    pub replies: bool,
    /// Show how much of the Claude plan's 5-hour and weekly windows is used (quota.rs).
    pub quota: bool,
    pub hotkeys: HotkeyConfig,
    pub sleep_enabled: bool,
    pub sleep_windows: Vec<SleepWindow>,
    /// Minutes without keyboard/mouse input before the pet starts amusing itself.
    pub alone_minutes: u32,
    /// Hide while a full-screen game or video has the pet's monitor.
    pub hide_in_fullscreen: bool,
    /// Programs (file names like "chrome.exe") that don't hide the pet when full-screen.
    pub fullscreen_exclude: Vec<String>,
    /// Check for a new version every few hours, download it and install it when nothing
    /// is going on (update.rs).
    pub auto_update: bool,
    pub sys: SysConfig,
    pub ai: AiConfig,
    pub memory: MemoryConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            size: 200,
            x: None,
            y: None,
            width: None,
            peek: None,
            liveliness: 2,
            nickname: String::new(),
            birthday: String::new(),
            chatty: true,
            weekly_card: true,
            bubbles: true,
            perm_sound: false,
            replies: true,
            quota: true,
            hotkeys: HotkeyConfig::default(),
            sleep_enabled: true,
            sleep_windows: vec![
                SleepWindow { start: "13:00".into(), end: "14:00".into() },
                SleepWindow { start: "22:30".into(), end: "07:00".into() },
            ],
            alone_minutes: 5,
            hide_in_fullscreen: true,
            fullscreen_exclude: BROWSERS.iter().chain(VIDEO_PLAYERS).map(|p| p.to_string()).collect(),
            auto_update: true,
            sys: SysConfig::default(),
            ai: AiConfig::default(),
            memory: MemoryConfig::default(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        let mut config: Self = crate::store::load(path);
        config.carry_over();
        config
    }

    /// Settings kept another way by earlier versions. Emptying the part of the prompt on how
    /// to note things down ("notes") was how to have memory used and nothing new noted.
    fn carry_over(&mut self) {
        if self.ai.prompts.get("notes").is_some_and(|t| t.trim().is_empty()) {
            self.memory.learn = false;
            self.ai.prompts.remove("notes");
            self.ai.prompt_bases.remove("notes");
        }
    }

    /// Gives back whether it went through.
    pub fn save(&self, path: &Path) -> bool {
        serde_json::to_string_pretty(self).is_ok_and(|s| crate::store::write(path, &s).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emptying_how_to_note_things_down_meant_noting_nothing_new() {
        let mut c = Config::default();
        c.ai.prompts.insert("notes".into(), " ".into());
        c.carry_over();
        assert!(!c.memory.learn && !c.ai.prompts.contains_key("notes"));
        // Rewritten, it is shown to the user as no longer sent.
        let mut c = Config::default();
        c.ai.prompts.insert("notes".into(), "我的写法".into());
        c.carry_over();
        assert!(c.memory.learn && c.ai.prompts.contains_key("notes"));
    }
}
