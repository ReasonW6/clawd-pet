//! The pet's own tools, as the model gets them.

use super::exa::MAX_PAGES;
use super::prompts::tool_part;
use super::providers::Search;
use super::target::Target;
use serde_json::{json, Value};

pub const TOOL: &str = "look_at_screen";

/// The web search the pet runs itself, through Exa, for any model that does tools.
pub const SEARCH_TOOL: &str = "web_search";

/// Reading whole pages through Exa, beside the search. Offered from the start, so that the
/// tools stay the same for the whole chat; which pages may open is up to `SEEN`.
pub const FETCH_TOOL: &str = "web_fetch";

/// The tool that changes a few of the pet's settings on the user's word
/// (`crate::change_setting`), for any model that does tools.
pub const SETTING_TOOL: &str = "change_setting";

/// Reading whole notes of what the pet remembers, of which the chat is told only what each
/// is about (memory.rs).
pub const MEMORY_TOOL: &str = "memory_read";

/// Reading the files the user gave the chat (files.rs). Offered from the start, as the page
/// reading is.
pub const FILE_TOOL: &str = "read_file";

/// Handing work on the user's files over to Claude Code, or only opening it (handoff.rs).
pub const CLAUDE_TOOL: &str = "ask_claude_code";

/// Notes read in one call, at most.
pub const MAX_NOTES: usize = 5;

/// The tools offered to the model this round.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Kit {
    /// The screenshot tool.
    pub shot: bool,
    /// The web search through Exa.
    pub exa: bool,
    /// Exa's deep searches, which only go with a key.
    pub deep: bool,
    /// The provider's own web search.
    pub search: bool,
    /// The provider's tool for opening links (DeepSeek's `deepseek_read_url`), offered
    /// with its search. Only while the user's message has a link in it, and never once
    /// the chat has looked at the screen: a page or a search result telling the model
    /// to open a link with what it saw (in a screenshot, or in its own reply about one
    /// earlier in the chat) would send the screen off to whoever wrote it. Reading pages
    /// through Exa (`FETCH_TOOL`) stays all the same: it opens only links that were there
    /// before, word for word, so nothing the model saw can go into one; and once the chat
    /// has looked, not those from pages either, which a page could list for the model to
    /// pick from (`SEEN`).
    pub links: bool,
    /// The tools any model that does tools gets: the settings (`SETTING_TOOL`), the user's
    /// files (`FILE_TOOL`), Claude Code (`CLAUDE_TOOL`).
    pub basic: bool,
    /// The tool for reading what it remembers (`MEMORY_TOOL`).
    pub memory: bool,
}

/// Whether the provider's search may open pages by itself, beyond searching: DeepSeek's
/// (with thinking on), and OpenRouter's, whose default engine may be the model's own
/// search with page fetching. Such a search could open a page carrying what the screen
/// showed, so it goes once the chat has looked (see `Kit::links`).
pub fn opens_pages(search: Search) -> bool {
    matches!(search, Search::Tools(s) if s.contains("read_url") || s.contains("openrouter:web_search"))
}

/// One of the provider's search tools that opens a link it's given.
pub fn reads_links(tool: &Value) -> bool {
    tool["type"].as_str().is_some_and(|s| s.ends_with("read_url"))
}

/// Whether the user's message has a link in it, for opening it.
pub fn has_link(s: &str) -> bool {
    let s = s.to_ascii_lowercase();
    ["http://", "https://", "www."].iter().any(|w| s.contains(w))
}

