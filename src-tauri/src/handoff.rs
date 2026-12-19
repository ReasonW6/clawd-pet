//! Opening Claude, the desktop app or Claude Code on the command line, with a task typed into
//! a new session where there is one. It goes by the links the two register: they fill the box
//! in and leave sending it to the user, so nothing the chat's model makes up runs by itself.

use crate::lock::Locked;
use crate::state::{apply_config, AppState};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::{AppHandle, State};

/// Where Claude can be opened.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum End {
    Desktop,
    Cli,
}

impl End {
    /// As it is kept in the settings (`Config::claude_end`).
    pub fn name(self) -> &'static str {
        match self {
            End::Desktop => "desktop",
            End::Cli => "cli",
        }
    }

    pub fn parse(name: &str) -> Option<End> {
        [End::Desktop, End::Cli].into_iter().find(|end| end.name() == name)
    }
}

/// Where to open it.
#[derive(Debug, PartialEq)]
pub enum Way {
    /// There is no Claude on this computer.
    Nowhere,
    To(End),
    /// The user has to say, of these.
    Ask(Vec<End>),
}

/// The longest link, with the task as it goes into it (a Chinese character takes nine): more
/// has come through, but not been tried with every version of the two.
const MAX_LINK: usize = 16_000;
/// Characters of a task the command line takes, as its documentation has it.
const MAX_CLI: usize = 5_000;

/// Where to open Claude now. `chosen`: the end the user had it remember
/// (`Config::claude_end`). Only while the desktop app runs is it settled without asking: then
/// what was remembered is opened straight away, the command line too (a new terminal each time).
/// Otherwise nothing is started without asking.
pub fn way(chosen: Option<End>) -> Way {
    pick(&installed(), chosen, running())
}

/// With the desktop app running: what was remembered, as long as it is there, or else that app.
/// Otherwise the user is asked: whether to open what was remembered, or which of those there are.
fn pick(installed: &[End], chosen: Option<End>, running: bool) -> Way {
    let chosen = chosen.filter(|end| installed.contains(end));
    if installed.is_empty() {
        Way::Nowhere
    } else if running {
        Way::To(chosen.unwrap_or(End::Desktop))
    } else {
        Way::Ask(chosen.map_or_else(|| installed.to_vec(), |end| vec![end]))
    }
}

/// The ends that are on this computer. The command line's link is only there once it has been
/// started, and stays in the registry after it is removed, when nothing opens it any more.
pub fn installed() -> Vec<End> {
    let there = [(End::Desktop, running() || opens("claude")), (End::Cli, opens("claude-cli"))];
    there.into_iter().filter(|(_, there)| *there).map(|(end, _)| end).collect()
}

#[cfg(windows)]
fn running() -> bool {
    crate::sysmon::claude_app().is_some()
}

#[cfg(not(windows))]
fn running() -> bool {
    false
}

/// Whether there is a program that opens links of `scheme`.
#[cfg(windows)]
fn opens(scheme: &str) -> bool {
    use windows_sys::Win32::UI::Shell::{AssocQueryStringW, ASSOCSTR_FRIENDLYAPPNAME};
    let scheme: Vec<u16> = scheme.encode_utf16().chain(Some(0)).collect();
    let mut name = [0u16; 260];
    let mut len = name.len() as u32;
    unsafe { AssocQueryStringW(0, ASSOCSTR_FRIENDLYAPPNAME, scheme.as_ptr(), std::ptr::null(), name.as_mut_ptr(), &mut len) == 0 }
}

#[cfg(not(windows))]
fn opens(_scheme: &str) -> bool {
    false
}

/// Opens `end` as the user left it.
pub fn open(end: End) {
    match end {
        End::Desktop => crate::claude_app::focus(None),
        End::Cli => crate::shell::shell_open("claude-cli://open".into()),
    }
}

/// Work for Claude that can be handed over: it fits into the link of either end.
pub struct Work {
    task: String,
    folder: Option<String>,
}

impl Work {
    /// `task`, to be done in `folder` if there is one; or what is wrong with them.
    pub fn new(task: &str, folder: Option<&str>) -> Result<Work, String> {
        let (task, folder) = (task.trim(), folder.map(str::trim).filter(|f| !f.is_empty()));
        if task.is_empty() {
            return Err("没写要 Claude 做什么".into());
        }
        // Not one on another computer, where just looking tells it who is asking. Whether it
        // is there is looked at only once it goes (`give`): else the model could ask after any
        // folder just to find out.
        let local = |f: &str| f.as_bytes().get(1) == Some(&b':') && Path::new(f).is_absolute() && !crate::ai::files::remote(f);
        if folder.is_some_and(|f| !local(f)) {
            return Err("folder 要写这台电脑上的完整路径，比如 D:\\项目".into());
        }
        if [End::Desktop, End::Cli].iter().any(|end| link(*end, task, folder).is_none()) {
            return Err("task 太长了，写短一点（最多约 1500 个汉字）".into());
        }
        Ok(Work { task: task.to_owned(), folder: folder.map(str::to_owned) })
    }

