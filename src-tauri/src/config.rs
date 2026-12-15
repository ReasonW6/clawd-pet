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
    /// How hard the model thinks: "off" or the name of one of the levels `ai::PROVIDERS`
    /// lists for the model, or of the user's own (`levels`); empty leaves it to the model,
    /// and nothing about it is sent.
    pub reasoning: String,
    /// The model `reasoning` was picked for, as it was named then. A model the provider
    /// says nothing about (`ai::any`) gets the level only when it is that one: picked for
    /// another model, or kept from before this was written, it may not take it.
    pub reasoning_model: String,
    /// The levels the user set up for a model, by its name in lowercase, in place of the
    /// ones `ai::PROVIDERS` lists for it.
    pub levels: BTreeMap<String, Vec<Level>>,
}

/// A reasoning level of the user's own.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Level {
    /// "off", "minimal", "low", "medium", "high", "xhigh" or "max": where it goes on the
    /// settings page's slider.
    pub name: String,
    /// What the provider calls it; empty for the same as its name.
    pub value: String,
}

impl Level {
    /// What goes into the request. "off" has no value: each provider turns thinking off in
    /// a way of its own.
    pub fn sent(&self) -> &str {
        match self.value.trim() {
            "" => &self.name,
            _ if self.name == "off" => &self.name,
            value => value,
        }
    }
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
    /// Who the pet believes it is, as the user rewrote it when that was apart from the persona.
    /// Moved in with the other rewrites no longer sent (`Config::carry_over`).
    pub identity: String,
    /// Who the pet chats as: an id from `ai::PERSONAS`, or of one in `custom_personas`.
    pub persona: String,
    /// Preset personas' prompts as the user rewrote them, by id.
    pub persona_prompts: BTreeMap<String, String>,
    pub custom_personas: Vec<CustomPersona>,
    /// Personas say who the pet is themselves. Not in a config from before they did, where the
    /// user's own are still to be given that (`Config::carry_over`).
    #[serde(default)]
    pub personas_say_who: bool,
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
            persona: "plain".into(),
            persona_prompts: BTreeMap::new(),
            custom_personas: Vec::new(),
            personas_say_who: true,
            prompts: BTreeMap::new(),
            prompt_bases: BTreeMap::new(),
        }
    }
}

