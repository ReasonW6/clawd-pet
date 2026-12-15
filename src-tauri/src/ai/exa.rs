//! Searching and reading pages through Exa.

use super::fail::{clip, describe, error_message, net};
use super::nap;
use super::target::client;
use crate::lock::Locked;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Exa's MCP server, which searches and reads pages without a key too: the free way, a
/// few dozen a day for each IP address, and 429 after that. A list of tools replaces
/// the ones it offers by default, so the plain search stays named beside the others.
const EXA_MCP: &str = "https://mcp.exa.ai/mcp?tools=web_search_exa,web_fetch_exa,web_search_advanced_exa";

/// Exa's own search API, for the deep searches its MCP server doesn't do. Only with a key.
const EXA_REST: &str = "https://api.exa.ai/search";
pub const EXA_KEY_URL: &str = "https://dashboard.exa.ai/api-keys";

/// Exa turns away a client that doesn't name itself (403 for Python's default one).
const USER_AGENT: &str = concat!("clawd-pet/", env!("CARGO_PKG_VERSION"));

/// What the web tools may do in one turn: searches and pages read together, the free
/// way and with a key; deep searches among them; pages among them.
pub const EXA_CALLS_FREE: u32 = 6;
pub const EXA_CALLS_KEY: u32 = 10;
pub const MAX_DEEP: u32 = 2;
pub const MAX_PAGES: u32 = 3;

/// Characters that go to the model: of one search result (and over it, at most as a rule, its
/// number, title, address and date), of a whole search, of a page read, and from the web tools
/// all told in one turn (each round sends them all again).
const RESULT_CHARS: usize = 1000;
const HEAD_CHARS: usize = 400;
const SEARCH_CHARS: usize = 20000;
pub const PAGE_CHARS: usize = 5000;
pub const TURN_CHARS: usize = 60000;

/// Left of the turn's characters, below which the web tools don't run any more.
pub const TURN_FLOOR: usize = 2000;
pub const ENOUGH: &str = "这一轮查到的资料已经够多了，用现有的回答吧";

/// The pages `FETCH_TOOL` may open in a chat, with that chat's number: those its search
/// results gave and those the user's messages have (`true`), and those written out in
/// pages it read (`false`). A link only opens if it is one of these word for word, so
/// the model can't make one up that carries what it saw (a screenshot, the chat) off to
/// whoever reads the logs. Links from pages don't open once the chat has looked at the
/// screen: a page could list thousands of them for the model to pick from by what it saw.
/// Left as it is, at three pages a turn: before that, picking by the memory note or the
/// chat; and after it, a page steering a search and the pick among its results.
static SEEN: Mutex<(u64, BTreeMap<String, bool>)> = Mutex::new((0, BTreeMap::new()));

/// A page the reply can point at by its number (`[3]`), for the front end to show as a label
/// that opens it (cites.js).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Source {
    pub n: usize,
    pub url: String,
    /// Empty for a page read without having been searched for.
    pub title: String,
    pub date: String,
    /// The start of what it says.
    pub about: String,
}

/// Characters of `Source::title` and `Source::about`.
const TITLE_CHARS: usize = 120;
const ABOUT_CHARS: usize = 180;

/// What went wrong with Exa: words for the model, which may carry what a page or a search
/// said (its address, the search words), and for the log only what kind of thing it was
/// (`kind`: a status, "timeout", "crawl"...), as nothing of what was searched or read goes
/// there.
#[derive(Clone, Debug, PartialEq)]
pub struct WebFail {
    pub said: String,
    pub kind: String,
}

impl WebFail {
    fn new(said: impl Into<String>, kind: impl Into<String>) -> Self {
        Self { said: said.into(), kind: kind.into() }
    }
}

/// What kind of thing a request that didn't come back ran into, for the log (`WebFail::kind`).
fn net_kind(e: &reqwest::Error) -> &'static str {
    if e.is_timeout() {
        "timeout"
    } else if e.is_connect() {
        "connect"
    } else {
        "network"
    }
}

/// A page with a number: what it is compared by (`key_of`), its address as it came, and its
/// title, empty for one only read.
struct Numbered {
    key: String,
    url: String,
    title: String,
}

/// The pages with a number, with the chat's: a page keeps its own for the whole chat, so that
/// what an earlier reply pointed at stays what it was.
static NUMBERED: Mutex<(u64, Vec<Numbered>)> = Mutex::new((0, Vec::new()));

/// The number of page `url` in `chat`, a new one if it has none. None for a chat that is over.
fn number(chat: u64, url: &str, title: &str) -> Option<usize> {
    let mut s = NUMBERED.locked();
    if s.0 != chat || url.is_empty() {
        return None;
    }
    let key = key_of(url);
    let i = s.1.iter().position(|p| p.key == key).unwrap_or_else(|| {
        s.1.push(Numbered { key, url: url.to_owned(), title: String::new() });
        s.1.len() - 1
    });
    let page = &mut s.1[i];
    if page.title.is_empty() {
        page.title = title.to_owned();
    }
    Some(i + 1)
}

/// The number page `url` has in `chat`, or would get.
fn numbered(chat: u64, url: &str) -> Option<usize> {
    let s = NUMBERED.locked();
    let key = key_of(url);
    (s.0 == chat && !url.is_empty()).then(|| s.1.iter().position(|p| p.key == key).unwrap_or(s.1.len()) + 1)
}

/// What page `url` is compared by.
fn key_of(url: &str) -> String {
    norm(url).unwrap_or_else(|| url.to_owned())
}

/// Whether page `url` has a number in `chat`: a search found it, or it was read. The model can't
/// have made such an address up.
pub fn has_number(chat: u64, url: &str) -> bool {
    let s = NUMBERED.locked();
    s.0 == chat && norm(url).is_some_and(|url| s.1.iter().any(|p| p.key == url))
}

/// Characters of a title in `told`.
const TOLD_TITLE: usize = 60;

