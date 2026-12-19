//! What went wrong, in words, and what an error message says the model can't do.

use super::target::Target;
use serde_json::Value;

#[derive(Clone, Debug)]
pub enum Fail {
    /// The chat was closed meanwhile.
    Stopped,
    /// The model doesn't do tools, so the screenshot tool has to go.
    NoTools,
    /// The model doesn't do the provider's web search, so that has to go.
    NoSearch,
    /// The reply was cut off: by the limit on what the model writes or (true) as the chat
    /// left no room for it.
    Cut(bool),
    Status(u16, String),
    /// The network, or an error in the middle of the stream.
    Midway(String),
    Other(String),
}

pub fn net(e: reqwest::Error) -> Fail {
    // A request that couldn't even be put together (an address that isn't one) stays so.
    if e.is_builder() {
        return Fail::Other(format!("请求没发出去，看看设置里的地址对不对：{e}"));
    }
    Fail::Midway(if e.is_timeout() {
        "等了半天没回音，网络可能不太好".into()
    } else if e.is_connect() {
        "连不上服务器，看看网络或代理？".into()
    } else {
        format!("网络出错了：{e}")
    })
}

/// An error in the middle of the stream, with what the provider said: its message, and its
/// code and type where the message doesn't say them (some say `content_filter` only there).
pub fn in_stream(e: &Value) -> Fail {
    let msg = e["message"].as_str().map_or_else(|| e.to_string(), str::to_owned);
    let mut said = clip(&msg, 160);
    for w in [&e["code"], &e["type"]].iter().filter_map(|w| w.as_str()).filter(|w| !w.is_empty() && !msg.contains(w)) {
        said.push_str(&format!("（{}）", clip(w, 40)));
    }
    Fail::Midway(format!("出错了{THEY_SAID}{said}"))
}

/// Where what an error says in the pet's own words ends and what the provider said, in
/// theirs, begins. The front end (thread.js `fixInSettings`) only goes by what comes before.
pub const THEY_SAID: &str = "。服务商说：";

pub fn describe(f: Fail) -> String {
    match f {
        Fail::Stopped => String::new(),
        Fail::NoTools => "这个模型用不了工具".into(),
        Fail::NoSearch => "这个模型用不了联网搜索".into(),
        Fail::Cut(false) => TRUNCATED.into(),
        Fail::Cut(true) => "聊天太长，没给回复留下地方".into(),
        Fail::Midway(m) | Fail::Other(m) => m,
        // Where it points (`status` says it so), or what the provider said if it didn't say.
        Fail::Status(code @ 300..=399, to) => {
            let hint = "这个地址跳转到了别处，为了不把密钥带过去没有跟着走";
            if to.starts_with(MOVED_TO) {
                format!("{hint}。请在设置里直接填跳转后的地址（{code}）：{to}")
            } else {
                // With nowhere it points, the provider's own docs say where it is now.
                let hint = format!("{hint}，也没说跳到哪。请查服务商文档里的新地址，填到设置里（{code}）");
                if to.is_empty() {
                    hint
                } else {
                    format!("{hint}{THEY_SAID}{to}")
                }
            }
        }
        Fail::Status(code, msg) => {
            let hint = match code {
                401 | 403 => "API 密钥不对，或者没有权限",
                402 => "余额不足",
                404 => "找不到这个模型或地址",
                // Some providers turn a model they don't have down as a bad request.
                400 if no_such_model(&msg) => "找不到这个模型",
                429 => "请求太频繁，或者额度用完了",
                500..=599 => "服务商那边出错了",
                _ => "请求被拒绝了",
            };
            if msg.is_empty() {
                format!("{hint}（{code}）")
            } else {
                format!("{hint}（{code}）{THEY_SAID}{msg}")
            }
        }
    }
}

/// A request turned down for asking for a model the provider doesn't have.
pub fn no_such_model(msg: &str) -> bool {
    let m = msg.to_lowercase();
    m.contains("model_not_found")
        || m.contains("模型不存在")
        || (m.contains("model")
            && ["not found", "not exist", "no such model", "unknown model", "invalid model"].iter().any(|w| m.contains(w)))
}