/// Who the pet is, as every preset persona starts (ai/prompts.rs).
pub const WHO: &str = "你是 Clawd，住在用户电脑桌面上的橙色像素小螃蟹。";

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
    /// Where to open Claude, "desktop" or "cli" (handoff.rs); empty to be asked when it isn't
    /// clear. Whether to open it is asked all the same while it doesn't run.
    pub claude_end: String,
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
            claude_end: String::new(),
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
    /// `presets`: the preset personas' ids and prompts (`ai::PERSONAS`), for one to carry
    /// over into.
    pub fn load(path: &Path, presets: &[(&str, &str)]) -> Self {
        let mut config: Self = crate::store::load(path);
        // Saved straight away: done again on the next start, it would be done twice.
        if config.carry_over(presets) {
            config.save(path);
        }
        config
    }

    /// Settings kept another way by earlier versions; whether there were any. Emptying the part
    /// of the prompt on how to note things down ("notes") was how to have memory used and
    /// nothing new noted.
    fn carry_over(&mut self, presets: &[(&str, &str)]) -> bool {
        let mut changed = false;
        if self.ai.prompts.get("notes").is_some_and(|t| t.trim().is_empty()) {
            self.memory.learn = false;
            self.ai.prompts.remove("notes");
            self.ai.prompt_bases.remove("notes");
            changed = true;
        }
        let identity = std::mem::take(&mut self.ai.identity);
        changed |= !identity.is_empty();
        if !identity.trim().is_empty() {
            self.ai.prompts.entry("identity".into()).or_insert(identity);
        }
        if !self.ai.personas_say_who {
            self.ai.personas_say_who = true;
            changed = true;
            // Who it is as the user had it: as it always was, in their words, or (emptied) not
            // said at all.
            let who = match self.ai.prompts.get("identity").map(|s| s.trim()) {
                None => Some(WHO.to_owned()),
                Some("") => None,
                Some(who) => Some(who.to_owned()),
            };
            let say = |rest: &str| who.as_ref().map_or_else(|| rest.to_owned(), |who| format!("{who}\n{rest}"));
            // The one it chats as, if it is a preset as it comes: it says who the pet always was.
            let rewritten = |prompts: &BTreeMap<String, String>, id: &str| prompts.get(id).is_some_and(|p| !p.trim().is_empty());
            let unwritten = presets.iter().find(|(id, _)| *id == self.ai.persona && !rewritten(&self.ai.persona_prompts, id));
            let own = self.ai.custom_personas.iter_mut().map(|p| &mut p.prompt);
            for prompt in own.chain(self.ai.persona_prompts.values_mut()).filter(|p| !p.trim().is_empty()) {
                *prompt = say(prompt);
            }
            if let Some((id, preset)) = unwritten.filter(|_| who.as_deref() != Some(WHO)) {
                let rest = preset.strip_prefix(WHO).unwrap_or(preset).trim_start_matches('\n');
                let prompt = say(rest);
                // Nothing left of one that was only who it is: that is left as it comes.
                if !prompt.trim().is_empty() {
                    self.ai.persona_prompts.insert((*id).to_owned(), prompt.trim_end().to_owned());
                }
            }
        }
        changed
    }

    /// Gives back whether it went through.
    pub fn save(&self, path: &Path) -> bool {
        serde_json::to_string_pretty(self).is_ok_and(|s| crate::store::write(path, &s).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESETS: &[(&str, &str)] = &[("plain", WHO), ("cool", "你是 Clawd，住在用户电脑桌面上的橙色像素小螃蟹。\n冷。")];

    #[test]
    fn emptying_how_to_note_things_down_meant_noting_nothing_new() {
        let mut c = Config::default();
        c.ai.prompts.insert("notes".into(), " ".into());
        c.carry_over(PRESETS);
        assert!(!c.memory.learn && !c.ai.prompts.contains_key("notes"));
        // Rewritten, it is shown to the user as no longer sent.
        let mut c = Config::default();
        c.ai.prompts.insert("notes".into(), "我的写法".into());
        c.carry_over(PRESETS);
        assert!(c.memory.learn && c.ai.prompts.contains_key("notes"));
    }

    #[test]
    fn who_it_was_is_kept_to_be_shown() {
        let mut c = Config::default();
        c.ai.identity = "你是一只猫。".into();
        c.carry_over(PRESETS);
        assert!(c.ai.identity.is_empty() && c.ai.prompts["identity"] == "你是一只猫。");
    }

    #[test]
    fn personas_the_user_wrote_are_given_who_it_is_once() {
        let old = r#"{"ai":{"customPersonas":[{"id":"my-1","name":"猫","prompt":"爱睡觉。"},{"id":"my-2","name":"空","prompt":""}],"personaPrompts":{"cool":"话少。"}}}"#;
        let mut c: Config = serde_json::from_str(old).unwrap();
        c.carry_over(PRESETS);
        let given = [c.ai.custom_personas[0].prompt.clone(), c.ai.persona_prompts["cool"].clone()];
        assert_eq!(given, [format!("{WHO}\n爱睡觉。"), format!("{WHO}\n话少。")]);
        assert!(c.ai.custom_personas[1].prompt.is_empty());
        // Saved and loaded again, they stay as they are, as do those of a new user.
        let mut again: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        again.carry_over(PRESETS);
        assert!(again.ai.custom_personas[0].prompt == given[0] && Config::default().ai.personas_say_who);
        // With who it was as they had rewritten it.
        let mut c: Config = serde_json::from_str(old).unwrap();
        c.ai.identity = "你是一只猫。".into();
        c.carry_over(PRESETS);
        assert_eq!(c.ai.custom_personas[0].prompt, "你是一只猫。\n爱睡觉。");
        // A preset as it comes, chatted as: it is rewritten to say the same.
        let old = r#"{"ai":{"persona":"cool","prompts":{"identity":"你是一只猫。"}}}"#;
        let mut c: Config = serde_json::from_str(old).unwrap();
        assert!(c.carry_over(PRESETS) && c.ai.persona_prompts["cool"] == "你是一只猫。\n冷。");
        assert!(!c.carry_over(PRESETS));
        // Emptied, nothing is said of who it is.
        let old = r#"{"ai":{"persona":"cool","personaPrompts":{"plain":"慢。"},"prompts":{"identity":""}}}"#;
        let mut c: Config = serde_json::from_str(old).unwrap();
        c.carry_over(PRESETS);
        assert!(c.ai.persona_prompts["plain"] == "慢。" && c.ai.persona_prompts["cool"] == "冷。");
        // As it always was, a preset as it comes is left as it comes.
        let mut c: Config = serde_json::from_str(r#"{"ai":{"persona":"cool"}}"#).unwrap();
        assert!(c.carry_over(PRESETS) && c.ai.persona_prompts.is_empty());
    }
}