/// Those of the pages `numbers` that `chat` has, each on a line as the model is told of it:
/// its number, title and address. What the searches and the readings gave goes to the model
/// only in the turn they were in; with this, a number in an earlier reply still says which page
/// it is, and the page can be read again.
pub fn told(chat: u64, numbers: &[usize]) -> String {
    let s = NUMBERED.locked();
    let pages = numbers.iter().filter(|_| s.0 == chat).filter_map(|n| Some((*n, s.1.get(n.checked_sub(1)?)?)));
    let line = |(n, p): (usize, &Numbered)| {
        let title = clip(&p.title.split_whitespace().collect::<Vec<_>>().join(" "), TOLD_TITLE);
        format!("[{n}] {title}{}{}", if title.is_empty() { "" } else { " " }, p.url)
    };
    pages.map(line).collect::<Vec<_>>().join("\n")
}

/// Page `url` gets a number in `chat`, as if a search had found it.
#[cfg(test)]
pub fn number_for_test(chat: u64, url: &str, title: &str) {
    number(chat, url, title);
}

/// Starts keeping pages for `chat`, forgetting another chat's.
pub fn seen_open(chat: u64) {
    {
        let mut s = NUMBERED.locked();
        if s.0 != chat {
            *s = (chat, Vec::new());
        }
    }
    if let Ok(mut s) = SEEN.lock() {
        if s.0 != chat {
            *s = (chat, BTreeMap::new());
        }
    }
}

/// `sure`: from search results or the user, rather than from a page.
pub fn seen_add(chat: u64, urls: Vec<String>, sure: bool) {
    if let Ok(mut s) = SEEN.lock() {
        if s.0 == chat {
            for u in urls {
                *s.1.entry(u).or_insert(sure) |= sure;
            }
        }
    }
}

/// Whether `url` (as `norm` gives it) may open; `looked`: the chat has looked at the screen.
pub fn seen_has(chat: u64, url: &str, looked: bool) -> bool {
    SEEN.lock().is_ok_and(|s| s.0 == chat && s.1.get(url).is_some_and(|sure| *sure || !looked))
}

/// A link as it is kept and compared: http or https only, with the scheme and the host
/// in lower case, anything not ASCII in the rest as %XX and escapes in upper case (so a
/// link written either way is the same), and nothing else changed; "www." ones get https
/// in front.
pub fn norm(url: &str) -> Option<String> {
    let url = url.trim();
    let url = if url.get(..4).is_some_and(|w| w.eq_ignore_ascii_case("www.")) { format!("https://{url}") } else { url.to_owned() };
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(end);
    if host.is_empty() || host.chars().any(char::is_whitespace) {
        return None;
    }
    let b = path.as_bytes();
    let hex = |i: usize| b.get(i).is_some_and(u8::is_ascii_hexdigit);
    let mut tail = String::with_capacity(path.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && hex(i + 1) && hex(i + 2) {
            tail.push('%');
            tail.push(b[i + 1].to_ascii_uppercase() as char);
            tail.push(b[i + 2].to_ascii_uppercase() as char);
            i += 3;
        } else if b[i] >= 0x80 {
            tail += &format!("%{:02X}", b[i]);
            i += 1;
        } else {
            tail.push(b[i] as char);
            i += 1;
        }
    }
    Some(format!("{scheme}://{}{tail}", host.to_ascii_lowercase()))
}

/// Punctuation outside ASCII (CJK, full width, curly quotes and dashes), which ends a link.
fn cjk_punct(c: char) -> bool {
    matches!(c, '\u{2000}'..='\u{206F}' | '\u{3000}'..='\u{303F}' | '\u{FE30}'..='\u{FE4F}' | '\u{FF00}'..='\u{FF0F}' | '\u{FF1A}'..='\u{FF20}' | '\u{FF3B}'..='\u{FF40}' | '\u{FF5B}'..='\u{FF65}')
}

/// A link found in text, without the punctuation after it; a closing bracket goes only
/// where it closes nothing in the link.
fn trim_link(mut link: &str) -> &str {
    while let Some(last) = link.chars().last() {
        let open = match last {
            ')' => '(',
            ']' => '[',
            _ => '\0',
        };
        if !(".,;:!?*_".contains(last) || (open != '\0' && link.matches(open).count() < link.matches(last).count())) {
            break;
        }
        link = &link[..link.len() - 1];
    }
    link
}

/// As far (in bytes) as a link is read on into text that isn't ASCII.
const MAX_LINK: usize = 1000;

/// The links written out in `s`. Where one runs on into text that isn't ASCII, that may
/// be part of the link (a Chinese page name) or not (Chinese right after it); and what
/// it ends in may be punctuation after it or part of it (`.../Yahoo!`). So every way of
/// reading it goes in: up to there or on to a space or CJK punctuation, with what it
/// ends in or without. All of them are in the text as written. A "www." in the middle of
/// something (`user@www.a.com`, `sub.www.a.com`) doesn't start one.
pub fn links_in(s: &str) -> Vec<String> {
    // Lower case ASCII only: the same bytes at the same places.
    let lower = s.to_ascii_lowercase();
    let stop = |c: char| c.is_whitespace() || "<>\"'`|{}^\\".contains(c);
    let mut links = Vec::new();
    let mut had = BTreeSet::new();
    let starts = |at: &usize| ["https://", "http://", "www."].iter().any(|w| lower[*at..].starts_with(w));
    let mut i = 0;
    // Goes over the text once: it may be a long one pasted in, full of links.
    while let Some(at) = lower[i..].char_indices().map(|(o, _)| i + o).find(starts) {
        let inside = s[..at].chars().last().is_some_and(|c| c.is_ascii_alphanumeric() || ".@".contains(c));
        if lower[at..].starts_with("www.") && inside {
            i = at + 4;
            continue;
        }
        let ascii = s[at..].find(|c: char| stop(c) || !c.is_ascii()).map_or(s.len(), |e| at + e);
        // Not all through a long text that has none of these.
        let end = s.floor_char_boundary(at + MAX_LINK).max(ascii);
        let full = s[at..end].find(|c: char| stop(c) || cjk_punct(c)).map_or(end, |e| at + e);
        for run in [&s[at..full], &s[at..ascii]] {
            for link in [trim_link(run), run] {
                if let Some(link) = norm(link).filter(|l| had.insert(l.clone())) {
                    links.push(link);
                }
            }
        }
        // A "www." inside the ASCII part went with it; a link right after the Chinese is
        // looked for on its own.
        i = ascii.max(at + 1);
    }
    links
}

#[cfg(not(test))]
fn exa_mcp() -> String {
    EXA_MCP.to_owned()
}

/// The stand-in for Exa's MCP server that a test started, once it has.
#[cfg(test)]
pub static STAND_IN: Mutex<Option<String>> = Mutex::new(None);