/// `describe`, with a word on what to change in the settings where the reasoning
/// setting is what the request was turned down for.
pub fn explain(f: Fail, t: &Target) -> String {
    let pair = matches!(&f, Fail::Status(_, m) if m.contains("client tools") && m.contains("thinking mode"));
    let reasoning = !t.level.is_empty() && about_reasoning(&f, &t.model);
    let long = too_long(&f);
    let s = describe(f);
    let more = if long {
        "。内容超过了这个模型的上下文：少发一点，或者换个上下文更长的模型"
    } else if pair {
        "。DeepSeek 关掉思考时不让看屏幕和它自带的搜索同时用：在设置的「AI 聊天 › 服务商与模型」里给推理换一档，或者在「AI 聊天」里改用 Exa 搜索"
    } else if reasoning {
        "。可能是这个模型不支持这档推理：在设置的「AI 聊天 › 服务商与模型」里换一档，或者选 default"
    } else {
        ""
    };
    // Before what the provider said, with the rest of the pet's own words.
    match s.find(THEY_SAID) {
        Some(i) => format!("{}{more}{}", &s[..i], &s[i..]),
        None => s + more,
    }
}

/// A reply cut off at the output limit, usually by long thinking.
pub const TRUNCATED: &str = "回复到了输出长度上限，被截断了（多半是想得太久）。在设置的「AI 聊天 › 服务商与模型」里把推理调低一档再试";

pub fn clip(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        s.chars().take(n).collect::<String>() + "…"
    } else {
        s.to_string()
    }
}

/// A response from `url` that isn't a success: what it says, or for a redirect, which isn't
/// followed (the key would go along), where it points.
pub async fn status(url: &str, resp: reqwest::Response) -> Fail {
    let code = resp.status();
    let moved = code.is_redirection().then(|| moved_to(url, resp.headers())).flatten();
    let body = resp.text().await.unwrap_or_default();
    Fail::Status(code.as_u16(), moved.map_or_else(|| error_message(&body), |to| format!("{MOVED_TO}{to}")))
}

/// How a redirect's `Fail::Status` starts, before where it points.
const MOVED_TO: &str = "跳转到 ";

/// Where a redirect from `url` points: its scheme, host and path, without whatever else
/// (a query, a user name) may be in it.
fn moved_to(url: &str, headers: &reqwest::header::HeaderMap) -> Option<String> {
    let to = headers.get(reqwest::header::LOCATION)?.to_str().ok()?;
    let mut to = reqwest::Url::parse(url).ok()?.join(to).ok()?;
    to.set_query(None);
    to.set_fragment(None);
    to.set_username("").ok()?;
    to.set_password(None).ok()?;
    Some(clip(to.as_str(), 160))
}

/// The message in an error response, whichever shape the provider gives it.
pub fn error_message(body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let msg = [&v["error"]["message"], &v["error"], &v["message"], &v["msg"]]
        .iter()
        .find_map(|x| x.as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| body.trim().to_owned());
    clip(&msg, 160)
}

/// A request turned down for what it asks, rather than for the key, the balance or the rate.
fn turned_down(code: u16) -> bool {
    (400..500).contains(&code) && !matches!(code, 401 | 402 | 403 | 429)
}

/// A request that is more than the model takes, turned down in the words of the providers
/// (any of which may also come as an error in the stream) or leaving no room for the reply.
pub fn too_long(f: &Fail) -> bool {
    const SIGNS: &[&str] = &[
        "prompt is too long",     // Anthropic
        "input is too long",      // Bedrock
        "prompt tokens too long", // Qianfan
        "prompt too long",        // Ollama
        "context length",         // OpenAI, DeepSeek, Mistral, OpenRouter, LM Studio
        "context window",         // OpenAI, MiniMax
        "context size",           // llama.cpp
        "context_length",         // codes given as the message
        "tokens exceed",          // OpenAI
        "input token count",      // Gemini
        "maximum prompt length",  // xAI
        "maximum model length",   // vLLM
        "`inputs` tokens",        // TGI
        "reduce the length",      // Groq
        "model token limit",      // Kimi
        "input length",           // Qwen, Doubao
        "token length exceed",    // Qwen
        "seq_len",                // Qwen, SiliconFlow
        "max message tokens",     // Doubao
        "max input characters",   // Qianfan
        "超长",                   // Zhipu
    ];
    let says = |msg: &str| {
        let m = msg.to_lowercase();
        SIGNS.iter().any(|w| m.contains(w))
    };
    match f {
        Fail::Cut(full) => *full,
        Fail::Status(413, _) => true,
        Fail::Status(code, msg) => turned_down(*code) && says(msg),
        Fail::Midway(msg) | Fail::Other(msg) => says(msg),
        _ => false,
    }
}