/// The search tool's arguments; the deep searches only with a key.
pub fn search_input(deep: bool) -> Value {
    let (modes, how) = if deep {
        (
            json!(["lite", "auto", "deep-lite", "deep"]),
            "auto 是默认；lite 最快，只查缓存，适合简单的事实，没搜到就换 auto；deep-lite 会扩展搜索词再综合，比 auto 慢几秒，适合要对比、综合几个来源的问题；deep 多轮搜索，最慢（可能十几秒），适合特别复杂的问题。deep-lite 和 deep 一轮合计最多 2 次。",
        )
    } else {
        (json!(["lite", "auto"]), "auto 是默认；lite 最快，只查缓存，适合简单的事实，没搜到就换 auto。")
    };
    json!({
        "type": "object",
        "properties": {
            "query": { "type": "string", "description": "要找的网页的描述，用户用什么语言就用什么语言。" },
            "mode": { "type": "string", "enum": modes, "description": how },
            "fresh": { "type": "boolean", "description": "要不要现在的信息：天气、比分、价格、今天的新闻。不填就是 true。实时要把太旧的网页重新抓一遍，会多花几秒；查历史、概念、文档这类不会变的东西时写 false。" },
            "count": { "type": "integer", "minimum": 3, "maximum": 20, "description": "要几条结果，不填是 10。简单的问题 3～5 条，要对比、列清单时 15～20 条。" },
        },
        "required": ["query"],
    })
}

/// The page reading tool's arguments.
fn fetch_input() -> Value {
    json!({
        "type": "object",
        "properties": { "urls": { "type": "array", "items": { "type": "string" }, "maxItems": MAX_PAGES } },
        "required": ["urls"],
    })
}

/// The pet's own tools offered this round: (name, description, arguments).
pub fn own_tools(t: &Target, kit: Kit) -> Vec<(&'static str, &str, Value)> {
    let mut list = Vec::new();
    let mut add = |offered: bool, name, part, input: fn() -> Value| {
        if offered {
            list.push((name, tool_part(&t.edits, part), input()));
        }
    };
    add(kit.exa, SEARCH_TOOL, "toolSearch", if kit.deep { || search_input(true) } else { || search_input(false) });
    add(kit.exa, FETCH_TOOL, "toolFetch", fetch_input);
    add(kit.shot, TOOL, "toolLook", || json!({ "type": "object", "properties": {} }));
    add(kit.basic, SETTING_TOOL, "toolSetting", setting_input);
    add(kit.basic, FILE_TOOL, "toolFile", file_input);
    add(kit.basic, CLAUDE_TOOL, "toolClaude", claude_input);
    add(kit.memory, MEMORY_TOOL, "toolMemory", memory_input);
    list
}

/// The settings tool's arguments.
fn setting_input() -> Value {
    json!({
        "type": "object",
        "properties": {
            "key": { "type": "string", "enum": ["nickname", "birthday", "chatty", "liveliness", "sleepEnabled", "size"] },
            "value": { "type": "string" },
        },
        "required": ["key", "value"],
    })
}

/// The file tool's arguments.
fn file_input() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "完整路径。" },
            "offset": { "type": "integer", "minimum": 0, "description": "从第几个字读起，PDF 是从第几页。不填就是从头。" },
        },
        "required": ["path"],
    })
}

/// The Claude Code tool's arguments.
fn claude_input() -> Value {
    json!({
        "type": "object",
        "properties": {
            "task": { "type": "string", "description": "要做什么，最多约 1500 个汉字。用户只说打开 Claude、没说要它做什么时不填，就只打开，输入框空着。" },
            "folder": { "type": "string", "description": "在哪个文件夹里做，完整路径。和 task 一起填。" },
        },
        "required": [],
    })
}

/// The memory tool's arguments.
fn memory_input() -> Value {
    json!({
        "type": "object",
        "properties": {
            "names": { "type": "array", "items": { "type": "string" }, "maxItems": MAX_NOTES, "description": "笔记的名字，照目录里写的，比如「习惯/作息」。" },
        },
        "required": ["names"],
    })
}

impl Kit {
    /// Tools of the pet's own, which the model must be able to call.
    pub fn own(self) -> bool {
        self.shot || self.exa || self.basic || self.memory
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_only_when_sent() {
        assert!(has_link("看看这个 https://example.com/a"));
        assert!(has_link("WWW.example.com"));
        assert!(!has_link("今天大阪天气怎么样"));
        let tools: Vec<Value> = serde_json::from_str(r#"[{"type":"deepseek_web_search"},{"type":"deepseek_read_url"}]"#).unwrap();
        let kept: Vec<&Value> = tools.iter().filter(|x| !reads_links(x)).collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0]["type"], "deepseek_web_search");
    }
}
