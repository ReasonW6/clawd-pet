//! Searching and reading pages through Exa.

use super::fail::{clip, describe, error_message, net};
use super::target::client;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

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

/// Characters that go to the model: of one search result, of a whole search, of a page
/// read, and from the web tools all told in one turn (each round sends them all again).
const RESULT_CHARS: usize = 1000;
pub const SEARCH_CHARS: usize = 20000;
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

/// Starts keeping pages for `chat`, forgetting another chat's.
pub fn seen_open(chat: u64) {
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

/// Whether the chat has a page that may open; `looked` as for `seen_has`.
pub fn seen_any(chat: u64, looked: bool) -> bool {
    SEEN.lock().is_ok_and(|s| s.0 == chat && s.1.values().any(|sure| *sure || !looked))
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
/// or the status (0 for the network) and what went wrong.
async fn exa_rpc(key: &str, session: Option<&str>, body: &Value) -> Result<(Option<String>, Option<Value>), (u16, String)> {
    let mut rb = client(EXA_MCP)
        .post(EXA_MCP)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("user-agent", USER_AGENT);
    if !key.is_empty() {
        rb = rb.header("x-api-key", key);
    }
    if let Some(s) = session {
        rb = rb.header("mcp-session-id", s);
    }
    let resp = rb.body(body.to_string()).send().await.map_err(|e| (0, describe(net(e))))?;
    let status = resp.status().as_u16();
    let sid = resp.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()).map(str::to_owned);
    let text = resp.text().await.map_err(|e| (0, describe(net(e))))?;
    if !(200..300).contains(&status) {
        return Err((status, error_message(&text)));
    }
    let msg = body["id"].as_u64().and_then(|id| rpc_reply(&text, id));
    Ok((sid, msg))
}

/// Opens an MCP session with Exa.
async fn exa_open(key: &str) -> Result<String, (u16, String)> {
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
    let sid = exa_rpc(key, None, &init).await?.0.ok_or((0, "Exa 没有给出会话".to_string()))?;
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
    /// Pages fetched again when the copy Exa has is over an hour old.
    pub fresh: bool,
    pub count: u32,
    /// A deep search asked for without a key, done as "auto".
    pub no_deep: bool,
}

impl Ask {
    /// Left out, the arguments are auto, fresh and 10 results. Only a fresh asked for in
    /// so many words makes lite auto: lite is asked for to be quick, and only has what
    /// Exa keeps.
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
            Value::Bool(b) => Some(*b),
            Value::String(s) => s.parse().ok(),
            _ => None,
        };
        if fresh == Some(true) && mode == "lite" {
            mode = "auto";
        }
        let fresh = fresh.unwrap_or(mode != "lite");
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
}

/// Searches the web through Exa, with the user's key or (empty) without one: lite and
/// auto through its MCP server, the deep searches (only with a key) through its API.
/// Gives back the results laid out for the model, at most `limit` characters of them,
/// the pages they came from, and whether those are sure to be results (`lay_out`). What
/// goes wrong comes back as words for the model, which tells the user.
pub async fn exa_search(key: &str, ask: &Ask, limit: usize) -> Result<(String, Vec<String>, bool), String> {
    let (text, urls, sure) = if ask.deep() {
        let mut contents = json!({ "highlights": { "maxCharacters": RESULT_CHARS } });
        if ask.fresh {
            contents["maxAgeHours"] = 1.into();
        }
        let body = json!({ "query": ask.query, "type": ask.mode, "numResults": ask.count, "contents": contents });
        let (text, urls) = lay_out_results(&exa_rest(key, &body).await?, limit);
        (text, urls, true)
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
        lay_out(&exa_tool(key, "web_search_advanced_exa", args, "搜索").await?, limit)
    };
    if text.trim().is_empty() {
        let hint = if ask.mode == "lite" { "lite 只查缓存，可以换 mode=auto 再搜一次。" } else { "" };
        return Ok((format!("没搜到相关的网页。{hint}"), urls, sure));
    }
    let note = if ask.no_deep { "（现在没有 deep，这次按 auto 搜的）\n" } else { "" };
    Ok((format!("{note}{text}"), urls, sure))
}

/// Reads whole pages through Exa, at most `each` characters of every one. Gives back
/// what they say, the links written out in them, and how many pages came through: Exa
/// tells of a page it couldn't get in a line of its own ("Error fetching <url>: ...")
/// and still answers for the rest. None came through (or nothing at all), it went wrong.
pub async fn exa_fetch(key: &str, urls: &[String], each: usize) -> Result<(String, Vec<String>, usize), String> {
    let text = exa_tool(key, "web_fetch_exa", json!({ "urls": urls, "maxCharacters": each }), "读网页").await?;
    let read = pages_read(&text, urls);
    if text.trim().is_empty() {
        return Err("网页是空的，什么也没读到。照实告诉用户这次没读到。".into());
    }
    if read == 0 {
        return Err(format!("读网页失败了：{}。照实告诉用户这次没读到。", clip(text.trim(), 200)));
    }
    let text = clip(&text, each * urls.len());
    let links = links_in(&text);
    Ok((text, links, read))
}

