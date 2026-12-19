//! Runs the tools that a round of the chat called (`Going::run`): what each gives back goes to
//! the model with the next round. Searches and readings that were called next to each other go
//! out at the same time; the rest run one after another, in the order they were called.

use super::exa::{
    exa_fetch, exa_search, norm, seen_add, seen_has, Ask, WebFail, ENOUGH, EXA_CALLS_FREE, EXA_CALLS_KEY, MAX_DEEP, MAX_PAGES, PAGE_CHARS,
    TURN_CHARS, TURN_FLOOR,
};
use super::fail::Fail;
use super::speaker::Speaker;
use super::tools::{opens_pages, Kit, CLAUDE_TOOL, FETCH_TOOL, FILE_TOOL, MAX_NOTES, MEMORY_TOOL, SEARCH_TOOL, SETTING_TOOL, TOOL};
use super::wire::Call;
use super::{emit, files, stopped, Eye, Going, Job, Output, BLIND};
use crate::handoff::{self, End, Way};
use crate::lock::Locked;
use crate::log::OrLog;
use crate::screen;
use base64::Engine;
use futures_util::future::join_all;
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Manager};

/// Screenshots in one turn, and settings it may change.
pub const MAX_SHOTS: usize = 2;
const MAX_SETTINGS: usize = 3;

/// What a call gave back, with its id.
type Given = (String, Result<Output, String>);

/// What the web tools used of a turn's limits, or one of them may: searches and pages read
/// together, the deep searches and the pages among them, and the characters they gave the model.
#[derive(Clone, Copy, Default)]
pub struct Spent {
    pub calls: u32,
    deeps: u32,
    pages: u32,
    chars: usize,
}

impl Spent {
    fn add(&mut self, more: Spent) {
        self.calls += more.calls;
        self.deeps += more.deeps;
        self.pages += more.pages;
        self.chars += more.chars;
    }

    fn give_back(&mut self, less: Spent) {
        self.calls -= less.calls;
        self.deeps -= less.deeps;
        self.pages -= less.pages;
        self.chars -= less.chars;
    }
}

/// A search or a reading that may go out.
struct Errand {
    what: What,
    /// What of the turn's limits is set aside for it.
    aside: Spent,
    /// What of it was turned down, for the model to know.
    note: String,
    /// Its number in the turn, for the page to tell it from others under way.
    n: u32,
}

enum What {
    Search(Ask),
    Read(Vec<String>),
}

/// What an errand came back with, and what of the limits that counts as: only what came back
/// does.
struct Came {
    spent: Spent,
    given: Result<String, String>,
}

impl Going {
    /// Runs `calls` and gives back what each came to, in the order they were called. `kit`: what
    /// the turn goes on with, less what goes once it has looked at the screen; `sees`: the model
    /// takes pictures. Goes wrong only when the chat is closed meanwhile.
    pub(super) async fn run(
        &mut self,
        job: &Job<'_>,
        kit: &mut Kit,
        sees: bool,
        calls: Vec<Call>,
        out: &Speaker<'_>,
    ) -> Result<Vec<Given>, Fail> {
        let online = |c: &Call| job.exa.is_some() && matches!(c.name.as_str(), SEARCH_TOOL | FETCH_TOOL);
        let mut results = Vec::new();
        let mut calls = calls.into_iter().peekable();
        while let Some(call) = calls.next() {
            if stopped(job.id) {
                return Err(Fail::Stopped);
            }
            if online(&call) {
                let mut together = vec![call];
                while let Some(next) = calls.next_if(|c| online(c)) {
                    together.push(next);
                }
                results.extend(self.go_online(job, kit.deep, together, out).await);
                continue;
            }
            let input = &call.input;
            let given = match call.name.as_str() {
                TOOL => self.look(job, kit, sees).await,
                SEARCH_TOOL | FETCH_TOOL => Err("现在上不了网".into()),
                SETTING_TOOL | FILE_TOOL | CLAUDE_TOOL if !kit.basic => Err("现在用不了这个工具".into()),
                FILE_TOOL => self.read_file(job, input, sees).await,
                CLAUDE_TOOL => self.hand_over(job, input, out).await,
                SETTING_TOOL => self.change_setting(job, input),
                MEMORY_TOOL if !kit.memory => Err("现在读不了记忆".into()),
                MEMORY_TOOL => recall(job, input),
                name => Err(format!("没有 {name} 这个工具")),
            };
            results.push((call.id, given));
        }
        Ok(results)
    }

