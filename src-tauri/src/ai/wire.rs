//! The two wire formats: OpenAI's chat completions and Anthropic's messages, streamed.

use super::fail::{in_stream, net, status, Fail};
use super::prompts::System;
use super::providers::Reasoning::{Anthropic as Claude, Budget, Effort, OpenRouter as Router, Thinking};
use super::providers::{plain, Search, Wire};
use super::speaker::Speaker;
use super::target::{client, Target};
use super::tools::{own_tools, reads_links, Kit};
use super::{abilities, thought, usage};
use serde_json::{json, Value};

const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// OpenAI's format doesn't tell why a reply was cut off. After this little of it, in a chat
/// this long (both in characters), the chat left no room; otherwise the model wrote all it may.
const BRIEF: usize = 1000;
const FULL: usize = 30_000;

/// Searches a model may make in one request, where the provider takes a limit.
const MAX_SEARCHES: u32 = 3;

/// What a stream that ended without saying so comes to (`Fail::Midway`, tried again).
pub(super) const UNENDED: &str = "回复写到一半连接就断了";

async fn post(t: &Target, path: &str, body: &Value, beta: Option<&str>) -> Result<reqwest::Response, Fail> {
    let url = t.url(path);
    let mut rb = t.authed(client(&url).post(&url)).header("content-type", "application/json");
    if let Some(beta) = beta {
        rb = rb.header("anthropic-beta", beta);
    }
    let resp = rb.body(body.to_string()).send().await.map_err(net)?;
    if !resp.status().is_success() {
        return Err(status(&url, resp).await);
    }
    Ok(resp)
}

/// Hands each server-sent event's data to `on_data` until it returns true or the
/// stream ends.
/// `live` tells whether anyone still wants the answer.
async fn each_event(
    live: impl Fn() -> bool,
    mut resp: reqwest::Response,
    mut on_data: impl FnMut(&str) -> Result<bool, Fail>,
) -> Result<(), Fail> {
    let mut buf: Vec<u8> = Vec::new();
    let mut line = |line: &[u8]| {
        let line = String::from_utf8_lossy(line);
        match line.trim_end().strip_prefix("data:") {
            Some(data) => on_data(data.trim_start()),
            None => Ok(false),
        }
    };
    while let Some(chunk) = resp.chunk().await.map_err(net)? {
        if !live() {
            return Err(Fail::Stopped);
        }
        buf.extend_from_slice(&chunk);
        while let Some(end) = buf.iter().position(|&b| b == b'\n') {
            let this: Vec<u8> = buf.drain(..=end).collect();
            if line(&this)? {
                return Ok(());
            }
        }
    }
    // The last line, if the stream ended without a line break after it ("data: [DONE]").
    line(&buf)?;
    Ok(())
}

/// A call of one of the pet's tools.
pub struct Call {
    pub id: String,
    pub name: String,
    /// The arguments, Null when there are none or they don't parse.
    pub input: Value,
}

/// What one request gave back.
pub struct Round {
    /// Tool calls of the pet's own tools.
    pub calls: Vec<Call>,
    /// The model's message, to send back along with the tool results.
    pub assistant: Value,
    pub wrote: bool,
    pub refused: bool,
    /// The provider's own tools ran out of steps: sending the reply back so far carries on.
    pub paused: bool,
}

/// Merges JSON given as text into `body`.
fn merge(body: &mut Value, json: &str) {
    if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(json) {
        for (k, v) in m {
            body[k] = v;
        }
    }
}

/// Puts the user's reasoning setting into an OpenAI-style request, the way the provider
/// takes it. Left to the model, nothing goes in.
fn reasoning(t: &Target, body: &mut Value) {
    let level = t.level.as_str();
    if level.is_empty() {
        return;
    }
    let off = level == "off";
    let effort = if off { "none" } else { level };
    match t.reasoning {
        Claude => {}
        Effort => body["reasoning_effort"] = effort.into(),
        Router => body["reasoning"] = json!({ "effort": effort }),
        Thinking if off => body["thinking"] = json!({ "type": "disabled" }),
        Thinking => body["reasoning_effort"] = level.into(),
        Budget if off => body["enable_thinking"] = false.into(),
        Budget => match tokens(level) {
            // No budget at all is no thinking.
            Some(0) => body["enable_thinking"] = false.into(),
            Some(n) => {
                body["enable_thinking"] = true.into();
                body["thinking_budget"] = n.into();
            }
            None => body["reasoning_effort"] = level.into(),
        },
    }
}