/// What may well go through when asked again a moment later: the network, the provider's
/// side having trouble, too many requests at once. Not what stays wrong until the user does
/// something about it: the key, the model, the balance, a chat too long.
pub fn passing(f: &Fail) -> bool {
    // The balance or the plan's quota used up also comes as a 429, or in the stream.
    const SPENT: &[&str] = &["insufficient", "billing", "current quota", "余额", "欠费", "充值"];
    let spent = |msg: &str| {
        let m = msg.to_lowercase();
        SPENT.iter().any(|w| m.contains(w))
    };
    match f {
        Fail::Status(408 | 425 | 500..=599, _) => true,
        Fail::Status(429, msg) => !spent(msg),
        Fail::Midway(msg) => !spent(msg) && !too_long(f) && !msg.split_once(THEY_SAID).is_some_and(|(_, said)| stays(said)),
        _ => false,
    }
}

/// What a provider says in the stream (some relays and OpenAI-compatible services send
/// these there rather than as a status) that asking again won't change: a model it doesn't
/// have, the key or what it may do, or the content turned down, which would only be made
/// again to be turned down again.
fn stays(said: &str) -> bool {
    const SIGNS: &[&str] = &[
        // The key, or what it may do.
        "api key",
        "api_key",
        "apikey",
        "unauthorized",
        "authentication",
        "permission",
        "forbidden",
        "密钥",
        "鉴权",
        "认证",
        "权限",
        // The content turned down.
        "content_filter",
        "content filter",
        "content_policy",
        "content policy",
        "content management", // Azure OpenAI
        "was filtered",
        "moderation",
        "safety",
        "sensitive",
        "敏感",
        "审核",
        "违规",
    ];
    let m = said.to_lowercase();
    no_such_model(said) || SIGNS.iter().any(|w| m.contains(w))
}

/// A request turned down over thinking: the reasoning setting asks for what the model
/// can't do, or (DeepSeek) the tools it was given need thinking on. That goes to the
/// user as it is, rather than as a reason to drop the screenshot tool or the search.
fn about_reasoning(f: &Fail, model: &str) -> bool {
    match f {
        Fail::Status(code, msg) if turned_down(*code) => mentions_reasoning(msg, model),
        _ => false,
    }
}

/// Whether an error message is about thinking. Model names count for nothing: errors
/// often name the model, and "phi4-reasoning does not support tools" is about tools.
/// So the model asked for goes first, then any word shaped like a model id (with a
/// slash or a colon inside, or a hyphen and a digit, like "qwq-32b-thinking"), and only
/// the words left are looked at. Parameter names like "reasoning_effort" stay.
fn mentions_reasoning(msg: &str, model: &str) -> bool {
    let mut m = msg.to_lowercase();
    let model = model.trim().to_lowercase();
    if !model.is_empty() {
        m = m.replace(&model, " ");
    }
    // Never part of a model id.
    if ["思考", "推理"].iter().any(|w| m.contains(w)) {
        return true;
    }
    let model_like = |w: &str| w.contains('/') || w.contains(':') || (w.contains('-') && w.chars().any(|c| c.is_ascii_digit()));
    m.split(|c: char| !(c.is_ascii_alphanumeric() || "-_.:/".contains(c)))
        .map(|w| w.trim_matches(|c: char| "-_.:/".contains(c)))
        .filter(|w| !w.is_empty() && !model_like(w))
        .any(|w| ["thinking", "reasoning", "effort"].iter().any(|k| w.contains(k)))
}

/// A model that doesn't do tools (many local ones) turns down any request offering
/// them, and says so. One too long for the model may say how much of it was the tools.
pub fn refuses_tools(f: &Fail, model: &str) -> bool {
    match f {
        Fail::Status(code, msg) if turned_down(*code) && !about_reasoning(f, model) && !too_long(f) => {
            let m = msg.to_lowercase();
            m.contains("tool") || m.contains("function")
        }
        _ => false,
    }
}

/// A model the provider's web search isn't there for (or an account it isn't turned on
/// for) turns the request down, naming the search. Only that: a request turned down
/// for anything else mentioning "tools" or "web" would otherwise cost the search until
/// the pet restarts, and the model would be told it can't go online. One too long for the
/// model may count the search's results in.
pub fn rejects_search(f: &Fail, model: &str) -> bool {
    match f {
        Fail::Status(code, msg) if turned_down(*code) && !about_reasoning(f, model) && !too_long(f) => {
            let m = msg.to_lowercase();
            ["search", "联网", "搜索"].iter().any(|w| m.contains(w))
        }
        _ => false,
    }
}