/// Of the pages `asked` for, how many came through: those without an "Error fetching
/// <url>" line of Exa's for them. Only a line naming a page asked for counts, once per
/// page, so a page's own text can't make it look as if fewer were read.
fn pages_read(text: &str, asked: &[String]) -> usize {
    let failed = |url: &String| {
        let head = format!("Error fetching {url}");
        text.lines().map(str::trim).any(|l| l.strip_prefix(&head).is_some_and(|rest| rest.is_empty() || rest.starts_with(':')))
    };
    asked.iter().filter(|u| !failed(u)).count()
}

/// Search results as Exa gives them (`{"results": [...]}`), laid out for the model; or,
/// if that's not what came, the text as it is, with the pages from its "URL:" lines.
/// Those may be in what a page says as well as above it, so they are kept as if from a
/// page (`false`): they don't open once the chat has looked at the screen (`SEEN`).
fn lay_out(text: &str, limit: usize) -> (String, Vec<String>, bool) {
    match serde_json::from_str::<Value>(text) {
        Ok(v) if v["results"].is_array() => {
            let (text, urls) = lay_out_results(&v, limit);
            (text, urls, true)
        }
        _ => {
            // Only the pages the model gets to see.
            let text = clip(text, limit);
            let urls = text.lines().filter_map(|l| l.trim().strip_prefix("URL:")).filter_map(norm).collect();
            (text, urls, false)
        }
    }
}

/// Each result with its title, link and date, and what it says cut to `RESULT_CHARS`;
/// results go in until there are `limit` characters. Gives back the pages of those that
/// went in.
fn lay_out_results(v: &Value, limit: usize) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut used = 0;
    let mut urls = Vec::new();
    for r in v["results"].as_array().into_iter().flatten() {
        if used >= limit {
            break;
        }
        let url = r["url"].as_str().unwrap_or("");
        let said = match r["highlights"].as_array() {
            Some(h) if !h.is_empty() => h.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"),
            _ => r["text"].as_str().unwrap_or("").to_owned(),
        };
        let mut block = if out.is_empty() { String::new() } else { "\n\n---\n\n".to_owned() };
        block += &format!("标题：{}\n网址：{url}\n", r["title"].as_str().unwrap_or(""));
        if let Some(date) = r["publishedDate"].as_str().filter(|d| !d.is_empty()) {
            block += &format!("日期：{}\n", date.chars().take(10).collect::<String>());
        }
        block += &clip(said.trim(), RESULT_CHARS);
        let block = clip(&block, limit - used);
        used += block.chars().count();
        // Cut off before its link, the model never saw the page.
        if block.contains(&format!("网址：{url}\n")) {
            urls.extend(norm(url));
        }
        out += &block;
    }
    (out, urls)
}

/// One of Exa's deep searches, through its API with the user's key.
async fn exa_rest(key: &str, body: &Value) -> Result<Value, String> {
    let resp = client(EXA_REST)
        .post(EXA_REST)
        .header("content-type", "application/json")
        .header("user-agent", USER_AGENT)
        .header("x-api-key", key)
        .body(body.to_string())
        .send()
        .await
        .map_err(|e| format!("搜索失败了：{}。照实告诉用户这次没查到。", describe(net(e))))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.map_err(|e| format!("搜索失败了：{}。照实告诉用户这次没查到。", describe(net(e))))?;
    match status {
        200..=299 => serde_json::from_str(&text).map_err(|_| "搜索失败了：Exa 回的内容看不懂。照实告诉用户这次没查到。".to_string()),
        401 | 403 => Err("Exa 不认这个 API key。告诉用户去设置的「AI 聊天」里检查 Exa API key。".into()),
        402 => Err("Exa 账户的额度用完了。告诉用户去 Exa 账户里看看，或者这次先用 auto 搜。".into()),
        429 => Err("Exa 说搜得太频繁，或者账户额度用完了。告诉用户稍后再试，或者看看 Exa 账户的额度。".into()),
        code => Err(format!("搜索失败了（{code}）：{}。照实告诉用户这次没查到。", error_message(&text))),
    }
}

