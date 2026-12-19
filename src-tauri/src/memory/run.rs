//! Asking the model: going over a chat (`reflect`), a change in the user's words (`change`),
//! and dreaming (`dream`).

use super::events::known;
use super::notes::{Made, Store};
use super::parse::understood;
use super::{cfg, changed, on, with, Hold, Running, DREAMING, FORGETS, MANUAL, OPEN};
use crate::ai;
use crate::config::Config;
use crate::lock::Locked;
use crate::log::OrLog;
use serde::Deserialize;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter};

// ---------------------------------------------------------------- going over a chat

/// A chat, for memory to go over once it closes.
#[derive(Deserialize)]
pub struct ChatLog {
    /// All of it, as it was said.
    pub turns: Vec<ai::Turn>,
    /// The chat looked at the screen or went online, as the front end saw it.
    #[serde(default)]
    pub private: bool,
    /// What the pet said to start the chat, if it did.
    #[serde(default)]
    pub opener: String,
    /// The day, in words.
    #[serde(default)]
    pub today: String,
}

/// What a look back is told about private things, as the user set it.
fn private_rule(cfg: &Config) -> &'static str {
    if cfg.memory.sensitive {
        "健康、信仰这类私事，用户说了就记。"
    } else {
        "健康、信仰、政治、性取向这类私事不记。"
    }
}

const REFUSED_LOOK_BACK: &str = "模型不肯回顾这次聊天";

/// What a request to the model is checked against once it comes back, as it was when the
/// request went out: the times everything was forgotten (`FORGETS`), and lines were
/// (`Store::forgot`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Forgot {
    pub all: u64,
    pub lines: u64,
}

impl Forgot {
    /// Now: under the store's lock, so that nothing is forgotten between this and what is read.
    pub(super) fn now(s: &Store) -> Self {
        Forgot { all: FORGETS.load(Ordering::SeqCst), lines: s.forgot }
    }
}

/// Why what a request brought back is not written.
#[derive(Debug, PartialEq)]
pub(super) enum Stale {
    /// Memory was turned off meanwhile.
    Off,
    /// Everything was forgotten meanwhile.
    AllForgotten,
    /// A line was forgotten meanwhile: what the reply makes of the user may tell of it.
    LineForgotten,
}

/// Whether what a request that went out at `sent` brings back may be written `now`, memory
/// being `on`. `lines`: what it brings is more than changes to lines by number, which a line
/// forgotten since leaves alone in any case (`Store::apply`): what it makes of the user, and
/// what to ask about (`tidy`).
///
/// Known gap: a look back also adds lines, by their text, not by number. A line the user
/// deleted on the settings page while one was on its way may come back with it, as it could
/// before.
pub(super) fn may_write(on: bool, sent: Forgot, now: Forgot, lines: bool) -> Result<(), Stale> {
    if !on {
        Err(Stale::Off)
    } else if now.all != sent.all {
        Err(Stale::AllForgotten)
    } else if lines && now.lines != sent.lines {
        Err(Stale::LineForgotten)
    } else {
        Ok(())
    }
}