/// A level that is a number of tokens, "4k", "4.5K", "8 000" or "8,000"; None for one
/// that is a word. ui/levels.js reads them the same (`tokensOf`).
fn tokens(level: &str) -> Option<u32> {
    let n: String = level.chars().filter(|c| !c.is_whitespace() && *c != ',').collect::<String>().to_ascii_lowercase();
    let (n, k) = n.strip_suffix('k').map_or((n.as_str(), false), |n| (n, true));
    // Digits, and for thousands a point among them: not "1e3", "inf" or "-1".
    if n.is_empty() || !n.chars().all(|c| c.is_ascii_digit() || (k && c == '.')) || n.matches('.').count() > 1 {
        return None;
    }
    let n: f64 = n.parse().ok()?;
    let n = if k { (n * 1000.0).round() } else { n };
    (n <= f64::from(u32::MAX)).then_some(n as u32)
}

/// Sends a chat completion asking for its usage. Most providers know how to; one that turns
/// the request down gets it once more without that, in case that was why.
async fn post_counted(t: &Target, body: &mut Value) -> Result<reqwest::Response, Fail> {
    const PATH: &str = "chat/completions";
    let counts = abilities::counts(&t.key());
    if counts == Some(false) {
        return post(t, PATH, body, None).await;
    }
    body["stream_options"] = json!({ "include_usage": true });
    let mut sent = post(t, PATH, body, None).await;
    let mut takes = true;
    if counts.is_none() && matches!(sent, Err(Fail::Status(400 | 422, _))) {
        takes = false;
        body.as_object_mut().map(|b| b.remove("stream_options"));
        sent = post(t, PATH, body, None).await;
    }
    if sent.is_ok() {
        abilities::set_counts(t.key(), takes);
    }
    sent
}