/// Calls one of the tools on Exa's MCP server, with the user's key or (empty) without
/// one, and gives back the text of its result. `what` it was doing ("搜索", "读网页")
/// goes into what comes back when it goes wrong, as words for the model.
async fn exa_tool(key: &str, name: &str, args: Value, what: &str) -> Result<String, String> {
    let call = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": { "name": name, "arguments": args },
    });
    let cached = EXA_SESSION.lock().ok().and_then(|s| s.clone()).filter(|(k, _)| k == key).map(|(_, sid)| sid);
    let mut result = match &cached {
        Some(sid) => exa_rpc(key, Some(sid), &call).await,
        None => Err((404, String::new())),
    };
    // No session yet, or it has expired: open one.
    if matches!(result, Err((400 | 404, _))) {
        result = match exa_open(key).await {
            Ok(sid) => exa_rpc(key, Some(&sid), &call).await,
            Err(e) => Err(e),
        };
    }
    let msg = match result {
        Ok((_, Some(msg))) => msg,
        Ok((_, None)) => return Err(format!("{what}失败了：Exa 回的内容看不懂。照实告诉用户这次没查到。")),
        Err((429, _)) if key.is_empty() => {
            return Err(
                "Exa 的免费额度今天用完了（每个 IP 每天几十次）。告诉用户可以在设置的「AI 聊天」里填一个 Exa API key，或者明天再查。"
                    .into(),
            )
        }
        Err((429, _)) => return Err("Exa 说查得太频繁，或者账户额度用完了。告诉用户稍后再试，或者看看 Exa 账户的额度。".into()),
        Err((401 | 403, _)) if !key.is_empty() => {
            return Err("Exa 不认这个 API key。告诉用户去设置的「AI 聊天」里检查 Exa API key。".into())
        }
        Err((0, m)) => return Err(format!("{what}失败了：{m}。照实告诉用户这次没查到。")),
        Err((code, m)) => return Err(format!("{what}失败了（{code}）：{m}。照实告诉用户这次没查到。")),
    };
    if let Some(e) = msg.get("error") {
        return Err(format!("{what}失败了：{}。照实告诉用户这次没查到。", e["message"].as_str().unwrap_or("")));
    }
    let text =
        msg["result"]["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n\n");
    if msg["result"]["isError"] == true {
        return Err(format!("{what}失败了：{}。照实告诉用户这次没查到。", clip(&text, 200)));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::tools::search_input;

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
        assert!(!seen_any(8, false));
        seen_add(7, vec!["https://b.com/".into()], true);
        assert!(!seen_any(8, false));
        // Only pages from pages: nothing may open once the chat has looked.
        seen_add(8, vec!["https://c.com/1".into()], false);
        assert!(seen_any(8, false) && !seen_any(8, true));
    }

    #[test]
    fn search_arguments_left_out() {
        let a = Ask::from(&json!({ "query": " 天气 " }), false);
        assert_eq!((a.query.as_str(), a.mode, a.fresh, a.count), ("天气", "auto", true, 10));
        let a = Ask::from(&json!({ "query": "q", "mode": "lite" }), false);
        assert_eq!((a.mode, a.fresh), ("lite", false));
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
        let (text, urls, sure) = lay_out(&v.to_string(), SEARCH_CHARS);
        assert!(sure);
        assert!(text.contains("网址：https://a.com/1") && text.contains("日期：2026-11-18") && text.contains("short"));
        assert!(text.chars().count() < 2 * RESULT_CHARS);
        assert_eq!(urls, ["https://a.com/1", "https://b.com/2"]);
        // Out of room after the first: the second doesn't go in, nor does its page.
        let (text, urls, _) = lay_out(&v.to_string(), 500);
        assert!(text.chars().count() <= 501 && !text.contains("b.com"));
        assert_eq!(urls, ["https://a.com/1"]);
        // Cut off before its link: the page doesn't go in.
        let (_, urls, _) = lay_out(&v.to_string(), 8);
        assert!(urls.is_empty());
        // Not what Exa usually sends: as it is, with the pages from its URL lines.
        // They may come from what a page says, so they're kept as from a page.
        let (text, urls, sure) = lay_out("Title: X\nURL: https://c.com/x\nHighlights: y", 100);
        assert!(!sure);
        assert!(text.starts_with("Title: X"));
        assert_eq!(urls, ["https://c.com/x"]);
    }

    #[test]
    fn only_pages_read_count() {
        let text = "# Blog\nURL: https://a.com/\n\nhello\n\nError fetching https://a.com/x: CRAWL_NOT_FOUND";
        let asked = ["https://a.com/".to_string(), "https://a.com/x".to_string()];
        assert_eq!(pages_read(text, &asked), 1);
        assert_eq!(pages_read("Error fetching https://a.com/x: CRAWL_NOT_FOUND", &asked[1..]), 0);
        assert_eq!(pages_read("# Blog\nURL: https://a.com/\nhello", &asked[..1]), 1);
        // A page's own text with such lines in it, for pages not asked for or twice over.
        let page = "# Issue\nURL: https://a.com/\nError fetching data: timeout\nError fetching https://b.com/: x\nError fetching https://a.com/xyz: x";
        assert_eq!(pages_read(page, &asked[..1]), 1);
    }
}