#[cfg(test)]
fn exa_mcp() -> String {
    STAND_IN.locked().clone().unwrap_or_else(|| EXA_MCP.to_owned())
}

/// The MCP session with Exa, kept between searches: (the key it was opened with, its id).
static EXA_SESSION: Mutex<Option<(String, String)>> = Mutex::new(None);

/// The JSON-RPC reply to request `id` in what Exa sent: plain JSON, or server-sent
/// events with it in one of the data lines. Other messages (progress notifications,
/// anything without a result or an error) and anything that isn't JSON don't count.
fn rpc_reply(text: &str, id: u64) -> Option<Value> {
    text.lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .chain(std::iter::once(text))
        .filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok())
        .flat_map(|v| match v {
            Value::Array(batch) => batch,
            v => vec![v],
        })
        .find(|v| v["id"] == id && (v.get("result").is_some() || v.get("error").is_some()))
}

/// One JSON-RPC message to Exa's MCP server. Gives back the session id the reply names
/// and the reply to the message's id (None for a notification, or if no reply came);
/// or the status (0 for the network, with what kind of trouble it was) and what went wrong.
async fn exa_rpc(key: &str, session: Option<&str>, body: &Value) -> Result<(Option<String>, Option<Value>), RpcFail> {
    let at = exa_mcp();
    let mut rb = client(&at)
        .post(&at)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("user-agent", USER_AGENT);
    if !key.is_empty() {
        rb = rb.header("x-api-key", key);
    }
    if let Some(s) = session {
        rb = rb.header("mcp-session-id", s);
    }
    let resp = rb.body(body.to_string()).send().await.map_err(RpcFail::net)?;
    let status = resp.status().as_u16();
    let header = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let (sid, again) = (header("mcp-session-id"), header("retry-after").and_then(|s| s.trim().parse().ok()));
    let text = resp.text().await.map_err(RpcFail::net)?;
    if !(200..300).contains(&status) {
        return Err(RpcFail { status, said: error_message(&text), kind: "status", again });
    }
    let msg = body["id"].as_u64().and_then(|id| rpc_reply(&text, id));
    Ok((sid, msg))
}

/// A JSON-RPC message to Exa that went wrong: the status (0 for the network), what went wrong,
/// what kind of thing that was (`WebFail::kind`), and in how many seconds to come again, where
/// it says.
struct RpcFail {
    status: u16,
    said: String,
    kind: &'static str,
    again: Option<u64>,
}

impl RpcFail {
    fn net(e: reqwest::Error) -> Self {
        let kind = net_kind(&e);
        Self { status: 0, said: describe(net(e)), kind, again: None }
    }
}

/// Without a key, Exa's MCP server takes two calls a second from one address and 50 a day (its
/// api/mcp.ts; a window that slides, over seconds of its own clock). So two go at once, and
/// those right after them this far apart.
const FREE_GAP: Duration = Duration::from_millis(600);

/// When the latest two calls without a key went, or are to go.
static FREE: Mutex<[Option<Instant>; 2]> = Mutex::new([None; 2]);

/// When a call without a key may go that is ready `now`, the latest two being at `last`.
fn free_turn(last: [Option<Instant>; 2], now: Instant) -> Instant {
    match last {
        [Some(one), Some(other)] if now < one + FREE_GAP * 3 => now.max(one + FREE_GAP * 2).max(other + FREE_GAP),
        _ => now,
    }
}

/// Waits until one more call without a key may go.
async fn wait_turn() {
    let now = Instant::now();
    let at = {
        let mut last = FREE.locked();
        let at = free_turn(*last, now);
        *last = [last[1], Some(at)];
        at
    };
    if at > now {
        nap(at - now).await;
    }
}

/// Told to come again within this many seconds, it was too many for a moment, not for the day.
const SOON: u64 = 5;

/// `call`s one of Exa's tools in the session `sid`: without a key when its turn comes, and once
/// more when it was too many for a moment all the same (others may be at this address too).
async fn exa_call(key: &str, sid: &str, call: &Value) -> Result<(Option<String>, Option<Value>), RpcFail> {
    let go = async || {
        if key.is_empty() {
            wait_turn().await;
        }
        exa_rpc(key, Some(sid), call).await
    };
    match go().await {
        Err(RpcFail { status: 429, again: Some(secs), .. }) if secs <= SOON => {
            nap(Duration::from_secs(secs.max(1))).await;
            go().await
        }
        result => result,
    }
}

/// The session with Exa kept for `key`, if there is one.
fn exa_session(key: &str) -> Option<String> {
    EXA_SESSION.locked().clone().filter(|(k, _)| k == key).map(|(_, sid)| sid)
}

/// Opens an MCP session with Exa in place of `over`, the one that has run out (None: there was
/// none): one for all the searches that find it so at the same time.
async fn exa_reopen(key: &str, over: Option<&str>) -> Result<String, RpcFail> {
    static OPENING: tauri::async_runtime::Mutex<()> = tauri::async_runtime::Mutex::const_new(());
    let _one = OPENING.lock().await;
    match exa_session(key).filter(|sid| Some(sid.as_str()) != over) {
        Some(sid) => Ok(sid),
        None => exa_open(key).await,
    }
}

/// Opens an MCP session with Exa.
async fn exa_open(key: &str) -> Result<String, RpcFail> {
    let init = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "clawd-pet", "version": env!("CARGO_PKG_VERSION") },
        },
    });
    let none = || RpcFail { status: 0, said: "Exa 没有给出会话".into(), kind: "session", again: None };
    let sid = exa_rpc(key, None, &init).await?.0.ok_or_else(none)?;
    exa_rpc(key, Some(&sid), &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await?;
    if let Ok(mut s) = EXA_SESSION.lock() {
        *s = Some((key.to_owned(), sid.clone()));
    }
    Ok(sid)
}

/// What a search asks for, from the model's arguments (`search_input`).
pub struct Ask {
    pub query: String,
    /// One of Exa's search types: "lite", "auto", "deep-lite" or "deep".
    pub mode: &'static str,
    /// Pages fetched again when the copy Exa has is over an hour old, which takes it some
    /// seconds more. Otherwise as Exa has them, and only those it has none of fetched.
    pub fresh: bool,
    pub count: u32,
    /// A deep search asked for without a key, done as "auto".
    pub no_deep: bool,
}