    /// `TOOL`: a screenshot.
    async fn look(&mut self, job: &Job<'_>, kit: &mut Kit, sees: bool) -> Result<Output, String> {
        let Some(eye) = job.eye else { return Err("用户没让你看屏幕".into()) };
        if !sees {
            return Err(BLIND.into());
        }
        if self.shots >= MAX_SHOTS {
            return Err("这一轮已经看过屏幕了，直接回答吧".into());
        }
        self.shots += 1;
        // Nothing opens a link after this in the turn.
        kit.links = false;
        if kit.search && opens_pages(job.t.search) {
            kit.search = false;
            // Without the search, its earlier steps in this turn go too: they name tools the
            // request no longer has.
            for m in self.msgs.iter_mut().filter_map(Value::as_object_mut) {
                m.remove("server_tool_calls");
            }
        }
        emit(job.app, job.id, "look", "");
        let shot = screenshot(eye).await;
        match &shot {
            Ok(jpeg) => emit(job.app, job.id, "look-shot", files::keep_shot(job.chat, jpeg)),
            Err(_) => emit(job.app, job.id, "look-fail", ""),
        }
        shot.map(Output::Shot)
    }

    /// `SETTING_TOOL`: one of the pet's settings, on the user's word.
    fn change_setting(&mut self, job: &Job<'_>, input: &Value) -> Result<Output, String> {
        if self.settings >= MAX_SETTINGS {
            return Err("这一轮已经改了好几项了，接着回复吧".into());
        }
        let said = match crate::state::change_setting(job.app, input["key"].as_str().unwrap_or(""), &input["value"])? {
            Some(said) => said,
            None => return Ok(Output::Text("本来就是这样，没有变。".into())),
        };
        self.settings += 1;
        emit(job.app, job.id, "setting", &said);
        Ok(Output::Text(format!("改好了：{said}。之后按新的设置来。")))
    }

    /// `FILE_TOOL`: a file that the user gave the chat, or one in a folder they gave it.
    async fn read_file(&mut self, job: &Job<'_>, input: &Value, sees: bool) -> Result<Output, String> {
        if self.read + files::PICTURE_CHARS > files::TURN_CHARS {
            return Err("这一轮读得够多了，用读到的回答吧".into());
        }
        let path = input["path"].as_str().unwrap_or("").trim().to_owned();
        if path.is_empty() {
            return Err("没写要读哪个文件，path 写完整路径".into());
        }
        let from = match &input["offset"] {
            Value::String(s) => s.trim().parse().unwrap_or(0),
            n => n.as_u64().unwrap_or(0) as usize,
        };
        emit(job.app, job.id, "file", path.rsplit(['\\', '/']).next().unwrap_or(&path));
        let (chat, asked) = (job.chat, path.clone());
        // Those that went with what has been put shorter as well: not sent along any more, but
        // the user did give them.
        let given: Vec<u64> = job.history.iter().flat_map(|h| h.files.iter().chain(&h.gave).copied()).collect();
        let content = match tauri::async_runtime::spawn_blocking(move || files::read(chat, &given, &asked, from, sees)).await {
            Ok(content) => content,
            Err(e) => Err(e.to_string()),
        };
        if content.is_err() {
            emit(job.app, job.id, "file-fail", "");
        }
        let content = content?;
        let said = files::tell(&path, &content, files::READ_CHARS);
        self.read += match &content {
            files::Content::Pictures { jpegs, .. } => jpegs.len() * files::PICTURE_CHARS,
            _ => said.chars().count(),
        };
        Ok(match content {
            files::Content::Pictures { jpegs, .. } => Output::Pictures(said, jpegs),
            _ => Output::Text(said),
        })
    }