/// Chat number `chat` closed on `day`: it is gone over once for what to remember. Where it
/// left off, as `last` (its latest turn) went out, with `history` (the chat as it was sent
/// along, ending with a reply): all of that the provider has cached. A chat that looked at
/// the screen or went online is gone over with only what the user said (`log`), so that
/// nothing on a page or the screen is taken for their words. Not if everything was forgotten
/// during it. Failing, it tries once more a minute later.
pub async fn reflect(app: AppHandle, chat: u64, history: Vec<ai::Turn>, log: ChatLog, day: String, last: Option<ai::Last>) {
    let config = cfg();
    if !on(&config) || !config.memory.learn || ai::part(&config.ai.prompts, "memory").trim().is_empty() {
        return;
    }
    if !log.turns.iter().any(|t| t.role == "user" && !t.text.trim().is_empty()) {
        return;
    }
    let forgets = FORGETS.load(Ordering::SeqCst);
    {
        let open = OPEN.locked();
        if open.chat == chat && open.since != forgets {
            return;
        }
    }
    let _running = Running::new();
    let outside = log.private || last.as_ref().is_none_or(|l| l.outside);
    let answered = history.last().is_some_and(|t| t.role == "assistant");
    for again in [false, true] {
        if again {
            let wait = tauri::async_runtime::spawn_blocking(|| std::thread::sleep(std::time::Duration::from_secs(60)));
            wait.await.or_log("wait to go over a chat again");
            if !on(&cfg()) || FORGETS.load(Ordering::SeqCst) != forgets {
                return;
            }
        }
        let Some(((listing, seen), sent)) = with(|s| (s.numbered(false), Forgot::now(s))) else { return };
        if sent.all != forgets {
            return;
        }
        let ask = ai::fill(ai::inner("reflect"), &[("{私事}", private_rule(&config)), ("{笔记}", &listing)]);
        let system = ai::fill(ai::inner("reflectAlone"), &[("{日期}", &log.today), ("{回顾}", &ask)]);
        let answer = match &last {
            Some(last) if !outside && answered => match ai::ask_after(&config.ai, last, &history, &ask).await {
                // Not in the form asked for: the user's instructions or the persona may have
                // won over it. Asked again apart from the chat, with only the user's words.
                Ok(text) if !understood(&text) => ai::complete(&config.ai, &system, &chat_text(&log), REFUSED_LOOK_BACK).await,
                other => other,
            },
            _ => ai::complete(&config.ai, &system, &chat_text(&log), REFUSED_LOOK_BACK).await,
        };
        // Turned off meanwhile.
        if !on(&cfg()) {
            return;
        }
        // Nothing of the reply goes into the error: it is shown, and logged.
        let answer =
            answer.and_then(|text| if understood(&text) { Ok(text) } else { Err("回顾的回复不是要的格式，这次没记下".into()) });
        match answer {
            Ok(text) => {
                // Under the store's lock, as forgetting is.
                with(|s| {
                    if may_write(on(&cfg()), sent, Forgot::now(s), false).is_ok() {
                        s.state.last_error.clear();
                        s.apply(&text, &seen, &day, false);
                        s.save();
                    }
                });
                changed(&app);
                return;
            }
            Err(e) => fail(&app, e),
        }
    }
}

/// What the user asked for on the memory page, in their own words (`text`): the model writes
/// it as the changes a look back makes, and the lines it writes are the user's. `open`: the
/// note they had open; `today`, the date with its weekday, as the chat is told it, for what
/// they say of days; `day`, the day as memory counts it, for the lines. What it did can be
/// undone (`unchange`) while nothing else has changed the notes since: the model may
/// have misread it, and what it deletes is forgotten. Gives back what it made; nothing of the
/// reply goes into an error, which is shown.
pub async fn change(app: AppHandle, text: String, open: Option<String>, today: String, day: String) -> Result<Made, String> {
    let config = cfg();
    if !on(&config) {
        return Err("记忆没有打开".into());
    }
    let text = text.trim();
    if text.is_empty() {
        return Ok(Made::default());
    }
    let _running = Running::new();
    let Some(((listing, seen), sent)) = with(|s| (s.numbered(false), Forgot::now(s))) else { return Err("记忆还没读进来".into()) };
    let open = open.as_deref().unwrap_or("全部笔记");
    let system = ai::fill(ai::inner("change"), &[("{日期}", &today), ("{打开的}", open), ("{笔记}", &listing)]);
    let reply = ai::complete(&config.ai, &system, text, "模型不肯照这句话改记忆").await?;
    if !understood(&reply) {
        return Err("没看懂要怎么改，换个说法试试".into());
    }
    // Under the store's lock, as forgetting is.
    let made = with(|s| {
        match may_write(on(&cfg()), sent, Forgot::now(s), false) {
            Err(Stale::Off) => return Err("记忆关掉了，这次没改".to_owned()),
            Err(_) => return Err("期间全部忘掉了，这次没改".to_owned()),
            Ok(()) => {}
        }
        let made = s.make_change(&reply, &seen, &day);
        s.save();
        Ok(made)
    })
    .unwrap_or(Ok(Made::default()))?;
    changed(&app);
    Ok(made)
}