async fn openai_round(t: &Target, system: &System, msgs: &[Value], kit: Kit, last: bool, out: &mut Speaker<'_>) -> Result<Round, Fail> {
    let search = kit.search;
    let mut all = vec![json!({ "role": "system", "content": system.whole() })];
    all.extend_from_slice(msgs);
    thought::fill_in(t, &mut all);
    let mut body = json!({ "model": t.model, "stream": true, "messages": all });
    let mut list: Vec<Value> = Vec::new();
    for (name, description, parameters) in own_tools(t, kit) {
        list.push(json!({ "type": "function", "function": { "name": name, "description": description, "parameters": parameters } }));
    }
    if search {
        match t.search {
            Search::Tools(json) => list
                .extend(serde_json::from_str::<Vec<Value>>(json).unwrap_or_default().into_iter().filter(|x| kit.links || !reads_links(x))),
            Search::Body(json) => merge(&mut body, json),
            _ => {}
        }
    }
    if !list.is_empty() {
        body["tools"] = Value::Array(list);
        if last {
            body["tool_choice"] = "none".into();
        }
    }
    reasoning(t, &mut body);
    mark_cache_openrouter(&t.base, &t.model, system, &mut body);
    let resp = post_counted(t, &mut body).await?;

    let mut text = String::new();
    let mut reasoning = String::new();
    // OpenRouter has another name for it, and all there is to it (signatures, what is
    // encrypted) beside it.
    let mut reasoning_key = thought::FIELD;
    let mut details: Vec<Value> = Vec::new();
    let mut calls: Vec<Value> = Vec::new();
    // DeepSeek's searches, sent once at the end: they go back with a tool call.
    let mut server_calls = Value::Null;
    let mut used = Value::Null;
    // Whether the reply was cut off, and (true) it is known that the chat left no room.
    let mut cut = None;
    // The provider's moderation stopped it.
    let mut filtered = false;
    // The stream said it was over, by `[DONE]` or why the reply ended: one that just stops
    // (a relay whose upstream failed may well end it cleanly) is cut off midway.
    let mut ended = false;
    let read = each_event(out.live(), resp, |data| {
        if data == "[DONE]" {
            ended = true;
            return Ok(true);
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else { return Ok(false) };
        let finish = v["choices"][0]["finish_reason"].as_str();
        // Zhipu's for the model cut off on its side: as if the stream had just stopped.
        ended |= finish.is_some_and(|f| !f.is_empty() && f != "network_error");
        match finish {
            Some("length") => cut = Some(false),
            // Zhipu's.
            Some("model_context_window_exceeded") => cut = Some(true),
            // Zhipu calls its moderation this.
            Some("content_filter" | "sensitive") => filtered = true,
            _ => {}
        }
        // OpenRouter may put one beside the piece of the reply instead; some put a null one
        // in every piece.
        let error = |v: &Value| v.get("error").filter(|e| !e.is_null()).cloned();
        if let Some(e) = error(&v).or_else(|| error(&v["choices"][0])) {
            return Err(in_stream(&e));
        }
        // At the end, or so far in every piece.
        if v["usage"].is_object() {
            used = v["usage"].clone();
        }
        let delta = &v["choices"][0]["delta"];
        if let Some(s) = delta["content"].as_str() {
            text.push_str(s);
            out.say(s);
        }
        if let Some(s) = delta[thought::FIELD].as_str() {
            reasoning.push_str(s);
        } else if let Some(s) = delta["reasoning"].as_str() {
            reasoning_key = "reasoning";
            reasoning.push_str(s);
        }
        for piece in delta["reasoning_details"].as_array().into_iter().flatten() {
            merge_detail(&mut details, piece);
        }
        for tc in delta["tool_calls"].as_array().into_iter().flatten() {
            merge_call(&mut calls, tc);
        }
        // DeepSeek tells of each search as it starts; the full steps come at the end.
        let event = &v["choices"][0]["server_tool_event"];
        if event["type"] == "call_started" {
            out.searching(if event["call"]["kind"] == "read_link" { "link" } else { "search" });
        }
        // What a search left behind, whichever way the provider tells it: DeepSeek's
        // steps, the sources Zhipu adds, citations.
        if let Some(steps) = delta["server_tool_calls"].as_array().filter(|a| !a.is_empty()) {
            let kinds: Vec<&str> =
                steps.iter().flat_map(|s| s["calls"].as_array().into_iter().flatten()).filter_map(|c| c["kind"].as_str()).collect();
            out.searched(if !kinds.is_empty() && kinds.iter().all(|k| *k == "read_link") { "link" } else { "search" });
            server_calls = Value::Array(steps.clone());
        }
        let found = |x: &Value| x.as_array().is_some_and(|a| !a.is_empty());
        if found(&v["web_search"]) || found(&delta["annotations"]) {
            out.searched("search");
        }
        Ok(false)
    })
    .await;
    // Billed however the stream ended: what was counted by then counts.
    usage::add(out.kind, &used);
    read?;
    // DashScope tells of a search only in the usage, and may tell of none as a count of 0.
    // Without any usage, there may have been one.
    let searches = &used["x_tools"]["search"];
    let searched = searches.is_object() && searches["count"].as_u64().is_none_or(|n| n > 0);
    if search && matches!(t.search, Search::Body(_)) && (used.is_null() || searched) {
        out.searched("search");
    }
    if let Some(full) = cut {
        let wrote = text.chars().count() + reasoning.chars().count();
        let chat: usize = msgs.iter().filter_map(|m| m["content"].as_str()).map(|s| s.chars().count()).sum();
        return Err(Fail::Cut(full || (wrote < BRIEF && chat > FULL)));
    }
    if !ended {
        return Err(Fail::Midway(UNENDED.into()));
    }
    // As a refusal in Anthropic's format: what came before it isn't kept as said, and no tool
    // half called runs.
    if filtered {
        let assistant = json!({ "role": "assistant", "content": Value::Null });
        return Ok(Round { calls: Vec::new(), assistant, wrote: out.wrote, refused: true, paused: false });
    }

    for (i, c) in calls.iter_mut().enumerate() {
        if c["id"].as_str().unwrap_or("").is_empty() {
            c["id"] = format!("call_{i}").into();
        }
    }
    let content = if text.is_empty() { Value::Null } else { Value::String(text) };
    let mut assistant = json!({ "role": "assistant", "content": content });
    if !calls.is_empty() {
        assistant["tool_calls"] = Value::Array(calls.clone());
    }
    // Models that think aloud want their thinking back within the turn: without it they think
    // it all over again after each tool.
    // `reasoning` only to OpenRouter, which says it takes it back: other servers that send it
    // (LM Studio, vLLM) may not take a field they don't know in a message. After the turn only
    // those that ask for it get any of it back (thought.rs).
    if !reasoning.is_empty() && reasoning_key == thought::FIELD {
        thought::given(t);
    }
    if !details.is_empty() {
        assistant["reasoning_details"] = Value::Array(details);
    } else if !reasoning.is_empty() && (reasoning_key != "reasoning" || takes_reasoning(t)) {
        assistant[reasoning_key] = reasoning.into();
    }
    if !server_calls.is_null() {
        assistant["server_tool_calls"] = server_calls;
    }
    Ok(Round {
        calls: calls
            .iter()
            .map(|c| Call {
                id: c["id"].as_str().unwrap_or("").to_owned(),
                name: c["function"]["name"].as_str().unwrap_or("").to_owned(),
                input: serde_json::from_str(c["function"]["arguments"].as_str().unwrap_or("")).unwrap_or(Value::Null),
            })
            .collect(),
        assistant,
        wrote: out.wrote,
        refused: false,
        paused: false,
    })
}

/// Pieces a streamed tool call together. Anything a provider adds to it (Gemini's
/// thought signatures) is kept, to be sent back as it came.
fn merge_call(calls: &mut Vec<Value>, tc: &Value) {
    let i = tc["index"].as_u64().unwrap_or(0) as usize;
    while calls.len() <= i {
        calls.push(json!({ "id": "", "type": "function", "function": { "name": "", "arguments": "" } }));
    }
    let c = &mut calls[i];
    for (k, v) in tc.as_object().into_iter().flatten() {
        match k.as_str() {
            "index" | "type" => {}
            "id" => {
                if v.as_str().is_some_and(|s| !s.is_empty()) {
                    c["id"] = v.clone();
                }
            }
            "function" => {
                if let Some(name) = v["name"].as_str().filter(|s| !s.is_empty()) {
                    c["function"]["name"] = name.into();
                }
                if let Some(args) = v["arguments"].as_str() {
                    let all = c["function"]["arguments"].as_str().unwrap_or("").to_owned() + args;
                    c["function"]["arguments"] = all.into();
                }
            }
            _ => c[k] = v.clone(),
        }
    }
}

/// Whether `t` takes thinking back as `reasoning` in the model's own messages: OpenRouter, as a
/// provider of its own or at its address.
fn takes_reasoning(t: &Target) -> bool {
    matches!(t.reasoning, Router) || t.base.contains("openrouter.ai")
}

/// Pieces OpenRouter's `reasoning_details` together: more of the block that came last, or the
/// next one. They go back as they came, in the same order.
fn merge_detail(details: &mut Vec<Value>, piece: &Value) {
    let more = |last: &Value| !piece["index"].is_null() && last["index"] == piece["index"] && last["type"] == piece["type"];
    if !details.last().is_some_and(more) {
        details.push(piece.clone());
        return;
    }
    let Some(last) = details.last_mut() else { return };
    for (k, v) in piece.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()) {
        match (k.as_str(), v.as_str()) {
            ("text" | "summary" | "data", Some(s)) => append(last, k, s),
            _ => last[k] = v.clone(),
        }
    }
}