    /// `CLAUDE_TOOL`: work handed over to Claude Code, once a turn.
    async fn hand_over(&mut self, job: &Job<'_>, input: &Value, out: &Speaker<'_>) -> Result<Output, String> {
        if self.handed {
            return Err("这一轮已经交给过 Claude 一次了".into());
        }
        // What it read may have put the task in its mouth: the user looks first.
        let wary = job.looked || self.shots > 0 || self.web.calls > 0 || self.read > 0 || out.online || self.outside;
        let said = hand_over(job.app, job.id, input, wary).await;
        self.handed = said.is_ok();
        said.map(Output::Text)
    }

    /// `SEARCH_TOOL` and `FETCH_TOOL`: goes online for `calls`, all at the same time. What each
    /// may use of the turn's limits is set aside before any of them goes out, and once they are
    /// all back, only what they did use stays taken.
    async fn go_online(&mut self, job: &Job<'_>, deep: bool, calls: Vec<Call>, out: &Speaker<'_>) -> Vec<Given> {
        let left = TURN_CHARS.saturating_sub(self.web.chars);
        let mut errands: Vec<Result<Errand, String>> = Vec::new();
        for call in &calls {
            // Each is to have enough of what is left to be worth going.
            let room = left >= TURN_FLOOR * (errands.iter().flatten().count() + 1);
            let errand = if call.name == SEARCH_TOOL {
                self.may_search(job, &call.input, deep, room)
            } else {
                self.may_read(job, &call.input, room)
            };
            if let Ok(e) = &errand {
                self.web.add(Spent { chars: 0, ..e.aside });
            }
            errands.push(errand);
        }
        // More than there is room for: a share of it for each.
        let wanted: usize = errands.iter().flatten().map(|e| e.aside.chars).sum();
        for e in errands.iter_mut().flatten() {
            if wanted > left {
                e.aside.chars = e.aside.chars * left / wanted;
            }
            self.web.chars += e.aside.chars;
            self.errands += 1;
            e.n = self.errands;
            match &e.what {
                What::Search(ask) => out.goes_online(e.n, "search", std::slice::from_ref(&ask.query)),
                What::Read(urls) => out.goes_online(e.n, "read", urls),
            }
        }
        let back = join_all(errands.into_iter().map(|errand| async move {
            let errand = errand?;
            let came = errand.go(job, out).await;
            Ok((errand.aside, came))
        }));
        let settle = |came: Result<(Spent, Came), String>| {
            let (aside, came) = came?;
            self.web.give_back(aside);
            self.web.add(came.spent);
            came.given.map(Output::Text)
        };
        calls.into_iter().map(|c| c.id).zip(back.await.into_iter().map(settle)).collect()
    }

    /// Searches and pages left of the turn's, together.
    fn calls_left(&self, job: &Job<'_>) -> u32 {
        let most = if job.exa.is_some_and(str::is_empty) { EXA_CALLS_FREE } else { EXA_CALLS_KEY };
        most.saturating_sub(self.web.calls)
    }

    /// The search `input` asks for, or why it can't go out. `room`: there is enough left of the
    /// turn's characters for one more.
    fn may_search(&self, job: &Job<'_>, input: &Value, deep: bool, room: bool) -> Result<Errand, String> {
        let ask = Ask::from(input, deep);
        if ask.query.is_empty() {
            return Err("搜索词是空的，写上要搜什么再搜".into());
        }
        if self.calls_left(job) == 0 {
            return Err("这一轮已经查了好几次了，用查到的回答吧".into());
        }
        if ask.deep() && self.web.deeps >= MAX_DEEP {
            return Err(format!("这一轮已经用了 {MAX_DEEP} 次 deep 了，换 auto 搜，或者用查到的回答吧"));
        }
        if !room {
            return Err(ENOUGH.into());
        }
        let aside = Spent { calls: 1, deeps: u32::from(ask.deep()), pages: 0, chars: ask.most_chars() };
        Ok(Errand { what: What::Search(ask), aside, note: String::new(), n: 0 })
    }