impl Ask {
    /// Left out, the arguments are auto, not fresh, and 10 results. Fresh makes lite auto: lite
    /// only has what Exa keeps.
    pub fn from(input: &Value, deep: bool) -> Ask {
        let query = input["query"].as_str().unwrap_or("").trim().to_owned();
        let asked = input["mode"].as_str().unwrap_or("");
        let (mut mode, no_deep) = match asked {
            "lite" => ("lite", false),
            "deep-lite" if deep => ("deep-lite", false),
            "deep" if deep => ("deep", false),
            "deep-lite" | "deep" => ("auto", true),
            _ => ("auto", false),
        };
        // Some models write booleans and numbers as strings.
        let fresh = match &input["fresh"] {
            Value::Bool(b) => *b,
            Value::String(s) => s.parse().unwrap_or(false),
            _ => false,
        };
        if fresh && mode == "lite" {
            mode = "auto";
        }
        let count = match &input["count"] {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        };
        let count = count.filter(|n| n.is_finite()).map_or(10, |n| n.round().clamp(3.0, 20.0) as u32);
        Ask { query, mode, fresh, count, no_deep }
    }

    pub fn deep(&self) -> bool {
        self.mode.starts_with("deep")
    }

    /// The most characters that what it finds may take.
    pub fn most_chars(&self) -> usize {
        (self.count as usize * (RESULT_CHARS + HEAD_CHARS)).min(SEARCH_CHARS)
    }
}

/// What a search found.
#[derive(Default)]
pub struct Found {
    /// The results laid out for the model.
    pub text: String,
    /// The pages they came from, and whether those are sure to be results (`lay_out`).
    pub urls: Vec<String>,
    pub sure: bool,
    /// Those pages by the numbers they have in `text`.
    pub sources: Vec<Source>,
}

/// Searches the web through Exa for `chat`, with the user's key or (empty) without one: lite
/// and auto through its MCP server, the deep searches (only with a key) through its API.
/// Gives back at most `limit` characters. What goes wrong comes back as words for the model,
/// which tells the user.
pub async fn exa_search(key: &str, chat: u64, ask: &Ask, limit: usize) -> Result<Found, WebFail> {
    let mut found = if ask.deep() {
        let mut contents = json!({ "highlights": { "maxCharacters": RESULT_CHARS } });
        if ask.fresh {
            contents["maxAgeHours"] = 1.into();
        }
        let body = json!({ "query": ask.query, "type": ask.mode, "numResults": ask.count, "contents": contents });
        lay_out_results(&exa_rest(key, &body).await?, chat, limit)
    } else {
        let mut args = json!({
            "query": ask.query,
            "type": ask.mode,
            "numResults": ask.count,
            "enableHighlights": true,
            "highlightsMaxCharacters": RESULT_CHARS,
        });
        if ask.fresh {
            args["maxAgeHours"] = 1.into();
            args["livecrawlTimeout"] = 8000.into();
        }
        lay_out(&exa_tool(key, "web_search_advanced_exa", args, "搜索").await?, chat, limit)
    };
    if found.text.trim().is_empty() {
        let hint = if ask.mode == "lite" { "lite 只查缓存，可以换 mode=auto 再搜一次。" } else { "" };
        found.text = format!("没搜到相关的网页。{hint}");
    } else if ask.no_deep {
        found.text.insert_str(0, "（现在没有 deep，这次按 auto 搜的）\n");
    }
    Ok(found)
}

/// Reads whole pages through Exa for `chat`, at most `each` characters of every one. Gives
/// back what they say (their numbers over it), the links written out in them, and the pages
/// that came through: Exa tells of a page it couldn't get in a line of its own ("Error
/// fetching <url>: ...") and still answers for the rest. None came through (or nothing at
/// all), it went wrong.
pub async fn exa_fetch(key: &str, chat: u64, urls: &[String], each: usize) -> Result<(String, Vec<String>, Vec<Source>), WebFail> {
    let text = exa_tool(key, "web_fetch_exa", json!({ "urls": urls, "maxCharacters": each }), "读网页").await?;
    fetched(&text, chat, urls, each)
}

/// What `exa_fetch` gives back of what Exa said (`text`) to reading `urls`.
fn fetched(text: &str, chat: u64, urls: &[String], each: usize) -> Result<(String, Vec<String>, Vec<Source>), WebFail> {
    let read = pages_read(text, urls);
    if text.trim().is_empty() {
        return Err(WebFail::new("网页是空的，什么也没读到。照实告诉用户这次没读到。", "empty"));
    }
    if read.is_empty() {
        return Err(WebFail::new(format!("读网页失败了：{}。照实告诉用户这次没读到。", clip(text.trim(), 200)), "crawl"));
    }
    let whole = text;
    let text = clip(text, each * urls.len());
    let links = links_in(&text);
    let source = |url: &&String| {
        // Cut off with what was too much, the model never saw it.
        if whole.contains(url.as_str()) && !text.contains(url.as_str()) {
            return None;
        }
        let n = number(chat, url, "")?;
        Some(Source { n, url: url.to_string(), title: String::new(), date: String::new(), about: String::new() })
    };
    let sources: Vec<Source> = read.iter().filter_map(source).collect();
    let numbers: String = sources.iter().map(|s| format!("[{}] {}\n", s.n, s.url)).collect();
    Ok((format!("{numbers}{text}"), links, sources))
}

/// Of the pages `asked` for, those that came through: without an "Error fetching <url>"
/// line of Exa's for them. Only a line naming a page asked for counts, once per page, so a
/// page's own text can't make it look as if fewer were read.
fn pages_read<'a>(text: &str, asked: &'a [String]) -> Vec<&'a String> {
    let failed = |url: &String| {
        let head = format!("Error fetching {url}");
        text.lines().map(str::trim).any(|l| l.strip_prefix(&head).is_some_and(|rest| rest.is_empty() || rest.starts_with(':')))
    };
    asked.iter().filter(|u| !failed(u)).collect()
}