fn append(block: &mut Value, field: &str, s: &str) {
    let all = block[field].as_str().unwrap_or("").to_owned() + s;
    block[field] = all.into();
}

/// The system prompt as Anthropic's format takes it: one text, or, with a part that is the
/// chat's own, two blocks (see `System`).
fn system_blocks(system: &System) -> Value {
    // An empty block is turned down.
    if system.chat.is_empty() || system.lasting.is_empty() {
        return system.whole().into();
    }
    json!([{ "type": "text", "text": system.lasting }, { "type": "text", "text": system.chat }])
}

/// Anthropic caches a prefix only up to a mark the request puts there. The official endpoint
/// places one itself, after the last block, and moves it along as the chat grows; endpoints
/// that only speak the format may not know that field, so they get the marks on the blocks:
/// after the system prompt, and after the user's latest message (two of the four allowed).
/// A system prompt in two blocks gets those marks at the official endpoint too: the mark
/// after the first block is what the next chat finds cached, which a mark that only follows
/// the chat along never leaves.
fn mark_cache(body: &mut Value, official: bool) {
    if official && !body["system"].is_array() {
        body["cache_control"] = json!({ "type": "ephemeral" });
        return;
    }
    mark_first(&mut body["system"]);
    mark_last_user(&mut body["messages"], false);
}