    /// The reading `input` asks for, of those of its pages that may be read, or why it can't go
    /// out. `room`: as for `may_search`.
    fn may_read(&self, job: &Job<'_>, input: &Value, room: bool) -> Result<Errand, String> {
        let asked: Vec<&str> = match &input["urls"] {
            Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
            Value::String(s) => vec![s.as_str()],
            _ => Vec::new(),
        };
        // Earlier in the chat, or in this turn.
        let looked = job.looked || self.shots > 0;
        let mut open: Vec<String> = Vec::new();
        let mut shut: Vec<&str> = Vec::new();
        for u in asked {
            match norm(u).filter(|n| seen_has(job.chat, n, looked)) {
                Some(n) if !open.contains(&n) => open.push(n),
                Some(_) => {}
                None => shut.push(u),
            }
        }
        let mut note = match shut.is_empty() {
            true => String::new(),
            false if looked => format!("这些网址打不开：{}。只能读搜索结果和用户消息里原样出现过的网址；看过屏幕或读过文件以后，读过的网页里提到的网址也不能读。想看就先搜。", shut.join("、")),
            false => format!("这些网址没在搜索结果、用户消息或读过的网页里原样出现过，不能打开：{}。想看就先搜。", shut.join("、")),
        };
        if open.is_empty() {
            return Err(if note.is_empty() { "没给要读的网址".into() } else { note });
        }
        let (calls, pages) = (self.calls_left(job), MAX_PAGES.saturating_sub(self.web.pages));
        let most = calls.min(pages) as usize;
        // Which limit it is, for saying so.
        let full = if pages as usize == most { "能读的页数" } else { "能查的次数" };
        if most == 0 {
            return Err(format!("{note}这一轮{full}用完了，用查到的回答吧"));
        }
        if !room {
            return Err(format!("{note}{ENOUGH}"));
        }
        let over = open.split_off(open.len().min(most));
        if !over.is_empty() {
            note += &format!("这一轮{full}到上限了，没读：{}。", over.join("、"));
        }
        let n = open.len() as u32;
        let aside = Spent { calls: n, deeps: 0, pages: n, chars: PAGE_CHARS * open.len() };
        Ok(Errand { what: What::Read(open), aside, note, n: 0 })
    }
}

impl Errand {
    /// Goes out, and tells the page once it is back.
    async fn go(&self, job: &Job<'_>, out: &Speaker<'_>) -> Came {
        let (key, chat) = (job.exa.unwrap_or_default(), job.chat);
        let started = Instant::now();
        let came = match &self.what {
            What::Search(ask) => exa_search(key, chat, ask, self.aside.chars).await.map(|found| {
                seen_add(chat, found.urls, found.sure);
                let spent = Spent { chars: found.text.chars().count(), ..self.aside };
                (spent, found.text, found.sources)
            }),
            What::Read(urls) => exa_fetch(key, chat, urls, self.aside.chars / urls.len()).await.map(|(text, links, read)| {
                seen_add(chat, links, false);
                // Only the pages that came through count.
                let n = read.len() as u32;
                let spent = Spent { calls: n, deeps: 0, pages: n, chars: text.chars().count() };
                (spent, text, read)
            }),
        };
        let how = if let What::Search(_) = self.what { "search" } else { "read" };
        // What it found first, for the step to show as done with it.
        if let Ok((.., sources)) = &came {
            out.found(self.n, sources);
        }
        over(out, self.n, how, started, came.as_ref().err());
        match came {
            Ok((spent, text, _)) => {
                let given = if self.note.is_empty() { text } else { format!("（{}）\n{text}", self.note) };
                Came { spent, given: Ok(given) }
            }
            Err(f) => Came { spent: Spent::default(), given: Err(format!("{}{}", self.note, f.said)) },
        }
    }
}