/// A model that doesn't take images turns down a request carrying one, and says so. One
/// too long for the model may count the images in, and one that takes images turns down too
/// many, or too big a one: neither means it takes none.
pub fn rejects_images(f: &Fail) -> bool {
    const TOO_MUCH: &[&str] = &["too many", "too large", "exceed", "maximum", "max ", "at most", "limit", "太多", "太大", "超过", "上限"];
    match f {
        Fail::Status(code, msg) if turned_down(*code) && !too_long(f) => {
            let m = msg.to_lowercase();
            let said = ["image", "vision", "multimodal", "multi-modal", "图片", "图像"].iter().any(|w| m.contains(w));
            said && !TOO_MUCH.iter().any(|w| m.contains(w))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_redirect_says_where_to_and_no_more() {
        let to = |loc: &str| {
            let mut h = reqwest::header::HeaderMap::new();
            h.insert(reqwest::header::LOCATION, loc.parse().unwrap());
            moved_to("https://api.example.com/v1/chat/completions", &h)
        };
        assert_eq!(to("https://user:pw@new.example.com/v1/chat?key=x#a").as_deref(), Some("https://new.example.com/v1/chat"));
        assert_eq!(to("/v2/chat").as_deref(), Some("https://api.example.com/v2/chat"));
        assert!(moved_to("https://api.example.com/", &reqwest::header::HeaderMap::new()).is_none());
    }

    fn status(msg: &str) -> Fail {
        Fail::Status(400, msg.into())
    }

    #[test]
    fn what_the_provider_said_comes_last() {
        assert_eq!(describe(Fail::Status(503, String::new())), "服务商那边出错了（503）");
        let said = describe(Fail::Status(401, "请到设置页更新密钥".into()));
        assert_eq!(said, format!("API 密钥不对，或者没有权限（401）{THEY_SAID}请到设置页更新密钥"));
        // A model it doesn't have, as a bad request.
        for msg in ["The model `gpt-9` does not exist", "Model not found: foo", "model_not_found", "模型不存在"] {
            assert!(describe(status(msg)).starts_with("找不到这个模型（400）"), "{msg}");
        }
        for msg in ["this model does not support tools", "Invalid effort level"] {
            assert!(describe(status(msg)).starts_with("请求被拒绝了"), "{msg}");
        }
        assert!(describe(Fail::Status(302, "跳转到 https://b/".into())).ends_with("（302）：跳转到 https://b/"));
        // With nowhere it points: no colon with nothing after it, and the provider's words last.
        assert!(describe(Fail::Status(301, String::new())).ends_with("也没说跳到哪。请查服务商文档里的新地址，填到设置里（301）"));
        assert!(describe(Fail::Status(307, "Moved".into())).ends_with(&format!("（307）{THEY_SAID}Moved")));
    }

    #[test]
    fn model_names_are_not_about_reasoning() {
        // Ollama, for a model that doesn't do tools.
        let f = status("registry.ollama.ai/library/phi4-reasoning:latest does not support tools");
        assert!(!about_reasoning(&f, "phi4-reasoning"));
        assert!(refuses_tools(&f, "phi4-reasoning"));
        // The model asked for, even where it has no digit or colon.
        let f = status("deepseek-reasoning does not support function calling");
        assert!(refuses_tools(&f, "deepseek-reasoning"));
        // Another name for it in the error, shaped like a model id.
        let f = status("model qwq-32b-thinking does not support tools");
        assert!(refuses_tools(&f, "qwq"));
        let f = status("kimi-k2-thinking: search is not supported for this model");
        assert!(rejects_search(&f, "kimi-k2-thinking-turbo"));
    }

    #[test]
    fn too_long_is_told_from_the_rest() {
        for msg in [
            "prompt is too long: 208310 tokens > 200000 maximum",
            "This model's maximum context length is 128000 tokens. However, your messages resulted in 150032 tokens (149500 in the messages, 532 in the functions).",
            "The input token count (1200000) exceeds the maximum number of tokens allowed (1048576).",
            "Range of input length should be [1, 129024]",
            "The decoder prompt (length 17772) is longer than the maximum model length of 16384.",
            "Total tokens of image and text exceed max message tokens.",
            "Prompt 超长",
            "context length exceeded: 140000 tokens, of which web_search results 90000",
        ] {
            assert!(too_long(&status(msg)), "{msg}");
            assert!(!rejects_search(&status(msg), "m"), "{msg}");
            assert!(!refuses_tools(&status(msg), "m") && !rejects_images(&status(msg)), "{msg}");
        }
        assert!(too_long(&Fail::Status(413, String::new())));
        // Taking images, just not so many of them.
        for msg in ["messages: Number of images exceeds maximum of 100", "Too many images in request. Max is 50.", "图片数量超过上限"]
        {
            assert!(!rejects_images(&status(msg)), "{msg}");
        }
        assert!(rejects_images(&status("This model does not support image input")));
        for msg in ["max_tokens must be at most 8192", "this model does not support tools", "Invalid effort level"] {
            assert!(!too_long(&status(msg)), "{msg}");
        }
        // A tool's description, which the user may have written.
        let f = status("Invalid 'tools[0].function.description': string too long. Expected a string with maximum length 1024");
        assert!(!too_long(&f) && refuses_tools(&f, "m"));
        // Waiting helps, not a shorter chat.
        for (code, msg) in [(429, "context length"), (503, "the queue is too long"), (504, "the request took too long")] {
            assert!(!too_long(&Fail::Status(code, msg.into())), "{msg}");
        }
    }

    #[test]
    fn an_error_in_the_stream_says_its_code_once() {
        let said = |e: Value| describe(in_stream(&e));
        assert_eq!(said(json!({ "message": "Blocked", "code": "content_filter" })), format!("出错了{THEY_SAID}Blocked（content_filter）"));
        assert_eq!(
            said(json!({ "message": "content_filter: blocked", "code": "content_filter" })),
            format!("出错了{THEY_SAID}content_filter: blocked")
        );
        assert_eq!(said(json!("oops")), format!("出错了{THEY_SAID}\"oops\""));
    }

    #[test]
    fn only_what_may_pass_is_tried_again() {
        let midway = |m: &str| Fail::Midway(format!("出错了{THEY_SAID}{m}"));
        for f in [
            Fail::Midway("连不上服务器，看看网络或代理？".into()),
            midway("Stream ended before a terminal response event"),
            midway("Overloaded"),
            in_stream(&json!({ "message": "Overloaded", "type": "overloaded_error" })),
            Fail::Status(429, "Rate limit reached for requests".into()),
            Fail::Status(503, String::new()),
            Fail::Status(529, "overloaded_error".into()),
        ] {
            assert!(passing(&f), "{f:?}");
        }
        for f in [
            Fail::Status(401, "invalid api key".into()),
            Fail::Status(402, "Insufficient Balance".into()),
            Fail::Status(404, String::new()),
            status("Invalid effort level"),
            Fail::Status(429, "You exceeded your current quota, please check your plan and billing details.".into()),
            Fail::Status(429, "账户余额不足，请充值".into()),
            midway("prompt is too long: 208310 tokens > 200000 maximum"),
            // In the stream too: a model it doesn't have, the key, the content turned down.
            midway("The model `gpt-9` does not exist"),
            midway("model_not_found"),
            midway("Incorrect API key provided"),
            midway("当前分组无权限访问该模型，权限不足"),
            midway("Output blocked by content_filter"),
            midway("The response was filtered due to the prompt triggering our safety system"),
            midway("内容涉及敏感信息，未通过审核"),
            midway("The response was filtered due to the prompt triggering Azure OpenAI's content management policy."),
            // Saying so only in its code.
            in_stream(&json!({ "message": "Request blocked", "code": "content_filter" })),
            // An address that isn't one: the request never went out.
            net(reqwest::Client::new().get("not an address").build().unwrap_err()),
            Fail::Cut(false),
            Fail::Stopped,
            Fail::Other("聊天太长了，模型又没压缩出来".into()),
        ] {
            assert!(!passing(&f), "{f:?}");
        }
    }

    #[test]
    fn reasoning_errors_still_count() {
        for msg in [
            "Unsupported value: 'reasoning_effort' does not support 'xhigh' with this model.",
            "client tools are not supported in non-thinking mode",
            "thinking: disabling is not supported for this model",
            "Invalid effort level",
            "当前模型不支持关闭思考",
        ] {
            let f = status(msg);
            assert!(about_reasoning(&f, "phi4-reasoning"), "{msg}");
            assert!(!refuses_tools(&f, "phi4-reasoning"), "{msg}");
            assert!(!rejects_search(&f, "phi4-reasoning"), "{msg}");
        }
        // Keys, balance and rate never count.
        assert!(!about_reasoning(&Fail::Status(429, "reasoning quota".into()), ""));
    }
}