/// OpenRouter passes the same marks on to Claude in the OpenAI format, and Claude caches
/// nothing without them: after the system message (its first block, with the chat's own
/// part in a second), and after the user's latest text.
fn mark_cache_openrouter(base: &str, model: &str, system: &System, body: &mut Value) {
    let host = reqwest::Url::parse(base).ok().and_then(|u| u.host_str().map(str::to_ascii_lowercase));
    let claude = model.trim_start_matches('~').starts_with("anthropic/");
    if host.as_deref() != Some("openrouter.ai") || !claude {
        return;
    }
    if let Some(first) = body["messages"].as_array_mut().and_then(|m| m.first_mut()).filter(|m| m["role"] == "system") {
        first["content"] = system_blocks(system);
        mark_first(&mut first["content"]);
    }
    mark_last_user(&mut body["messages"], true);
}

/// A text given as a string becomes one marked block; of blocks, the first is marked. An
/// empty one is left alone.
fn mark_first(content: &mut Value) {
    if let Some(text) = content.as_str().filter(|s| !s.trim().is_empty()) {
        *content = json!([{ "type": "text", "text": text, "cache_control": { "type": "ephemeral" } }]);
    } else if let Some(first) = content.as_array_mut().and_then(|b| b.first_mut()).filter(|b| b.is_object()) {
        first["cache_control"] = json!({ "type": "ephemeral" });
    }
}

/// Marks the last message when it is the user's: its text, or its last block (`text_only`:
/// its last text block, as the OpenAI format's pictures don't take the mark).
fn mark_last_user(messages: &mut Value, text_only: bool) {
    let Some(last) = messages.as_array_mut().and_then(|m| m.last_mut()).filter(|m| m["role"] == "user") else { return };
    if last["content"].is_string() {
        mark_first(&mut last["content"]);
    } else if let Some(blocks) = last["content"].as_array_mut() {
        let block = blocks.iter_mut().rev().find(|b| b.is_object() && (!text_only || b["type"] == "text"));
        if let Some(block) = block {
            block["cache_control"] = json!({ "type": "ephemeral" });
        }
    }
}