/// One of Exa's tools came back, or (`failed`) didn't: how long it took goes into the log with
/// what kind of thing went wrong, to tell a slow search from a slow model. Only the kind: what
/// Exa said may carry the address or the search words.
fn over(out: &Speaker<'_>, n: u32, how: &str, started: Instant, failed: Option<&WebFail>) {
    if let Some(f) = failed {
        crate::log::error(format_args!("exa {how} after {} s: {}", started.elapsed().as_secs(), f.kind));
    }
    out.back_online(n, how, failed.is_none());
}

/// `MEMORY_TOOL`: notes of what the pet remembers, in full.
fn recall(job: &Job<'_>, input: &Value) -> Result<Output, String> {
    let names: Vec<&str> = match &input["names"] {
        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
        Value::String(s) => vec![s.as_str()],
        _ => Vec::new(),
    };
    match names.len() {
        0 => Err("没给要读的笔记名字，照系统提示里写的给".into()),
        n if n > MAX_NOTES => Err(format!("一次最多读 {MAX_NOTES} 条笔记")),
        _ => {
            emit(job.app, job.id, "recall", &names);
            Ok(Output::Text(crate::memory::read(&names)))
        }
    }
}

async fn screenshot(eye: &Eye) -> Result<String, String> {
    let (hwnd, x, y) = (eye.hwnd, eye.x, eye.y);
    let jpeg = tauri::async_runtime::spawn_blocking(move || screen::capture(hwnd, x, y)).await.map_err(|e| e.to_string())??;
    Ok(base64::engine::general_purpose::STANDARD.encode(jpeg))
}

/// The answer whose turn waits for the user to say where to open Claude, and where to tell it:
/// None for nowhere.
type Asked = (u64, tauri::async_runtime::Sender<Option<End>>);
static ASKED: Mutex<Option<Asked>> = Mutex::new(None);

/// What the user said of opening Claude for answer `id` ("claude-ask"): where, or not at all.
pub fn answer_claude(id: u64, end: Option<End>) {
    if let Some((_, tell)) = ASKED.locked().take_if(|(asked, _)| *asked == id) {
        // Fails only once the chat is closed, and then nobody waits for it any more.
        tell.try_send(end).ok();
    }
}

/// Hands the work in `input` over to Claude Code (`CLAUDE_TOOL`), or with none only opens it,
/// once the user has said whether and where if that isn't clear. `wary`: the chat read something
/// someone else wrote (a page, a file, the screen), so the user sees the task first wherever it
/// goes. Gives back what became of it.
async fn hand_over(app: &AppHandle, id: u64, input: &Value, wary: bool) -> Result<String, String> {
    let task = input["task"].as_str().unwrap_or("").trim();
    let bare = task.is_empty();
    // Before the user is asked anything: the model can still put it right.
    let work = if bare { None } else { Some(handoff::Work::new(task, input["folder"].as_str())?) };
    let chosen = End::parse(&app.state::<crate::state::AppState>().config.locked().claude_end);
    let way = tauri::async_runtime::spawn_blocking(move || handoff::way(chosen)).await.map_err(|e| e.to_string())?;
    // Where it may go, and whether the user is asked: as the way to it says, or, settled as
    // it is, only to look the task over (`check`).
    let (ends, check) = match way {
        Way::Nowhere => {
            emit(app, id, "claude-fail", json!({ "why": "没找到 Claude", "bare": bare }));
            return Err("这台电脑上没装 Claude 桌面版，也没装命令行版".into());
        }
        Way::To(end) if bare || !wary => (vec![end], None),
        Way::To(end) => (vec![end], Some(true)),
        Way::Ask(ends) => (ends, Some(false)),
    };
    let end = match check {
        None => ends[0],
        Some(check) => {
            let (tell, mut told) = tauri::async_runtime::channel(1);
            *ASKED.locked() = Some((id, tell));
            emit(app, id, "claude-ask", json!({ "ends": ends, "task": task, "check": check }));
            match told.recv().await.flatten() {
                Some(end) => end,
                None => {
                    emit(app, id, "claude-no", json!({ "bare": bare }));
                    return Ok(if bare {
                        "用户选了不打开 Claude。"
                    } else {
                        "用户选了不打开 Claude，这件事没有交过去。"
                    }
                    .into());
                }
            }
        }
    };
    let Some(work) = work else {
        tauri::async_runtime::spawn_blocking(move || handoff::open(end)).await.or_log("open Claude");
        emit(app, id, "claude", json!({ "end": end, "bare": true }));
        return Ok(match end {
            End::Desktop => "Claude 桌面版打开了，没有填任务。",
            End::Cli => "打开了一个终端窗口，里面是 Claude Code，没有填任务。",
        }
        .into());
    };
    let in_folder = work.give(end);
    emit(app, id, "claude", json!({ "end": end, "bare": false }));
    let done = match end {
        End::Desktop => "任务填进 Claude 桌面版的新会话了，用户在那边按发送才会开始。",
        End::Cli => "打开了一个终端窗口，任务填进 Claude Code 了，用户在那边按回车才会开始。",
    };
    Ok(if in_folder { done.into() } else { format!("{done}给的文件夹不在，是在 Claude 默认的地方开的。") })
}