/// Search results as Exa gives them (`{"results": [...]}`), laid out for the model; or,
/// if that's not what came, the text as it is, with the pages from its "URL:" lines.
/// Those may be in what a page says as well as above it, so they are kept as if from a
/// page (`false`): they don't open once the chat has looked at the screen (`SEEN`).
fn lay_out(text: &str, chat: u64, limit: usize) -> Found {
    match serde_json::from_str::<Value>(text) {
        Ok(v) if v["results"].is_array() => lay_out_results(&v, chat, limit),
        _ => {
            // Only the pages the model gets to see.
            let text = clip(text, limit);
            let urls = text.lines().filter_map(|l| l.trim().strip_prefix("URL:")).filter_map(norm).collect();
            Found { text, urls, ..Found::default() }
        }
    }
}

/// Each result with its number, title, link and date, and what it says cut to
/// `RESULT_CHARS`; results go in until there are `limit` characters. Gives back the pages of
/// those that went in.
fn lay_out_results(v: &Value, chat: u64, limit: usize) -> Found {
    let mut found = Found { sure: true, ..Found::default() };
    let out = &mut found.text;
    let mut used = 0;
    for r in v["results"].as_array().into_iter().flatten() {
        if used >= limit {
            break;
        }
        let url = r["url"].as_str().unwrap_or("");
        let said = match r["highlights"].as_array() {
            Some(h) if !h.is_empty() => h.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"),
            _ => r["text"].as_str().unwrap_or("").to_owned(),
        };
        let title = r["title"].as_str().unwrap_or("").trim();
        let date: String = r["publishedDate"].as_str().unwrap_or("").chars().take(10).collect();
        let lay = |n: Option<usize>| {
            let mut block = if out.is_empty() { String::new() } else { "\n\n---\n\n".to_owned() };
            if let Some(n) = n {
                block += &format!("[{n}] ");
            }
            block += &format!("标题：{title}\n网址：{url}\n");
            if !date.is_empty() {
                block += &format!("日期：{date}\n");
            }
            block += &clip(said.trim(), RESULT_CHARS);
            clip(&block, limit - used)
        };
        let shows = |block: &str| !url.is_empty() && block.contains(&format!("网址：{url}\n"));
        // The number it would get; it only gets it once its link goes in.
        let mut n = numbered(chat, url);
        let mut block = lay(n);
        let mut whole = shows(&block);
        if whole {
            n = number(chat, url, title);
        } else if n.take().is_some() {
            // Without the number in front, the link may just fit: the page opens, unnumbered.
            block = lay(None);
            whole = shows(&block);
        }
        used += block.chars().count();
        // Cut off before its link, the model never saw the page.
        if whole {
            found.urls.extend(norm(url));
            found.sources.extend(n.map(|n| Source {
                n,
                url: url.to_owned(),
                title: clip(title, TITLE_CHARS),
                date,
                about: clip(&said.split_whitespace().collect::<Vec<_>>().join(" "), ABOUT_CHARS),
            }));
        }
        *out += &block;
    }
    found
}

/// What the model is told when Exa turns the key down, and when it is asked too often.
const NO_KEY: &str = "Exa 不认这个 API key。告诉用户去设置的「AI 聊天」里检查 Exa API key。";
const TOO_OFTEN: &str = "Exa 说查得太频繁，或者账户额度用完了。告诉用户稍后再试，或者看看 Exa 账户的额度。";

/// One of Exa's deep searches, through its API with the user's key.
async fn exa_rest(key: &str, body: &Value) -> Result<Value, WebFail> {
    let failed = |e: reqwest::Error| {
        let kind = net_kind(&e);
        WebFail::new(format!("搜索失败了：{}。照实告诉用户这次没查到。", describe(net(e))), kind)
    };
    let resp = client(EXA_REST)
        .post(EXA_REST)
        .header("content-type", "application/json")
        .header("user-agent", USER_AGENT)
        .header("x-api-key", key)
        .body(body.to_string())
        .send()
        .await
        .map_err(failed)?;
    let status = resp.status().as_u16();
    let text = resp.text().await.map_err(failed)?;
    let code = format!("status {status}");
    match status {
        200..=299 => {
            serde_json::from_str(&text).map_err(|_| WebFail::new("搜索失败了：Exa 回的内容看不懂。照实告诉用户这次没查到。", "unreadable"))
        }
        401 | 403 => Err(WebFail::new(NO_KEY, code)),
        402 => Err(WebFail::new("Exa 账户的额度用完了。告诉用户去 Exa 账户里看看，或者这次先用 auto 搜。", code)),
        429 => Err(WebFail::new(TOO_OFTEN, code)),
        _ => Err(WebFail::new(format!("搜索失败了（{status}）：{}。照实告诉用户这次没查到。", error_message(&text)), code)),
    }
}