async fn anthropic_round(t: &Target, system: &System, msgs: &[Value], kit: Kit, last: bool, out: &mut Speaker<'_>) -> Result<Round, Fail> {
    let mut body = json!({
        "model": t.model,
        // Thinking counts toward it, and a high reasoning level can think long before a
        // short reply. 32000 is as much as Opus 4 / 4.1 take; others' Claude models may
        // take less, so they keep a common limit.
        "max_tokens": if t.official { 32000 } else { 8192 },
        "stream": true,
        "system": system_blocks(system),
        "messages": msgs,
    });
    let mut list: Vec<Value> = Vec::new();
    for (name, description, input_schema) in own_tools(t, kit) {
        list.push(json!({ "name": name, "description": description, "input_schema": input_schema }));
    }
    if kit.search && t.search == Search::Anthropic {
        // The plain version: the newer one filters results with code first, which takes
        // longer than a short chat reply is worth, and isn't there for every model.
        list.push(json!({ "type": "web_search_20250305", "name": "web_search", "max_uses": MAX_SEARCHES }));
    }
    if !list.is_empty() {
        body["tools"] = Value::Array(list);
        // The tools stay listed even then: the history has tool_use blocks in it.
        if last {
            body["tool_choice"] = json!({ "type": "none" });
        }
    }
    // The user's reasoning level, where the model takes it (`level_for` in target.rs);
    // left to the model, nothing goes in. The model by its name wherever it's served
    // (proxies may put a vendor prefix or a date on it, or write "4.6" for "4-6").
    let model = plain(&t.model);
    match t.level.as_str() {
        "" => {}
        // Its way of turning thinking off: "disabled" is turned down.
        "off" if model.contains("claude-sonnet-5-5") => body["thinking"] = json!({ "type": "between_tools" }),
        "off" => body["thinking"] = json!({ "type": "disabled" }),
        level => {
            body["output_config"] = json!({ "effort": level });
            // These think only when asked to: effort alone leaves thinking off.
            if ["claude-opus-4-8", "claude-opus-4-7", "claude-opus-4-6", "claude-sonnet-4-6"].iter().any(|m| model.contains(m)) {
                body["thinking"] = json!({ "type": "adaptive" });
            }
        }
    }
    mark_cache(&mut body, t.official);
    let beta = t.fallbacks().then(|| {
        body["fallbacks"] = "default".into();
        FALLBACK_BETA
    });
    let resp = post(t, "messages", &body, beta).await?;

    // Every block as it came, thinking and signatures included: a turn that goes on
    // after a tool call has to send them back unchanged.
    let mut blocks: Vec<Value> = Vec::new();
    let mut partial: Vec<String> = Vec::new();
    let mut stop = String::new();
    let mut used = json!({});
    // As in OpenAI's format: a stream that just stops is cut off midway.
    let mut ended = false;
    // Blocks whose end came: a tool call before that has only part of its input.
    let mut whole: Vec<bool> = Vec::new();
    let read = each_event(out.live(), resp, |data| {
        let Ok(v) = serde_json::from_str::<Value>(data) else { return Ok(false) };
        let i = v["index"].as_u64().unwrap_or(0) as usize;
        if blocks.len() <= i {
            blocks.resize(i + 1, Value::Null);
            partial.resize(i + 1, String::new());
            whole.resize(i + 1, false);
        }
        match v["type"].as_str().unwrap_or("") {
            "content_block_start" => {
                blocks[i] = v["content_block"].clone();
                // Each search as it goes out, and its results as they come.
                if blocks[i]["type"] == "server_tool_use" {
                    out.searching("search");
                } else if blocks[i]["type"] == "web_search_tool_result" {
                    // Its content is the results, or an error (out of searches, say).
                    if blocks[i]["content"]["type"] == "web_search_tool_result_error" {
                        out.search_failed("search");
                    } else {
                        out.searched("search");
                    }
                }
            }
            "content_block_delta" => {
                let d = &v["delta"];
                match d["type"].as_str().unwrap_or("") {
                    "text_delta" => {
                        let s = d["text"].as_str().unwrap_or("");
                        append(&mut blocks[i], "text", s);
                        out.say(s);
                    }
                    "thinking_delta" => append(&mut blocks[i], "thinking", d["thinking"].as_str().unwrap_or("")),
                    "signature_delta" => blocks[i]["signature"] = d["signature"].clone(),
                    "input_json_delta" => partial[i].push_str(d["partial_json"].as_str().unwrap_or("")),
                    _ => {}
                }
            }
            "content_block_stop" => {
                whole[i] = true;
                if !partial[i].is_empty() {
                    blocks[i]["input"] = serde_json::from_str(&partial[i]).unwrap_or_else(|_| json!({}));
                }
                if blocks[i]["type"] == "server_tool_use" {
                    out.searches_for(blocks[i]["input"]["query"].as_str().unwrap_or("").trim());
                }
            }
            "message_start" if v["message"]["usage"].is_object() => used = v["message"]["usage"].clone(),
            "message_delta" => {
                // As it is by now; what it doesn't name is as it was at the start.
                for (k, n) in v["usage"].as_object().into_iter().flatten() {
                    used[k] = n.clone();
                }
                if let Some(s) = v["delta"]["stop_reason"].as_str() {
                    stop = s.to_owned();
                }
            }
            "message_stop" => {
                ended = true;
                return Ok(true);
            }
            "error" => {
                let e = &v["error"];
                return Err(in_stream(e));
            }
            _ => {}
        }
        Ok(false)
    })
    .await;
    // Billed however the stream ended: the input is counted from the start.
    usage::add(out.kind, &used);
    read?;
    if stop == "max_tokens" || stop == "model_context_window_exceeded" {
        return Err(Fail::Cut(stop != "max_tokens"));
    }
    // Why it stopped is enough, as in OpenAI's format: a relay may not pass `message_stop` on.
    if !(ended || !stop.is_empty()) || blocks.iter().zip(&whole).any(|(b, &done)| b["type"] == "tool_use" && !done) {
        return Err(Fail::Midway(UNENDED.into()));
    }
    blocks.retain(|b| !b.is_null());
    let refused = stop == "refusal";
    if let Some(at) = blocks.iter().rposition(|b| b["type"] == "fallback") {
        // The model before the fallback declined: its thinking and tool calls don't go
        // back (nor run), only what it said and the fallback block itself.
        let mut i = 0;
        blocks.retain(|b| {
            i += 1;
            i > at || !matches!(b["type"].as_str(), Some("thinking" | "redacted_thinking" | "tool_use"))
        });
    } else if refused {
        // A refusal cuts the reply off; what came before it isn't kept as said.
        blocks.retain(|b| b["type"] != "text");
    }
    let calls = blocks
        .iter()
        .filter(|b| b["type"] == "tool_use")
        .map(|b| Call {
            id: b["id"].as_str().unwrap_or("").to_owned(),
            name: b["name"].as_str().unwrap_or("").to_owned(),
            input: b["input"].clone(),
        })
        .collect();
    let paused = stop == "pause_turn";
    Ok(Round { calls, assistant: json!({ "role": "assistant", "content": blocks }), wrote: out.wrote, refused, paused })
}