    /// Opens a new session at `end` with it typed in, in its folder if that is there: whether
    /// it was, of one it was given.
    pub fn give(&self, end: End) -> bool {
        let folder = self.folder.as_deref().filter(|f| Path::new(f).is_dir());
        if let Some(link) = link(end, &self.task, folder) {
            crate::shell::shell_open(link);
        }
        folder.is_some() || self.folder.is_none()
    }
}

/// The link for that; None when the task is too long for it.
fn link(end: End, task: &str, folder: Option<&str>) -> Option<String> {
    if end == End::Cli && task.chars().count() > MAX_CLI {
        return None;
    }
    let (start, folder_is) = match end {
        End::Desktop => ("claude://code/new?q=", "&folder="),
        End::Cli => ("claude-cli://open?q=", "&cwd="),
    };
    let folder = folder.map_or_else(String::new, |f| format!("{folder_is}{}", encoded(f)));
    Some(format!("{start}{}{folder}", encoded(task))).filter(|link| link.len() <= MAX_LINK)
}

/// `text` as it goes into a link, spaces as %20: not every reader takes "+" for one.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") })
        .collect()
}

// ---------- commands ----------

/// The user said where to open Claude, or not to (`end`): for the work answer `id` wants to
/// hand over, or with none for the menu's "打开 Claude". `remember`: there from now on. Off
/// the main thread: remembering it waits for the disk.
#[tauri::command(async)]
pub fn claude_answer(id: Option<u64>, end: Option<End>, remember: bool, app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Some(end) = end.filter(|_| remember) {
        let mut config = state.config.locked().clone();
        config.claude_end = end.name().into();
        apply_config(&app, &state, config, true);
    }
    match id {
        Some(id) => crate::ai::answer_claude(id, end),
        None => {
            if let Some(end) = end {
                open(end);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_user_is_asked_only_when_it_is_not_clear() {
        use End::{Cli, Desktop};
        let both = [Desktop, Cli];
        assert_eq!(pick(&[], Some(Cli), false), Way::Nowhere);
        // Running, it takes the task; not running, the user says whether to open it.
        assert_eq!(pick(&both, None, true), Way::To(Desktop));
        assert_eq!(pick(&[Desktop], None, false), Way::Ask(vec![Desktop]));
        assert_eq!(pick(&both, None, false), Way::Ask(vec![Desktop, Cli]));
        // What was remembered, as long as it is still there: where, not whether.
        assert_eq!(pick(&both, Some(Cli), true), Way::To(Cli));
        assert_eq!(pick(&both, Some(Desktop), false), Way::Ask(vec![Desktop]));
        assert_eq!(pick(&both, Some(Cli), false), Way::Ask(vec![Cli]));
        assert_eq!(pick(&[Desktop], Some(Cli), false), Way::Ask(vec![Desktop]));
        assert_eq!(pick(&[Desktop], Some(Cli), true), Way::To(Desktop));
    }

    #[test]
    fn the_task_goes_into_the_link_whole_or_not_at_all() {
        let of = |end, task: &str, folder| link(end, task, folder);
        assert_eq!(of(End::Desktop, "改 a+b&c\n", None).unwrap(), "claude://code/new?q=%E6%94%B9%20a%2Bb%26c%0A");
        assert_eq!(of(End::Cli, "x", Some("D:\\我 的")).unwrap(), "claude-cli://open?q=x&cwd=D%3A%5C%E6%88%91%20%E7%9A%84");
        assert!(of(End::Desktop, &"字".repeat(1700), None).is_some() && of(End::Desktop, &"字".repeat(1800), None).is_none());
        assert!(of(End::Desktop, &"a".repeat(6000), None).is_some() && of(End::Cli, &"a".repeat(6000), None).is_none());
        assert!(Work::new("x", Some(" ")).is_ok() && Work::new(" ", None).is_err());
        assert!(Work::new(&"字".repeat(1800), None).is_err() && Work::new("x", Some("\\\\server\\share")).is_err());
        assert!(Work::new("x", Some("项目")).is_err());
    }

    /// Whether a folder is there is found out only by handing work over in it.
    #[cfg(windows)]
    #[test]
    fn a_folder_that_isnt_there_is_said_the_same_as_one_that_is() {
        assert!(Work::new("x", Some("D:\\没有这个文件夹")).is_ok() && Work::new("x", Some("C:\\Windows")).is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn a_link_nothing_opens_is_told_from_one_that_works() {
        assert!(!opens("clawd-pet-no-such-link"));
    }
}