/// Calls one of the tools on Exa's MCP server, with the user's key or (empty) without
/// one, and gives back the text of its result. `what` it was doing ("搜索", "读网页")
/// goes into what comes back when it goes wrong, as words for the model.
async fn exa_tool(key: &str, name: &str, args: Value, what: &str) -> Result<String, WebFail> {
    let call = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": { "name": name, "arguments": args },
    });
    let cached = exa_session(key);
    let mut result = match &cached {
        Some(sid) => exa_call(key, sid, &call).await,
        None => Err(RpcFail { status: 404, said: String::new(), kind: "session", again: None }),
    };
    // No session yet, or it has expired: open one.
    if matches!(result, Err(RpcFail { status: 400 | 404, .. })) {
        result = match exa_reopen(key, cached.as_deref()).await {
            Ok(sid) => exa_call(key, &sid, &call).await,
            Err(e) => Err(e),
        };
    }
    let msg = match result {
        Ok((_, Some(msg))) => msg,
        Ok((_, None)) => return Err(WebFail::new(format!("{what}失败了：Exa 回的内容看不懂。照实告诉用户这次没查到。"), "unreadable")),
        Err(RpcFail { status: 429, again, .. }) if key.is_empty() => {
            let said = if again.is_some_and(|secs| secs <= SOON) {
                "Exa 说查得太频繁了。告诉用户稍后再查，或者在设置的「AI 聊天」里填一个 Exa API key。"
            } else {
                "Exa 的免费额度今天用完了（每个 IP 每天几十次）。告诉用户可以在设置的「AI 聊天」里填一个 Exa API key，或者明天再查。"
            };
            return Err(WebFail::new(said, "status 429"));
        }
        Err(RpcFail { status: 429, .. }) => return Err(WebFail::new(TOO_OFTEN, "status 429")),
        Err(RpcFail { status: code @ (401 | 403), .. }) if !key.is_empty() => return Err(WebFail::new(NO_KEY, format!("status {code}"))),
        Err(RpcFail { status: 0, said, kind, .. }) => {
            return Err(WebFail::new(format!("{what}失败了：{said}。照实告诉用户这次没查到。"), kind))
        }
        Err(RpcFail { status, said, .. }) => {
            return Err(WebFail::new(format!("{what}失败了（{status}）：{said}。照实告诉用户这次没查到。"), format!("status {status}")))
        }
    };
    if let Some(e) = msg.get("error") {
        let said = format!("{what}失败了：{}。照实告诉用户这次没查到。", e["message"].as_str().unwrap_or(""));
        return Err(WebFail::new(said, "rpc error"));
    }
    let text =
        msg["result"]["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n\n");
    if msg["result"]["isError"] == true {
        return Err(WebFail::new(format!("{what}失败了：{}。照实告诉用户这次没查到。", clip(&text, 200)), "tool error"));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::tests::{answer, http, ONE_AT_A_TIME};
    use crate::ai::tools::search_input;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// How many of the calls that come in at `times` (in milliseconds) Exa's MCP server turns
    /// down without a key, as its limiter counts them.
    fn too_many(times: &[u64]) -> usize {
        let (mut taken, mut down) = (BTreeMap::<u64, u64>::new(), 0);
        for at in times {
            let (second, into) = (at / 1000, at % 1000);
            let before = taken.get(&(second - 1)).map_or(0, |n| n * (1000 - into) / 1000);
            let n = taken.entry(second).or_default();
            if before + *n >= 2 {
                down += 1;
            } else {
                *n += 1;
            }
        }
        down
    }

    #[test]
    fn calls_without_a_key_keep_to_exas_pace() {
        let start = Instant::now();
        // When each goes that is ready at `ready`.
        let turns = |ready: &[u64]| {
            let mut last = [None; 2];
            let turn = |ms: &u64| {
                let at = free_turn(last, start + Duration::from_millis(*ms));
                last = [last[1], Some(at)];
                (at - start).as_millis() as u64
            };
            ready.iter().map(turn).collect::<Vec<_>>()
        };
        // Two at once, the others one by one; and two at once again some time later.
        assert_eq!(turns(&[0, 0, 0, 0, 5000, 5000]), [0, 0, 1200, 1800, 5000, 5000]);
        // None is one too many, wherever in one of Exa's seconds they start, and though every
        // other one is longer on its way.
        let ready = [0, 0, 0, 0, 0, 0, 3300, 3300, 6000, 6000, 7900];
        for (from, late) in (1000..2000).flat_map(|from| [(from, 0), (from, 200)]) {
            let come = |(i, at): (usize, &u64)| from + at + late * (i as u64 % 2);
            assert_eq!(too_many(&turns(&ready).iter().enumerate().map(come).collect::<Vec<_>>()), 0, "{from} {late}");
        }
        // All at once, they would be.
        assert_eq!(too_many(&[1000; 6]), 4);
    }

    /// A search without a key at an Exa that turns the first `times` calls down as too many, to
    /// come again in `secs`: what came of it, and how many calls it took.
    fn turned_down(times: usize, secs: u64) -> (Result<String, WebFail>, usize) {
        let calls = Arc::new(AtomicUsize::new(0));
        let made = calls.clone();
        let (port, _asked) = answer(move |got| {
            if got.contains("notifications/initialized") {
                return http("202 Accepted", "");
            }
            if !got.contains("tools/call") {
                return http("200 OK\r\nMcp-Session-Id: s", r#"{"jsonrpc":"2.0","id":1,"result":{}}"#);
            }
            if made.fetch_add(1, Ordering::SeqCst) < times {
                let said = r#"{"jsonrpc":"2.0","error":{"code":-32000,"message":"rate limit"},"id":null}"#;
                return http(&format!("429 Too Many Requests\r\nRetry-After: {secs}"), said);
            }
            http("200 OK", r#"{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"found"}]}}"#)
        });
        *STAND_IN.locked() = Some(format!("http://127.0.0.1:{port}/mcp"));
        let came = tauri::async_runtime::block_on(exa_tool("", "web_search_advanced_exa", json!({}), "搜索"));
        (*STAND_IN.locked(), *EXA_SESSION.locked()) = (None, None);
        (came, calls.load(Ordering::SeqCst))
    }

    #[test]
    fn too_many_for_a_moment_goes_again_and_too_many_for_the_day_does_not() {
        let _alone = ONE_AT_A_TIME.locked();
        assert_eq!(turned_down(1, 1), (Ok("found".into()), 2));
        let (came, calls) = turned_down(usize::MAX, 1);
        assert!(came.is_err_and(|e| e.said.contains("太频繁") && e.kind == "status 429") && calls == 2);
        let (came, calls) = turned_down(usize::MAX, 40_000);
        assert!(came.is_err_and(|e| e.said.contains("今天用完了")) && calls == 1);
    }

    #[test]
    fn exa_reply_is_the_one_for_the_request() {
        // A progress notification first, then the result.
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\",\"params\":{\"progress\":1}}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"hi\"}]}}\n";
        assert_eq!(rpc_reply(sse, 2).unwrap()["result"]["content"][0]["text"], "hi");
        // Plain JSON, an error included.
        assert!(rpc_reply(r#"{"jsonrpc":"2.0","id":2,"error":{"message":"bad"}}"#, 2).is_some());
        // Another request's reply, a 200 page of HTML, nothing at all.
        assert!(rpc_reply(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#, 2).is_none());
        assert!(rpc_reply("<!doctype html><html><body>Just a moment...</body></html>", 2).is_none());
        assert!(rpc_reply("", 2).is_none());
    }

    #[test]
    fn links_are_taken_as_written() {
        let s = "看看https://Example.com/a?b=1，还有 www.foo.org/x. 和 (https://en.wikipedia.org/wiki/Rust_(language)) 以及 **https://bar.io/y**";
        assert_eq!(
            links_in(s),
            [
                "https://example.com/a?b=1",
                "https://www.foo.org/x",
                "https://www.foo.org/x.",
                "https://en.wikipedia.org/wiki/Rust_(language)",
                "https://en.wikipedia.org/wiki/Rust_(language))",
                "https://bar.io/y",
                "https://bar.io/y**",
            ]
        );
        // A "www." in the middle of something isn't a link; after Chinese it is.
        assert!(links_in("mail user@www.a.com, see sub.www.b.com or awww.c.com").is_empty());
        assert_eq!(links_in("看www.d.com"), ["https://www.d.com"]);
        assert_eq!(links_in("网址:www.e.com"), ["https://www.e.com"]);
        // What a link the user sent ends in may be part of it.
        assert_eq!(
            links_in("看 https://en.wikipedia.org/wiki/Yahoo! 这个"),
            ["https://en.wikipedia.org/wiki/Yahoo", "https://en.wikipedia.org/wiki/Yahoo!"]
        );
        // A "www." inside a link isn't taken again.
        assert_eq!(links_in("https://www.a.com/p"), ["https://www.a.com/p"]);
        assert!(links_in("今天大阪天气怎么样").is_empty());
        let many: String = (0..20_000).map(|n| format!("第 {n} 个 https://a.com/{n} 。")).collect();
        assert_eq!(links_in(&many).len(), 20_000);
        // With nothing between them but Chinese, each also reads on into what follows.
        let many: String = (0..20_000).map(|n| format!("第{n}个https://a.com/{n}")).collect();
        assert!(links_in(&many).len() >= 20_000);
        assert_eq!(norm("HTTPS://A.COM/Path?Q=X").as_deref(), Some("https://a.com/Path?Q=X"));
        assert_eq!(norm("ftp://a.com"), None);
        assert_eq!(norm("https:///a"), None);
        // Not ASCII at the start: no panic, just not a link.
        assert_eq!(norm("维基百科 Rust"), None);
        assert_eq!(norm("w维"), None);
        // What a link ends in stays, where it isn't found in text.
        assert_eq!(norm("https://en.wikipedia.org/wiki/Yahoo!").as_deref(), Some("https://en.wikipedia.org/wiki/Yahoo!"));
        // A Chinese page name: written out or escaped, it's the same link.
        let tower = norm("https://zh.wikipedia.org/wiki/东京塔").unwrap();
        assert_eq!(tower, "https://zh.wikipedia.org/wiki/%E4%B8%9C%E4%BA%AC%E5%A1%94");
        assert_eq!(norm("https://zh.wikipedia.org/wiki/%e4%b8%9c%e4%ba%ac%e5%a1%94").unwrap(), tower);
        // In text, with or without the Chinese after it.
        assert_eq!(links_in("看看 https://zh.wikipedia.org/wiki/东京塔。"), [tower.as_str(), "https://zh.wikipedia.org/wiki/"]);
        assert_eq!(
            links_in("看看https://a.com/x这个https://b.com/y"),
            ["https://a.com/x%E8%BF%99%E4%B8%AAhttps://b.com/y", "https://a.com/x", "https://b.com/y"]
        );
    }

    #[test]
    fn only_pages_seen_open() {
        let _alone = crate::ai::tests::ONE_AT_A_TIME.locked();
        seen_open(7);
        seen_add(7, links_in("看这个 https://a.com/p?x=1"), true);
        assert!(seen_has(7, &norm("https://A.com/p?x=1").unwrap(), false));
        // Changed in any way, it's another page.
        assert!(!seen_has(7, "https://a.com/p?x=1&d=secret", false));
        assert!(!seen_has(7, "https://a.com/p", false));
        // From a page read: until the chat looks at the screen.
        seen_add(7, vec!["https://c.com/0".into(), "https://a.com/p?x=1".into()], false);
        assert!(seen_has(7, "https://c.com/0", false));
        assert!(!seen_has(7, "https://c.com/0", true));
        // A page naming a link that was sure doesn't make it less so.
        assert!(seen_has(7, "https://a.com/p?x=1", true));
        // Another chat starts with none; what the old one would add is dropped.
        seen_open(8);
        assert!(!seen_has(8, "https://a.com/p?x=1", false));
        seen_add(7, vec!["https://b.com/".into()], true);
        assert!(!seen_has(8, "https://b.com/", false));
    }

    #[test]
    fn search_arguments_left_out() {
        let a = Ask::from(&json!({ "query": " 天气 " }), false);
        assert_eq!((a.query.as_str(), a.mode, a.fresh, a.count), ("天气", "auto", false, 10));
        let a = Ask::from(&json!({ "query": "q", "mode": "lite" }), false);
        assert_eq!((a.mode, a.fresh), ("lite", false));
        assert!(Ask::from(&json!({ "query": "q", "fresh": "true" }), false).fresh);
        let a = Ask::from(&json!({ "query": "q", "mode": "lite", "fresh": true }), false);
        assert_eq!((a.mode, a.fresh), ("auto", true));
        let a = Ask::from(&json!({ "query": "q", "mode": "deep", "count": "50", "fresh": "false" }), false);
        assert_eq!((a.mode, a.no_deep, a.count, a.fresh), ("auto", true, 20, false));
        let a = Ask::from(&json!({ "query": "q", "count": "NaN" }), false);
        assert_eq!(a.count, 10);
        let a = Ask::from(&json!({ "query": "q", "mode": "deep-lite", "count": 1 }), true);
        assert_eq!((a.mode, a.no_deep, a.count), ("deep-lite", false, 3));
        assert!(search_input(true)["properties"]["mode"]["enum"].as_array().unwrap().contains(&json!("deep")));
        assert!(!search_input(false)["properties"]["mode"]["enum"].as_array().unwrap().contains(&json!("deep")));
    }

    #[test]
    fn results_laid_out_within_limits() {
        let long = "字".repeat(3000);
        let v = json!({ "results": [
            { "url": "https://a.com/1", "title": "A", "publishedDate": "2026-11-18T00:00:00Z", "highlights": [long] },
            { "url": "https://b.com/2", "title": "B", "highlights": ["short"] },
        ] });
        let Found { text, urls, sure, .. } = lay_out(&v.to_string(), 0, SEARCH_CHARS);
        assert!(sure);
        assert!(text.contains("网址：https://a.com/1") && text.contains("日期：2026-11-18") && text.contains("short"));
        assert!(text.chars().count() < 2 * RESULT_CHARS);
        assert_eq!(urls, ["https://a.com/1", "https://b.com/2"]);
        // Out of room after the first: the second doesn't go in, nor does its page.
        let Found { text, urls, .. } = lay_out(&v.to_string(), 0, 500);
        assert!(text.chars().count() <= 501 && !text.contains("b.com"));
        assert_eq!(urls, ["https://a.com/1"]);
        // Cut off before its link: the page doesn't go in.
        assert!(lay_out(&v.to_string(), 0, 8).urls.is_empty());
        // Not what Exa usually sends: as it is, with the pages from its URL lines.
        // They may come from what a page says, so they're kept as from a page.
        let Found { text, urls, sure, .. } = lay_out("Title: X\nURL: https://c.com/x\nHighlights: y", 0, 100);
        assert!(!sure);
        assert!(text.starts_with("Title: X"));
        assert_eq!(urls, ["https://c.com/x"]);
    }

    #[test]
    fn a_page_keeps_its_number_for_the_chat() {
        let _alone = crate::ai::tests::ONE_AT_A_TIME.locked();
        seen_open(70);
        let found = |urls: &[&str]| {
            let results: Vec<Value> = urls
                .iter()
                .map(|u| json!({ "url": u, "title": " 标题 ", "publishedDate": "2026-12-01T00:00:00Z", "text": "一\n 二" }))
                .collect();
            lay_out_results(&json!({ "results": results }), 70, SEARCH_CHARS)
        };
        let first = found(&["https://a.com/1", "https://b.com/2"]);
        assert!(first.text.starts_with("[1] 标题：标题\n网址：https://a.com/1") && first.text.contains("[2] 标题："));
        assert_eq!(
            first.sources[1],
            Source { n: 2, url: "https://b.com/2".into(), title: "标题".into(), date: "2026-12-01".into(), about: "一 二".into() }
        );
        // Found again by a later search: the same page, however the link is written.
        let later = found(&["https://c.com/3", "https://B.com/2"]);
        assert_eq!(later.sources.iter().map(|s| s.n).collect::<Vec<_>>(), [3, 2]);
        // Another chat starts over, and one that is over gives out none.
        seen_open(71);
        assert_eq!(number(71, "https://c.com/3", ""), Some(1));
        assert!(found(&["https://a.com/1"]).sources.is_empty());
    }

    #[test]
    fn only_pages_the_model_sees_get_a_number() {
        let _alone = crate::ai::tests::ONE_AT_A_TIME.locked();
        seen_open(72);
        let result = |url: &str, said: &str| json!({ "url": url, "title": "标题", "highlights": [said] });
        // No address, and one cut off before its address: neither takes a number.
        let v = json!({ "results": [result("", "空"), result("https://a.com/1", "一"), result("https://b.com/2", &"长".repeat(900))] });
        let found = lay_out_results(&v, 72, 60);
        assert_eq!(found.sources.iter().map(|s| (s.n, s.url.as_str())).collect::<Vec<_>>(), [(1, "https://a.com/1")]);
        assert!(!found.text.contains("[2]"), "{}", found.text);
        assert!(found.text.contains("[1] 标题："), "{}", found.text);
        let later = lay_out_results(&json!({ "results": [result("https://c.com/3", "三")] }), 72, SEARCH_CHARS);
        assert_eq!(later.sources[0].n, 2);
        // Seen once, it keeps its number, but a block cut off before its address shows none.
        let cut = lay_out_results(&json!({ "results": [result("https://c.com/3", "三")] }), 72, 8);
        assert!(cut.sources.is_empty() && !cut.text.contains('['), "{}", cut.text);
        // Its link fits only without the number in front: unnumbered, the page still opens.
        let just = lay_out_results(&json!({ "results": [result("https://d.com/4", "四")] }), 72, 27);
        assert!(just.sources.is_empty() && just.text.contains("网址：https://d.com/4\n"), "{}", just.text);
        assert_eq!(just.urls, norm("https://d.com/4").into_iter().collect::<Vec<_>>());
    }

    #[test]
    fn pages_read_get_their_numbers() {
        let _alone = crate::ai::tests::ONE_AT_A_TIME.locked();
        seen_open(73);
        let urls = ["https://a.com/".to_string(), "https://b.com/".to_string(), "https://c.com/".to_string()];
        let text = format!(
            "URL: https://a.com/\n{}\n\nURL: https://b.com/\nbee\n\nError fetching https://c.com/: CRAWL_NOT_FOUND",
            "啊".repeat(30)
        );
        // Room for the first page only: the second was read, but the model never saw it.
        let (said, _, sources) = fetched(&text, 73, &urls, 15).unwrap();
        assert_eq!(sources.iter().map(|s| (s.n, s.url.as_str())).collect::<Vec<_>>(), [(1, "https://a.com/")]);
        assert!(said.starts_with("[1] https://a.com/\n"), "{said}");
        let (said, _, sources) = fetched(&text, 73, &urls, 1000).unwrap();
        assert_eq!(sources.iter().map(|s| s.n).collect::<Vec<_>>(), [1, 2]);
        assert!(said.starts_with("[1] https://a.com/\n[2] https://b.com/\n"), "{said}");
        // None came through: what kind of thing went wrong, for the log, has no address in it.
        let f = fetched("Error fetching https://c.com/: CRAWL_NOT_FOUND", 73, &urls[2..], 1000).unwrap_err();
        assert_eq!(f.kind, "crawl");
        assert!(f.said.contains("https://c.com/"));
        assert_eq!(fetched(" ", 73, &urls, 1000).unwrap_err().kind, "empty");
    }

    #[test]
    fn only_pages_read_count() {
        let text = "# Blog\nURL: https://a.com/\n\nhello\n\nError fetching https://a.com/x: CRAWL_NOT_FOUND";
        let asked = ["https://a.com/".to_string(), "https://a.com/x".to_string()];
        assert_eq!(pages_read(text, &asked).len(), 1);
        assert_eq!(pages_read("Error fetching https://a.com/x: CRAWL_NOT_FOUND", &asked[1..]).len(), 0);
        assert_eq!(pages_read("# Blog\nURL: https://a.com/\nhello", &asked[..1]).len(), 1);
        // A page's own text with such lines in it, for pages not asked for or twice over.
        let page = "# Issue\nURL: https://a.com/\nError fetching data: timeout\nError fetching https://b.com/: x\nError fetching https://a.com/xyz: x";
        assert_eq!(pages_read(page, &asked[..1]).len(), 1);
    }
}