/// On the `last` round the model may not call a tool any more, so that the turn ends
/// with an answer instead of a call nobody will run.
pub async fn send(t: &Target, system: &System, msgs: &[Value], kit: Kit, last: bool, out: &mut Speaker<'_>) -> Result<Round, Fail> {
    out.begin();
    let mut round = match t.wire {
        Wire::OpenAi => openai_round(t, system, msgs, kit, last, out).await,
        Wire::Anthropic => anthropic_round(t, system, msgs, kit, last, out).await,
    }?;
    out.end();
    round.wrote = out.wrote;
    Ok(round)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasoning_in_pieces_goes_back_whole() {
        let mut details = Vec::new();
        for piece in [
            json!({ "type": "reasoning.text", "index": 0, "text": "先搜", "signature": null }),
            json!({ "type": "reasoning.text", "index": 0, "text": "一下" }),
            json!({ "type": "reasoning.text", "index": 0, "signature": "s1" }),
            json!({ "type": "reasoning.encrypted", "index": 1, "data": "AAAA" }),
            json!({ "type": "reasoning.summary", "summary": "没有序号" }),
            json!({ "type": "reasoning.summary", "summary": "各是各的" }),
        ] {
            merge_detail(&mut details, &piece);
        }
        assert_eq!(
            details,
            [
                json!({ "type": "reasoning.text", "index": 0, "text": "先搜一下", "signature": "s1" }),
                json!({ "type": "reasoning.encrypted", "index": 1, "data": "AAAA" }),
                json!({ "type": "reasoning.summary", "summary": "没有序号" }),
                json!({ "type": "reasoning.summary", "summary": "各是各的" }),
            ]
        );
    }

    #[test]
    fn a_budget_is_a_number_of_tokens() {
        assert_eq!(["4k", "4000", "8192", "low", "k", "9999999k"].map(tokens), [Some(4000), Some(4000), Some(8192), None, None, None]);
        assert_eq!(
            ["8K", "8 k", "8,000", "4.5k", "0", " 16k "].map(tokens),
            [Some(8000), Some(8000), Some(8000), Some(4500), Some(0), Some(16000)]
        );
        assert_eq!(["1e3", "-1", "4.5", "1.2.3k", ".k", "inf"].map(tokens), [None, None, None, None, None, None]);
    }

    #[test]
    fn anthropic_requests_mark_what_to_cache() {
        let body = || {
            json!({
                "system": "你是桌宠",
                "messages": [
                    { "role": "user", "content": "早" },
                    { "role": "assistant", "content": "早呀" },
                    { "role": "user", "content": "今天干嘛" },
                ],
            })
        };
        let mark = json!({ "type": "ephemeral" });
        // The official endpoint places the mark itself, after the last block.
        let mut official = body();
        mark_cache(&mut official, true);
        assert_eq!(official["cache_control"], mark);
        assert_eq!(official["system"], "你是桌宠");
        // Elsewhere on the blocks: the system prompt and the latest message, nothing before.
        let mut other = body();
        mark_cache(&mut other, false);
        assert!(other.get("cache_control").is_none());
        assert_eq!(other["system"], json!([{ "type": "text", "text": "你是桌宠", "cache_control": mark }]));
        assert_eq!(other["messages"][2]["content"], json!([{ "type": "text", "text": "今天干嘛", "cache_control": mark }]));
        assert_eq!(other["messages"][0]["content"], "早");
        // Tool results: on the last of them.
        let mut tools = json!({ "system": "", "messages": [{ "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": "a", "content": "x" },
            { "type": "tool_result", "tool_use_id": "b", "content": "y" },
        ] }] });
        mark_cache(&mut tools, false);
        assert_eq!(tools["system"], "");
        assert!(tools["messages"][0]["content"][0].get("cache_control").is_none());
        assert_eq!(tools["messages"][0]["content"][1]["cache_control"], mark);
        // A chat's own part after what the next chat starts with too: the mark goes between
        // them, at the official endpoint as well.
        let two = System { lasting: "你是桌宠".into(), chat: "今天是周五".into() };
        for official in [true, false] {
            let mut split = body();
            split["system"] = system_blocks(&two);
            mark_cache(&mut split, official);
            assert!(split.get("cache_control").is_none());
            assert_eq!(
                split["system"],
                json!([{ "type": "text", "text": "你是桌宠", "cache_control": mark }, { "type": "text", "text": "今天是周五" }])
            );
            assert_eq!(split["messages"][2]["content"][0]["cache_control"], mark);
        }
        assert_eq!(system_blocks(&System::plain("你是桌宠")), "你是桌宠");
        assert_eq!(system_blocks(&System { lasting: String::new(), chat: "今天是周五".into() }), "今天是周五");
    }

    #[test]
    fn openrouter_marks_what_claude_caches() {
        let body = || {
            json!({ "messages": [
                { "role": "system", "content": "你是桌宠" },
                { "role": "user", "content": [
                    { "type": "text", "text": "看这个" },
                    { "type": "image_url", "image_url": { "url": "data:," } },
                ] },
            ] })
        };
        let mark = json!({ "type": "ephemeral" });
        let plain = System::plain("你是桌宠");
        let mut claude = body();
        mark_cache_openrouter("https://openrouter.ai/api/v1", "anthropic/claude-opus-5.5", &plain, &mut claude);
        assert_eq!(claude["messages"][0]["content"], json!([{ "type": "text", "text": "你是桌宠", "cache_control": mark }]));
        assert_eq!(claude["messages"][1]["content"][0]["cache_control"], mark);
        assert!(claude["messages"][1]["content"][1].get("cache_control").is_none());
        // The chat's own part in a block after the marked one.
        let two = System { lasting: "你是桌宠".into(), chat: "今天是周五".into() };
        let mut claude = body();
        mark_cache_openrouter("https://openrouter.ai/api/v1", "anthropic/claude-opus-5.5", &two, &mut claude);
        let blocks = json!([{ "type": "text", "text": "你是桌宠", "cache_control": mark }, { "type": "text", "text": "今天是周五" }]);
        assert_eq!(claude["messages"][0]["content"], blocks);
        // Other models there, and Claude elsewhere, are left as they were.
        for (base, model) in [("https://openrouter.ai/api/v1", "openai/gpt-5"), ("https://example.com/v1", "anthropic/claude-opus-5.5")] {
            let mut other = body();
            mark_cache_openrouter(base, model, &plain, &mut other);
            assert_eq!(other, body());
        }
    }
}