/// Undoes the last change asked for in words (`change`); whether it did: not once something
/// else changed the notes since, or with memory off.
pub fn unchange(app: &AppHandle) -> bool {
    if !on(&cfg()) {
        return false;
    }
    let done = with(|s| {
        let done = s.unchange();
        if done {
            s.save();
        }
        done
    })
    .unwrap_or(false);
    if done {
        changed(app);
    }
    done
}

fn fail(app: &AppHandle, e: String) {
    crate::log::error(format_args!("memory: {}", crate::log::outside(&e)));
    with(|s| {
        s.state.last_error = e;
        s.dirty = true;
    });
    changed(app);
}

/// What of one message of the user's goes into going over a chat, in characters: its start
/// and its end, where what it is about is said. A long text pasted in is material, not
/// something to remember word for word.
pub(super) const SAID_HEAD: usize = 1000;
pub(super) const SAID_TAIL: usize = 300;
/// All of a chat that goes, in characters: the latest of it.
pub(super) const CHAT_CHARS: usize = 12_000;

/// `text`, its middle left out if it is long.
fn ends_of(text: &str) -> String {
    let n = text.chars().count();
    if n <= SAID_HEAD + SAID_TAIL {
        return text.to_owned();
    }
    let head: String = text.chars().take(SAID_HEAD).collect();
    let tail: String = text.chars().skip(n - SAID_TAIL).collect();
    format!("{head}……（中间略去 {} 字）……{tail}", n - SAID_HEAD - SAID_TAIL)
}

/// What the user said in a chat, in lines (the ends of long ones), after what the pet opened
/// it with; the latest `CHAT_CHARS` of it. The pet's replies stay out: they may tell what was
/// on the screen or a page.
pub(super) fn chat_text(log: &ChatLog) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !log.opener.trim().is_empty() {
        lines.push(format!("你（先开的口）：{}", log.opener.trim()));
    }
    for t in log.turns.iter().filter(|t| t.role == "user") {
        let text = t.text.trim();
        if !text.is_empty() {
            lines.push(format!("用户：{}", ends_of(text)));
        }
    }
    // From the last line back, the first that no longer fits and all before it go.
    let mut room = CHAT_CHARS;
    let too_much = lines.iter().rposition(|l| {
        let n = l.chars().count() + 1;
        let over = n > room;
        room = room.saturating_sub(n);
        over
    });
    lines[too_much.map_or(0, |i| i + 1)..].join("\n")
}

// ---------------------------------------------------------------- dreaming

/// What set a dream off.
#[derive(Clone, Copy, PartialEq)]
pub enum Why {
    /// The first sleep of a night window.
    Night,
    /// The first sleep of a nap window: it only dreams.
    Nap,
    /// A new day began with the notes to put in order (the pet wasn't asleep that night).
    CatchUp,
    /// The settings page's button: goes ahead even with little new.
    Manual,
}

impl Why {
    pub fn parse(s: &str) -> Why {
        match s {
            "nap" => Why::Nap,
            "manual" => Why::Manual,
            _ => Why::Night,
        }
    }
}

/// Tells the main window it starts (or is done) dreaming, for the dream animations.
pub(super) fn dreaming(app: &AppHandle, on: bool) {
    app.emit_to("main", "dream", on).or_log("emit dream");
}

/// The pet sleeps on the day: with something new to dream about it dreams, and once a day at
/// most the notes are put in order if they need it (`Store::untidy`).
pub async fn dream(app: AppHandle, day: String, why: Why) {
    let config = cfg();
    if !on(&config) {
        return;
    }
    let _running = Running::new();
    let manual = if why == Why::Manual {
        let Some(hold) = Hold::take(&MANUAL) else { return };
        Some(hold)
    } else {
        None
    };
    let Some(_dreaming) = Hold::take(&DREAMING) else { return };
    let (fresh, ask) = with(|s| {
        s.expire(&day);
        let ask = match why {
            Why::Manual => !s.state.notes.is_empty(),
            Why::Nap => false,
            Why::Night | Why::CatchUp => s.untidy(&day),
        };
        s.dirty |= s.state.fresh;
        (std::mem::take(&mut s.state.fresh), ask)
    })
    .unwrap_or_default();
    if !fresh && !ask {
        return;
    }
    dreaming(&app, true);
    let result = if ask { tidy(&config, &day).await } else { Ok(()) };
    dreaming(&app, false);
    // Before the page hears of it.
    drop(manual);
    match result {
        Err(e) if !e.is_empty() => fail(&app, e),
        _ => changed(&app),
    }
}