#[cfg(all(test, windows))]
mod tests {
    use super::super::target::target;
    use super::super::tests::{answer, at, body, http, request, says, turns, windowless, ONE_AT_A_TIME};
    use super::super::{converse, exa, System, CURRENT};
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Condvar};
    use std::time::Duration;
    use tauri::Listener;

    /// Takes Exa's place, answering all who ask at the same time: a search finds one page with
    /// what it asked for in it, but not before `together` of them wait (or nobody else comes
    /// for a while). Gives back the sessions opened, and the most searches it had wait at once.
    fn exa_at_hand(together: usize) -> (Arc<AtomicUsize>, Arc<AtomicUsize>) {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        *exa::STAND_IN.locked() = Some(format!("http://127.0.0.1:{}/mcp", listener.local_addr().unwrap().port()));
        let (sessions, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (opened, waiting) = (sessions.clone(), most.clone());
        std::thread::spawn(move || {
            let here = Arc::new((Mutex::new(0), Condvar::new()));
            for s in listener.incoming() {
                let (mut s, here, opened, waiting) = (s.unwrap(), here.clone(), opened.clone(), waiting.clone());
                std::thread::spawn(move || {
                    let asked = body(&request(&mut s));
                    let reply = match asked["method"].as_str() {
                        Some("initialize") => {
                            opened.fetch_add(1, Ordering::SeqCst);
                            http("200 OK\r\nMcp-Session-Id: s", r#"{"jsonrpc":"2.0","id":1,"result":{}}"#)
                        }
                        Some("tools/call") => {
                            let (count, come) = &*here;
                            let mut n = count.lock().unwrap();
                            *n += 1;
                            waiting.fetch_max(*n, Ordering::SeqCst);
                            come.notify_all();
                            drop(come.wait_timeout_while(n, Duration::from_secs(5), |n| *n < together).unwrap());
                            let query = asked["params"]["arguments"]["query"].as_str().unwrap();
                            let page = json!({ "title": query, "url": format!("https://{query}.com/"), "text": "字".repeat(900) });
                            let found = json!({ "results": [page] }).to_string();
                            let result = json!({ "content": [{ "type": "text", "text": found }] });
                            http("200 OK", &json!({ "jsonrpc": "2.0", "id": 2, "result": result }).to_string())
                        }
                        _ => http("202 Accepted", ""),
                    };
                    s.write_all(reply.as_bytes()).unwrap();
                });
            }
        });
        (sessions, most)
    }

    #[test]
    fn searches_called_together_go_out_together() {
        let _alone = ONE_AT_A_TIME.locked();
        let app = windowless();
        let (tx, rx) = std::sync::mpsc::channel();
        app.listen_any("ai", move |e| tx.send(serde_json::from_str::<Value>(e.payload()).unwrap()).unwrap());
        // As many as may go without a key, and one more than that; one that asks for nothing
        // among them.
        let (sessions, most) = exa_at_hand(EXA_CALLS_FREE as usize);
        let queries = ["q0", "q1", "", "q2", "q3", "q4", "q5", "q6"];
        let (port, rounds) = answer(move |got| {
            if got.contains(r#""role":"tool""#) {
                return says("查到了");
            }
            let call = |(i, q): (usize, &&str)| {
                let function = json!({ "name": SEARCH_TOOL, "arguments": json!({ "query": q }).to_string() });
                json!({ "index": i, "id": format!("c{i}"), "type": "function", "function": function })
            };
            let calls: Vec<Value> = queries.iter().enumerate().map(call).collect();
            let delta = json!({ "choices": [{ "delta": { "tool_calls": calls }, "finish_reason": "tool_calls" }] });
            http("200 OK", &format!("data: {delta}\n\ndata: [DONE]\n\n"))
        });
        let (id, history) = (91, turns(&["都查查"]));
        let (t, system) = (target(&at(port, ""), "test-local", true).unwrap(), System::plain("s"));
        CURRENT.store(id, Ordering::SeqCst);
        exa::seen_open(id);
        let kit = Kit { exa: true, ..Kit::default() };
        let app = app.handle();
        let job =
            Job { app, id, chat: id, t: &t, system: &system, history: &history, eye: None, looked: false, exa: Some(""), kit, retries: 0 };
        let (mut going, mut out) = (None, Speaker { app: Some(app), id, ..Speaker::default() });
        assert!(tauri::async_runtime::block_on(converse(&job, &mut going, "", &mut out)).is_ok_and(|end| end.outside));
        *exa::STAND_IN.locked() = None;
        assert_eq!(out.said, "查到了");

        // All that may go waited at once, in one session.
        assert_eq!((most.load(Ordering::SeqCst), sessions.load(Ordering::SeqCst)), (EXA_CALLS_FREE as usize, 1));
        // Each has what it asked for, in the order they were called; the others are told why not.
        rounds.recv().unwrap();
        let asked = body(&rounds.recv().unwrap());
        let given: Vec<&str> =
            asked["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "tool").map(|m| m["content"].as_str().unwrap()).collect();
        assert_eq!(given.len(), queries.len());
        for (said, q) in given.iter().zip(queries).filter(|(_, q)| !["", "q6"].contains(q)) {
            assert!(said.contains(&format!("标题：{q}\n网址：https://{q}.com/")), "{q}: {said}");
        }
        assert!(given[2].contains("搜索词是空的") && given[7].contains("已经查了好几次了"));
        // Only what came back counts, not what was set aside for it.
        let g = going.unwrap();
        let chars: usize = given[..2].iter().chain(&given[3..7]).map(|s| s.chars().count()).sum();
        assert_eq!((g.web.calls, g.web.deeps, g.web.pages, g.web.chars), (EXA_CALLS_FREE, 0, 0, chars));

        // The page hears of each by its number: all set out, in order, before any is back; what
        // one found right before it is done.
        let told: Vec<(String, u64)> = rx
            .try_iter()
            .filter(|e| e["kind"].as_str().unwrap().starts_with("web-") || e["kind"] == "sources")
            .map(|e| (e["kind"].as_str().unwrap().to_owned(), e["text"]["n"].as_u64().unwrap()))
            .collect();
        let n = EXA_CALLS_FREE as usize;
        assert_eq!(told[..n], (1..=n as u64).map(|i| ("web-start".to_owned(), i)).collect::<Vec<_>>());
        assert_eq!(told.len(), 3 * n);
        for i in 1..=n as u64 {
            let at = |kind: &str| told.iter().position(|(k, of)| k == kind && *of == i).unwrap();
            assert_eq!(at("sources") + 1, at("web-done"));
        }
    }
}