/// Has the model go over all the notes once, the way Claude's memory is gone over: lines that
/// say one thing put together, those that are over put away, those in the wrong note moved,
/// nothing new added. It says what to change by line number rather than writing them all
/// again. Then what to ask about in the days to come, and what it makes of the user, unless
/// they wrote that.
pub(super) async fn tidy(config: &Config, day: &str) -> Result<(), String> {
    let Some((listing, seen, portrait, days, sent)) = with(|s| {
        let (listing, seen) = s.numbered(true);
        (listing, seen, s.state.portrait.clone(), known(&s.state.bond, day), Forgot::now(s))
    }) else {
        return Err(String::new());
    };
    let last = if portrait.text.is_empty() { "（还没写过）" } else { &portrait.text };
    let write = if portrait.mine { String::new() } else { ai::fill(ai::inner("dreamPortrait"), &[("{上次}", last)]) };
    let system = ai::fill(ai::inner("dream"), &[("{日期}", day), ("{天数}", &days.to_string()), ("{画像}", &write)]);
    let text = ai::complete(&config.ai, &system, &listing, "模型不肯做这次整理").await?;
    with(|s| {
        // Turned off, or something forgotten meanwhile: what it made of the user and would ask
        // about may tell of it. Asked again later, as that is a change.
        if may_write(on(&cfg()), sent, Forgot::now(s), true).is_err() {
            return Err(String::new());
        }
        // Not asked again until something else changes or a few days pass, either way.
        s.state.changes = 0;
        s.state.last_try = day.to_owned();
        s.dirty = true;
        s.tidy(&text, &seen, day)?;
        let st = &mut s.state;
        st.last_dream = day.to_owned();
        st.last_tidied = crate::clock::epoch_ms();
        st.last_error.clear();
        s.save();
        Ok(())
    })
    .unwrap_or(Err(String::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_back_is_written_only_if_nothing_was_forgotten_meanwhile() {
        let sent = Forgot { all: 2, lines: 5 };
        assert_eq!(may_write(true, sent, sent, true), Ok(()));
        assert_eq!(may_write(false, sent, sent, false), Err(Stale::Off));
        // Everything forgotten, whatever it brings.
        for lines in [false, true] {
            assert_eq!(may_write(true, sent, Forgot { all: 3, lines: 0 }, lines), Err(Stale::AllForgotten));
        }
        // A line forgotten: changes by number leave it alone; what is made of the user may tell
        // of it.
        let one_less = Forgot { lines: 6, ..sent };
        assert_eq!(may_write(true, sent, one_less, false), Ok(()));
        assert_eq!(may_write(true, sent, one_less, true), Err(Stale::LineForgotten));
    }

    #[test]
    fn a_long_text_is_gone_over_by_its_ends() {
        let turn = |role: &str, text: String| ai::Turn { role: role.into(), text, ..Default::default() };
        let log = |turns| ChatLog { turns, private: false, opener: "在忙啥？".into(), today: String::new() };
        let long = format!("帮我看看这段日志：{}最后报错了", "行".repeat(50_000));
        let text = chat_text(&log(vec![turn("user", long), turn("assistant", "屏幕上写着密码".into()), turn("user", "谢谢".into())]));
        assert!(
            text.starts_with("你（先开的口）：在忙啥？\n用户：帮我看看这段日志")
                && text.contains("最后报错了")
                && text.ends_with("用户：谢谢")
        );
        // Only what the user said.
        assert!(!text.contains("密码"));
        assert!(text.chars().count() < SAID_HEAD + SAID_TAIL + 100);
        // A long chat: its latest part.
        let text = chat_text(&log((0..60).map(|i| turn("user", format!("{i}{}", "话".repeat(1000)))).collect()));
        assert!(text.chars().count() <= CHAT_CHARS);
        assert!(text.lines().last().unwrap().starts_with("用户：59话") && !text.contains("用户：0话"));
    }
}
