//! The AI providers there are, and which reasoning levels their models take.

use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Wire {
    OpenAi,
    Anthropic,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub wire: Wire,
    /// Empty for the custom ones, where the user gives it.
    pub base_url: &'static str,
    /// Used until the user picks one. Empty: pick from the provider's own list.
    pub model: &'static str,
    /// A few to choose from before the provider's full list is fetched.
    pub models: &'static [&'static str],
    /// Where to get an API key.
    pub key_url: &'static str,
    pub needs_key: bool,
    /// The provider's own web search, told to the settings page as whether there is one.
    #[serde(serialize_with = "has_search")]
    pub search: Search,
    /// The reasoning levels its models take, from its documentation: the first entry the
    /// model id starts with (`rule_for`). An entry with no levels says that those models
    /// take none; a catch-all `any` entry is for the models it says nothing about, which
    /// get `GENERIC`; no entries at all, that the provider has no reasoning setting. The
    /// user's own levels for a model (`AiProfile::levels`) go before all of it.
    pub reasoning: &'static [Levels],
    /// What the levels don't tell by themselves, for the settings page to say beside them;
    /// mostly nothing.
    pub reasoning_note: &'static str,
}

/// The reasoning levels some of a provider's models take (`AiProfile::reasoning`; empty
/// leaves it to the model, and nothing is sent).
#[derive(Clone, Copy, Serialize)]
pub struct Levels {
    /// Model ids starting with this, with or without a vendor before them (`rule_for`);
    /// empty for the rest.
    pub prefix: &'static str,
    #[serde(skip)]
    pub how: Reasoning,
    /// What the user can pick: "off", the provider's own level names, or for a thinking
    /// budget "1k", "4k" and so on, which go by the name of a level (`name_of`). None:
    /// nothing to set for these models.
    pub levels: &'static [&'static str],
    /// The provider says nothing about these models (`any`): `levels` is `GENERIC`, a guess.
    pub guess: bool,
}

/// How a level goes into a request.
#[derive(Clone, Copy, PartialEq)]
pub enum Reasoning {
    /// OpenAI's `reasoning_effort`, "none" for off.
    Effort,
    /// Off as `thinking: { type: "disabled" }`, a level as `reasoning_effort`.
    Thinking,
    /// Off as `enable_thinking: false`; "4k" (or "4000") as `enable_thinking` with
    /// `thinking_budget` 4000, any other level as `reasoning_effort`.
    Budget,
    /// OpenRouter's `reasoning: { effort }`, "none" for off.
    OpenRouter,
    /// Anthropic's thinking and effort (`anthropic_round`).
    Anthropic,
}

const fn lv(prefix: &'static str, how: Reasoning, levels: &'static [&'static str]) -> Levels {
    Levels { prefix, how, levels, guess: false }
}

/// The catch-all for models the provider says nothing about: they are offered `GENERIC`.
/// Models it says can't be set get an entry of their own with no levels, before this.
const fn any(how: Reasoning) -> Levels {
    Levels { prefix: "", how, levels: GENERIC, guess: true }
}

/// A model id as rules are matched against it: hosts differ in case, and in writing a
/// version "5.5" or "5-5".
pub fn plain(id: &str) -> String {
    id.trim().to_lowercase().replace('.', "-")
}

/// Whether `id` comes under `prefix`, both as `plain` has them: it starts with it, and a
/// number the prefix ends in ends there too. Written with dashes, "qwen3.8" would
/// otherwise take "qwen3-8b", and "gpt-5.2" "gpt-5-2025-08-07". ui/levels.js does the same.
fn under(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix)
        .is_some_and(|rest| !prefix.ends_with(|c: char| c.is_ascii_digit()) || !rest.starts_with(|c: char| c.is_ascii_alphanumeric()))
}

/// The rule for `model`: the first it comes under (`under`), as it is or without the
/// vendor that gateways put before it ("openai/gpt-…"). ui/levels.js does the same.
pub fn rule_for(p: &Provider, model: &str) -> Option<&'static Levels> {
    let model = plain(model);
    let bare = model.rsplit('/').next().unwrap_or_default();
    p.reasoning.iter().find(|l| {
        let prefix = plain(l.prefix);
        under(&model, &prefix) || under(bare, &prefix)
    })
}

/// What a level is called: itself, or for a thinking budget the level it comes closest to.
/// ui/levels.js has the same names.
pub fn name_of(level: &str) -> &str {
    match level {
        "1k" => "low",
        "4k" => "medium",
        "16k" => "high",
        _ => level,
    }
}

/// What a model the provider says nothing about is offered.
const GENERIC: &[&str] = &["low", "medium", "high"];

/// How a provider's own web search is turned on: one the model uses when it wants and
/// the provider runs, so that the pet has nothing to do but ask for it.
#[derive(Clone, Copy, PartialEq)]
pub enum Search {
    None,
    /// Anthropic's web search tool.
    Anthropic,
    /// Entries added to `tools`, as a JSON array.
    Tools(&'static str),
    /// JSON merged into the request.
    Body(&'static str),
}

fn has_search<S: serde::Serializer>(search: &Search, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_bool(*search != Search::None)
}

const BASE: Provider = Provider {
    id: "",
    name: "",
    group: "",
    wire: Wire::OpenAi,
    base_url: "",
    model: "",
    models: &[],
    key_url: "",
    needs_key: true,
    search: Search::None,
    reasoning: &[lv("", Effort, OFF_TO_HIGH)],
    reasoning_note: "",
};

use Reasoning::{Anthropic as Claude, Budget, Effort, OpenRouter as Router, Thinking};

/// The sets of levels that come up most. The ones without "off" are for models that always
/// think.
const ALL: &[&str] = &["off", "low", "medium", "high", "xhigh", "max"];
const ON: &[&str] = &["low", "medium", "high", "xhigh", "max"];
const TO_XHIGH: &[&str] = &["low", "medium", "high", "xhigh"];
const TO_HIGH: &[&str] = &["low", "medium", "high"];
const OFF_TO_XHIGH: &[&str] = &["off", "low", "medium", "high", "xhigh"];
const OFF_TO_HIGH: &[&str] = &["off", "low", "medium", "high"];
const THREE: &[&str] = &["low", "high", "max"];
const OFF_THREE: &[&str] = &["off", "low", "high", "max"];
const OFF: &[&str] = &["off"];
const NONE: &[&str] = &[];

/// The models everyone serves, as their makers describe them and OpenRouter lists them
/// (`reasoning.supported_efforts` in its /api/v1/models), for the providers that serve all
/// sorts: `how` the level goes in, the provider's own rules first, and what the rest take.
/// Most specific first within a family.
macro_rules! families {
    ($how:expr, [$($own:expr),* $(,)?], $rest:expr) => {
        families!(@ $how, [$($own),*], [
            lv("claude-opus-5.5", $how, ON),
            lv("claude-opus-latest", $how, ON),
            lv("claude-sonnet-5.5", $how, ON),
            lv("claude-sonnet-latest", $how, ON),
            lv("claude-fable", $how, ON),
            lv("claude-mythos", $how, ON),
            lv("claude-opus-5", $how, ALL),
            lv("claude-sonnet-5", $how, ALL),
            lv("claude-haiku-5", $how, ALL),
            lv("claude-haiku-latest", $how, ALL),
            lv("claude-opus-4.8", $how, ALL),
            lv("claude-opus-4.7", $how, ALL),
            lv("claude-opus-4.6", $how, &["off", "low", "medium", "high", "max"]),
            lv("claude-sonnet-4.6", $how, &["off", "low", "medium", "high", "max"]),
        ], $rest)
    };
    // With Claude's own (`[$($claude),*]`) in place of the ones above.
    (@ $how:expr, [$($own:expr),* $(,)?], [$($claude:expr),* $(,)?], $rest:expr) => {
        &[
            $($own,)*
            $($claude,)*
            // GPT
            lv("gpt-6.3", $how, ON),
            lv("gpt-6.2", $how, ON),
            lv("gpt-6.1-sol", $how, ON),
            lv("gpt-6.1-terra-pro", $how, ON),
            lv("gpt-6-astra", $how, ON),
            lv("gpt-astra-latest", $how, ON),
            lv("gpt-sol-latest", $how, ON),
            lv("gpt-6", $how, ALL),
            lv("gpt-terra-latest", $how, ALL),
            lv("gpt-luna-latest", $how, ALL),
            lv("gpt-5.6", $how, ALL),
            lv("gpt-5.5-pro", $how, &["medium", "high", "xhigh"]),
            lv("gpt-5.4-pro", $how, &["medium", "high", "xhigh"]),
            lv("gpt-5.2-pro", $how, &["medium", "high", "xhigh"]),
            lv("gpt-5.2-codex", $how, TO_XHIGH),
            lv("gpt-5.1-codex-max", $how, TO_XHIGH),
            lv("gpt-5.2-chat", $how, NONE),
            lv("gpt-5.5", $how, OFF_TO_XHIGH),
            lv("gpt-5.4", $how, OFF_TO_XHIGH),
            lv("gpt-5.3", $how, OFF_TO_XHIGH),
            lv("gpt-5.2", $how, OFF_TO_XHIGH),
            lv("gpt-mini-latest", $how, OFF_TO_XHIGH),
            lv("gpt-5.1-codex", $how, TO_HIGH),
            lv("gpt-5.1", $how, OFF_TO_HIGH),
            lv("gpt-5", $how, &["minimal", "low", "medium", "high"]),
            lv("gpt-oss", $how, TO_HIGH),
            // Before "gpt-4", which "gpt-4o" doesn't come under (`under`).
            lv("gpt-4o", $how, NONE),
            lv("gpt-4", $how, NONE),
            lv("gpt-audio", $how, NONE),
            lv("gpt-chat", $how, NONE),
            // Gemini
            lv("gemini-4-hydrogen", $how, TO_XHIGH),
            lv("gemini-4-neon", $how, TO_XHIGH),
            lv("gemini-hydrogen-latest", $how, TO_XHIGH),
            lv("gemini-neon-latest", $how, TO_XHIGH),
            lv("gemini-flash-latest", $how, TO_XHIGH),
            lv("gemini-4", $how, TO_HIGH),
            lv("gemini-carbon-latest", $how, TO_HIGH),
            lv("gemini-pro-latest", $how, TO_HIGH),
            lv("gemini-3.8", $how, TO_HIGH),
            lv("gemini-3.7", $how, TO_HIGH),
            lv("gemini-3.6", $how, &["minimal", "low", "medium", "high"]),
            lv("gemini-3.5", $how, &["minimal", "low", "medium", "high"]),
            lv("gemini-3.1-pro", $how, TO_HIGH),
            lv("gemini-3.1-flash", $how, &["off", "minimal", "low", "medium", "high"]),
            lv("gemini-3-flash", $how, &["off", "minimal", "low", "medium", "high"]),
            // Grok
            lv("grok-4.7", $how, TO_XHIGH),
            lv("grok-4.6", $how, TO_XHIGH),
            lv("grok-latest", $how, TO_XHIGH),
            lv("grok-4.5", $how, TO_HIGH),
            lv("grok-4.3", $how, OFF_TO_HIGH),
            // DeepSeek
            lv("deepseek-v4", $how, OFF_THREE),
            lv("deepseek-flash", $how, OFF_THREE),
            lv("deepseek-pro", $how, OFF_THREE),
            lv("deepseek-r1", $how, NONE),
            // Kimi
            lv("kimi-k3", $how, OFF_THREE),
            lv("kimi-latest", $how, OFF_THREE),
            lv("kimi-pro-latest", $how, OFF_THREE),
            lv("kimi-k2.7", $how, NONE),
            lv("kimi-k2.6", $how, OFF),
            lv("kimi-k2.5", $how, OFF),
            // GLM
            lv("glm-5.4", $how, THREE),
            lv("glm-5.3", $how, THREE),
            lv("glm-latest", $how, THREE),
            lv("glm-flash-latest", $how, THREE),
            lv("glm-5.2", $how, &["off", "high", "max"]),
            lv("glm-5", $how, OFF),
            // Before "glm-4", which "glm-4v" doesn't come under (`under`).
            lv("glm-4v", $how, OFF),
            lv("glm-4", $how, OFF),
            // Qwen
            lv("qwen4", $how, &["off", "low", "high", "xhigh"]),
            lv("qwen3.8-2.4t", $how, &["low", "medium", "xhigh"]),
            lv("qwen3.8-27b", $how, &["off", "low", "medium", "xhigh"]),
            lv("qwen3.8-max", $how, &["off", "low", "medium", "xhigh"]),
            lv("qwen3.7-max", $how, OFF),
            lv("qwen3.7-plus", $how, OFF),
            // The rest
            lv("minimax-m4", $how, ON),
            lv("minimax-m3.1", $how, ON),
            lv("minimax-m3", $how, OFF),
            lv("minimax-m2", $how, NONE),
            lv("muse-ember", $how, &["minimal", "low", "medium", "high", "xhigh", "max"]),
            lv("muse-wonder", $how, &["minimal", "low", "medium", "high", "xhigh", "max"]),
            lv("muse-spark-1.3", $how, &["minimal", "low", "medium", "high", "xhigh", "max"]),
            lv("muse-spark-1", $how, &["minimal", "low", "medium", "high", "xhigh"]),
            lv("muse-spark", $how, TO_XHIGH),
            lv("muse-glimmer", $how, TO_XHIGH),
            lv("mistral-large-4", $how, TO_HIGH),
            lv("mistral-medium", $how, &["off", "high"]),
            lv("mistral-small-2603", $how, &["off", "high"]),
            lv("mistral-small-latest", $how, &["off", "high"]),
            lv("doubao-seed", $how, OFF_TO_HIGH),
            lv("seed-2.0", $how, OFF_TO_HIGH),
            lv("step-5-preview", $how, TO_HIGH),
            lv("step-5", $how, ON),
            lv("step-3.7", $how, TO_HIGH),
            lv("ernie-5.5-flash", $how, OFF_TO_HIGH),
            lv("ernie-light-dt", $how, OFF_THREE),
            lv("hy4-flash", $how, OFF),
            lv("hy4", $how, &["off", "low", "high"]),
            $rest,
        ]
    };
}

/// Claude's models as Anthropic's own API takes them, which is more than others pass on
/// (`families`): for Anthropic, and before the rest for the ones that speak its API.
/// Most specific first: "claude-opus-5" would take Opus 5.5 too.
const CLAUDE_API: &[Levels] = &[
    lv("claude-opus-5-5", Claude, ON),
    lv("claude-fable-5", Claude, ON),
    lv("claude-mythos-5", Claude, ON),
    lv("claude-opus-5", Claude, ALL),
    lv("claude-sonnet-5", Claude, ALL),
    lv("claude-haiku-5", Claude, ALL),
    lv("claude-opus-4-8", Claude, ALL),
    lv("claude-opus-4-7", Claude, ALL),
    lv("claude-opus-4-6", Claude, &["off", "low", "medium", "high", "max"]),
    lv("claude-sonnet-4-6", Claude, &["off", "low", "medium", "high", "max"]),
    lv("claude-opus-4-5", Claude, &["off", "low", "medium", "high"]),
    // Older ones (Haiku 4.5, Sonnet 4.5 and before) take no effort.
    lv("claude-opus-4", Claude, &[]),
    lv("claude-sonnet-4", Claude, &[]),
    lv("claude-haiku-4", Claude, &[]),
    lv("claude-3", Claude, &[]),
    lv("claude-2", Claude, &[]),
    lv("claude-instant", Claude, &[]),
];
const ANTHROPIC: [Levels; CLAUDE_API.len() + 1] = join(CLAUDE_API, &[any(Claude)]);
/// For what speaks Anthropic's API elsewhere: the rest of `families`, with of its Claude
/// models only the names Anthropic's own API doesn't have.
const ANTHROPIC_LIKE_REST: &[Levels] = families!(
    @ Claude,
    [],
    [
        lv("claude-opus-latest", Claude, ON),
        lv("claude-sonnet-latest", Claude, ON),
        lv("claude-fable", Claude, ON),
        lv("claude-mythos", Claude, ON),
        lv("claude-haiku-latest", Claude, ALL),
    ],
    lv("", Claude, ALL)
);
const ANTHROPIC_LIKE: [Levels; CLAUDE_API.len() + ANTHROPIC_LIKE_REST.len()] = join(CLAUDE_API, ANTHROPIC_LIKE_REST);

/// `a`, then `b`: a list of rules made of two, `N` long.
const fn join<const N: usize>(a: &[Levels], b: &[Levels]) -> [Levels; N] {
    assert!(a.len() + b.len() == N);
    let mut out = [lv("", Effort, NONE); N];
    let mut i = 0;
    while i < N {
        out[i] = if i < a.len() { a[i] } else { b[i - a.len()] };
        i += 1;
    }
    out
}

pub const PROVIDERS: &[Provider] = &[
    Provider {
        id: "anthropic",
        name: "Anthropic Claude",
        group: "国际",
        wire: Wire::Anthropic,
        base_url: "https://api.anthropic.com",
        model: "claude-opus-5-5",
        models: &["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"],
        key_url: "https://platform.claude.com/settings/keys",
        search: Search::Anthropic,
        reasoning: &ANTHROPIC,
        ..BASE
    },
    Provider {
        id: "openai",
        name: "OpenAI",
        group: "国际",
        base_url: "https://api.openai.com/v1",
        model: "gpt-6.1-terra",
        models: &["gpt-6.1-terra", "gpt-6-luna", "gpt-6.1-sol"],
        key_url: "https://platform.openai.com/api-keys",
        reasoning: families!(Effort, [], any(Effort)),
        ..BASE
    },
    Provider {
        id: "gemini",
        name: "Google Gemini",
        group: "国际",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        model: "gemini-4-hydrogen",
        models: &["gemini-4-hydrogen", "gemini-3.8-flash", "gemini-3.5-flash-lite"],
        key_url: "https://aistudio.google.com/apikey",
        reasoning: &[
            lv("gemini-4-hydrogen", Effort, TO_XHIGH),
            lv("gemini-4-neon", Effort, TO_XHIGH),
            lv("gemini-4", Effort, TO_HIGH),
            lv("gemini-3.8", Effort, TO_HIGH),
            lv("gemini-3.7", Effort, TO_HIGH),
            lv("gemini-3.1-pro", Effort, TO_HIGH),
            lv("gemini-3-pro", Effort, &["low", "high"]),
            lv("gemini-3", Effort, &["minimal", "low", "medium", "high"]),
            lv("gemini-2.5-flash", Effort, OFF_TO_HIGH),
            lv("", Effort, TO_HIGH),
        ],
        ..BASE
    },
    Provider {
        id: "xai",
        name: "xAI Grok",
        group: "国际",
        base_url: "https://api.x.ai/v1",
        key_url: "https://console.x.ai",
        reasoning: &[
            lv("grok-4.7", Effort, TO_XHIGH),
            lv("grok-4.6", Effort, TO_XHIGH),
            lv("grok-4.3", Effort, OFF_TO_HIGH),
            // How many agents work on it, for this one.
            lv("grok-4.20-multi-agent", Effort, TO_XHIGH),
            lv("grok-4.20", Effort, NONE),
            lv("", Effort, TO_HIGH),
        ],
        ..BASE
    },
    Provider {
        id: "mistral",
        name: "Mistral",
        group: "国际",
        base_url: "https://api.mistral.ai/v1",
        model: "mistral-small-latest",
        models: &["mistral-small-latest", "mistral-medium-latest"],
        key_url: "https://console.mistral.ai/api-keys",
        reasoning: &[
            lv("mistral-large-4", Effort, &["low", "medium", "high"]),
            lv("mistral-small", Effort, &["off", "high"]),
            lv("mistral-medium", Effort, &["off", "high"]),
            lv("zai-glm-5-3", Effort, &["low", "high", "max"]),
            any(Effort),
        ],
        reasoning_note: "Small 和 Medium 选 off 时也会想一点点",
        ..BASE
    },
    Provider {
        id: "groq",
        name: "Groq",
        group: "国际",
        base_url: "https://api.groq.com/openai/v1",
        key_url: "https://console.groq.com/keys",
        reasoning: &[
            lv("openai/gpt-oss", Effort, &["low", "medium", "high"]),
            lv("qwen/qwen3.8", Effort, &["off", "low", "medium", "high"]),
            lv("qwen/", Effort, &["off"]),
            lv("meta-models/muse-spark", Effort, &["low", "medium", "high", "xhigh"]),
            // Groq says the rest don't take it.
            lv("", Effort, &[]),
        ],
        ..BASE
    },
    Provider {
        id: "openrouter",
        name: "OpenRouter",
        group: "国际",
        base_url: "https://openrouter.ai/api/v1",
        model: "openrouter/auto",
        models: &["openrouter/auto"],
        key_url: "https://openrouter.ai/keys",
        search: Search::Tools(r#"[{"type":"openrouter:web_search","parameters":{"max_uses":3}}]"#),
        reasoning: families!(
            Router,
            [
                // Where its list differs from the makers' own.
                lv("deepseek/deepseek-v4-flash-", Router, OFF_THREE),
                lv("deepseek/deepseek-v4-pro-", Router, OFF_THREE),
                lv("deepseek/deepseek-v4-flash", Router, &["off", "high", "xhigh"]),
                lv("deepseek/deepseek-v4-pro", Router, &["off", "high", "xhigh"]),
                lv("z-ai/glm-5.2", Router, &["off", "high", "xhigh"]),
                lv("qwen/qwen3.8-max", Router, &["minimal", "low", "medium", "high", "xhigh"]),
                lv("mistralai/mistral-large-4", Router, &["off", "high"]),
                lv("x-ai/grok-4.20-multi-agent", Router, TO_XHIGH),
            ],
            lv("", Router, &["off", "minimal", "low", "medium", "high", "xhigh", "max"])
        ),
        ..BASE
    },
    Provider {
        id: "deepseek",
        name: "DeepSeek 深度求索",
        group: "国内",
        base_url: "https://api.deepseek.com",
        model: "deepseek-flash",
        models: &["deepseek-flash", "deepseek-v4-pro"],
        key_url: "https://platform.deepseek.com/api_keys",
        // Reading links the user sends comes along; with thinking on, the search goes
        // deeper and opens pages itself.
        search: Search::Tools(r#"[{"type":"deepseek_web_search"},{"type":"deepseek_read_url"}]"#),
        reasoning: &[lv("", Thinking, OFF_THREE)],
        reasoning_note: "关掉思考时，看屏幕不能和它自带的搜索同时用",
        ..BASE
    },
    Provider {
        id: "moonshot",
        name: "月之暗面 Kimi",
        group: "国内",
        base_url: "https://api.moonshot.cn/v1",
        model: "kimi-k3.1-pro",
        models: &["kimi-k3.1-pro", "kimi-k3"],
        key_url: "https://platform.moonshot.cn/console/api-keys",
        reasoning: &[
            lv("kimi-k3", Thinking, THREE),
            lv("kimi-k2.7", Thinking, NONE),
            lv("kimi-k2.6", Thinking, OFF),
            // The older Moonshot models don't think.
            lv("moonshot-v1", Thinking, NONE),
            any(Thinking),
        ],
        ..BASE
    },
    Provider {
        id: "zhipu",
        name: "智谱 GLM",
        group: "国内",
        base_url: "https://open.bigmodel.cn/api/paas/v4",
        model: "glm-5.3-flash",
        models: &["glm-5.3-flash", "glm-5.3-flashx", "glm-4.6v-flash"],
        key_url: "https://open.bigmodel.cn/usercenter/apikeys",
        // search_result only adds what was found to the response, by which it shows.
        search: Search::Tools(r#"[{"type":"web_search","web_search":{"enable":true,"search_engine":"search_std","search_result":true}}]"#),
        reasoning: &[
            lv("glm-5.4", Thinking, THREE),
            lv("glm-5.3", Thinking, THREE),
            lv("glm-5.2", Thinking, &["off", "high", "max"]),
            lv("", Thinking, OFF),
        ],
        ..BASE
    },
    Provider {
        id: "qwen",
        name: "阿里云百炼 · 通义千问",
        group: "国内",
        base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1",
        model: "qwen3.8-flash",
        models: &["qwen3.8-flash", "qwen3.7-plus", "qwen4-max"],
        key_url: "https://bailian.console.aliyun.com/?tab=model#/api-key",
        // include_tool_usage only adds to the usage whether it searched.
        search: Search::Body(r#"{"enable_search":true,"include_tool_usage":true}"#),
        reasoning: &[
            lv("qwen4", Budget, &["off", "low", "high", "xhigh"]),
            lv("qwen3.8-2.4t", Budget, &["low", "medium", "xhigh"]),
            lv("qwen3.8", Budget, &["off", "low", "medium", "xhigh"]),
            lv("qwen3.6-flash", Budget, &["off", "low", "medium", "xhigh"]),
            // Moonshot's own, resold: always at its deepest.
            lv("kimi/", Budget, NONE),
            lv("kimi-k3.1", Budget, &["off", "low", "medium", "high", "max"]),
            lv("kimi-k3", Budget, OFF_THREE),
            lv("kimi-k2.7", Budget, NONE),
            lv("deepseek-v4.1", Budget, OFF_THREE),
            lv("deepseek-v4-flash-0731", Budget, OFF_THREE),
            lv("deepseek-v4-pro-0813", Budget, OFF_THREE),
            lv("deepseek-v4", Budget, &["off", "high", "max"]),
            lv("glm-5.4", Budget, THREE),
            lv("glm-5.3", Budget, THREE),
            lv("glm-5", Budget, &["off", "high", "max"]),
            lv("minimax-m4", Budget, ON),
            lv("minimax-m3.1", Budget, ON),
            lv("minimax-m2", Budget, NONE),
            lv("", Budget, &["off", "1k", "4k", "16k"]),
        ],
        ..BASE
    },
    Provider {
        id: "doubao",
        name: "火山方舟 · 豆包",
        group: "国内",
        base_url: "https://ark.cn-beijing.volces.com/api/v3",
        key_url: "https://console.volcengine.com/ark/region:ark+cn-beijing/apiKey",
        reasoning: &[
            lv("doubao-seed", Thinking, OFF_TO_HIGH),
            lv("deepseek-v4", Thinking, OFF_THREE),
            lv("glm-5-4", Thinking, THREE),
            lv("glm-5-3", Thinking, THREE),
            lv("glm-5-2", Thinking, &["off", "high", "max"]),
            lv("kimi-k3", Thinking, THREE),
            lv("", Thinking, OFF),
        ],
        ..BASE
    },
    Provider {
        id: "siliconflow",
        name: "硅基流动",
        group: "国内",
        base_url: "https://api.siliconflow.cn/v1",
        key_url: "https://cloud.siliconflow.cn/account/ak",
        reasoning: &[
            lv("pro/deepseek-ai/deepseek-v4", Budget, &["off", "high", "max"]),
            lv("deepseek-ai/deepseek-v4", Budget, &["off", "high", "max"]),
            lv("pro/zai-org/glm-5.2", Budget, &["off", "high", "max"]),
            lv("", Budget, &["off", "1k", "4k", "16k"]),
        ],
        ..BASE
    },
    Provider {
        id: "minimax",
        name: "MiniMax",
        group: "国内",
        base_url: "https://api.minimaxi.com/v1",
        key_url: "https://platform.minimaxi.com/user-center/basic-information/interface-key",
        reasoning: &[
            lv("minimax-m4", Effort, ON),
            lv("minimax-m3.1-flash", Effort, ON),
            lv("minimax-m3", Thinking, OFF),
            lv("minimax-m2", Effort, NONE),
            lv("deepseek-flash", Effort, OFF_THREE),
            // The older abab models don't think.
            lv("abab", Effort, NONE),
            any(Effort),
        ],
        ..BASE
    },
    Provider {
        id: "hunyuan",
        name: "腾讯混元",
        group: "国内",
        base_url: "https://api.hunyuan.cloud.tencent.com/v1",
        key_url: "https://console.cloud.tencent.com/hunyuan/api-key",
        reasoning: &[],
        ..BASE
    },
    Provider {
        id: "qianfan",
        name: "百度千帆",
        group: "国内",
        base_url: "https://qianfan.baidubce.com/v2",
        key_url: "https://console.bce.baidu.com/iam/#/iam/apikey/list",
        reasoning: &[
            lv("deepseek-v4", Thinking, &["off", "high", "max"]),
            lv("ernie-light-dt", Thinking, OFF_THREE),
            lv("ernie-5.5-flash", Thinking, OFF_TO_HIGH),
            lv("glm-5.3", Thinking, NONE),
            lv("", Thinking, OFF),
        ],
        ..BASE
    },
    Provider {
        id: "stepfun",
        name: "阶跃星辰",
        group: "国内",
        base_url: "https://api.stepfun.com/v1",
        key_url: "https://platform.stepfun.com/interface-key",
        reasoning: &[
            lv("step-5-preview", Effort, TO_HIGH),
            lv("step-5", Effort, ON),
            lv("step-3.5", Effort, &["low", "high"]),
            lv("", Effort, TO_HIGH),
        ],
        ..BASE
    },
    Provider {
        id: "ollama",
        name: "Ollama",
        group: "本地",
        base_url: "http://localhost:11434/v1",
        needs_key: false,
        reasoning_note: "模型不认的档位按它的默认来",
        ..BASE
    },
    Provider { id: "lmstudio", name: "LM Studio", group: "本地", base_url: "http://localhost:1234/v1", needs_key: false, ..BASE },
    Provider {
        id: "custom",
        name: "自定义（OpenAI 兼容）",
        group: "自定义",
        needs_key: false,
        reasoning: families!(Effort, [], lv("", Effort, OFF_TO_HIGH)),
        ..BASE
    },
    Provider {
        id: "custom-anthropic",
        name: "自定义（Anthropic 兼容）",
        group: "自定义",
        wire: Wire::Anthropic,
        needs_key: false,
        reasoning: &ANTHROPIC_LIKE,
        reasoning_note: "兼容服务不一定认",
        ..BASE
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_nobody_describes_get_the_common_levels() {
        let p = |id: &str| PROVIDERS.iter().find(|p| p.id == id).unwrap();
        let levels = |id: &str, model: &str| rule_for(p(id), model).map_or(NONE, |l| l.levels);
        assert_eq!(levels("mistral", "mistral-small-2"), ["off", "high"]);
        assert_eq!(levels("mistral", "codestral-9"), GENERIC);
        // Named with nothing to set, or a provider without the setting: none.
        assert_eq!(levels("moonshot", "kimi-k2.7-code"), NONE);
        assert_eq!(levels("hunyuan", "hunyuan-t2"), NONE);
        // Ones it says take none aren't guessed at: a level picked for another model
        // isn't sent to them.
        assert_eq!(levels("anthropic", "claude-haiku-4-5"), NONE);
        assert_eq!(levels("anthropic", "claude-sonnet-4-5-20250929"), NONE);
        assert_eq!(levels("anthropic", "claude-opus-5-5"), ON);
        assert_eq!(levels("anthropic", "claude-zeta-7"), GENERIC);
        assert_eq!(levels("groq", "llama-4-scout"), NONE);
    }

    #[test]
    fn a_model_has_its_levels_wherever_it_is_served() {
        let p = |id: &str| PROVIDERS.iter().find(|p| p.id == id).unwrap();
        let levels = |id: &str, model: &str| rule_for(p(id), model).map_or(NONE, |l| l.levels);
        for (id, model) in [
            ("deepseek", "deepseek-flash"),
            ("openrouter", "deepseek/deepseek-v4.1-flash"),
            ("openrouter", "~deepseek/deepseek-flash-latest"),
            ("custom", "deepseek/deepseek-v4.1-flash-1017-free"),
            ("custom", "DeepSeek-V4-1-Flash"),
        ] {
            assert_eq!(levels(id, model), OFF_THREE, "{id} {model}");
        }
        for (id, model) in [("openai", "gpt-6.1-terra"), ("openrouter", "openai/gpt-6.1-terra:batch"), ("custom", "gpt-6-1-terra")] {
            assert_eq!(levels(id, model), ALL, "{id} {model}");
        }
        assert_eq!(levels("openai", "gpt-6.1-sol"), ON);
        assert_eq!(levels("openrouter", "anthropic/claude-opus-5.5"), ON);
        assert_eq!(levels("custom-anthropic", "claude-opus-5"), ALL);
        // What speaks Anthropic's API goes by Anthropic's own table first.
        assert_eq!(levels("custom-anthropic", "claude-sonnet-5.5"), ALL);
        assert_eq!(levels("custom-anthropic", "claude-haiku-4-5"), NONE);
        assert_eq!(levels("custom-anthropic", "claude-sonnet-latest"), ON);
        // A provider's own rule goes before what the model takes elsewhere.
        assert_eq!(levels("openrouter", "deepseek/deepseek-v4-pro"), ["off", "high", "xhigh"]);
    }

    #[test]
    fn a_number_ends_where_the_rule_says() {
        let p = |id: &str| PROVIDERS.iter().find(|p| p.id == id).unwrap();
        let levels = |id: &str, model: &str| rule_for(p(id), model).map_or(NONE, |l| l.levels);
        // Not Qwen 3.8, nor GPT-5.2: the budgets every other model there takes, and GPT-5's.
        assert_eq!(levels("qwen", "qwen3-8b"), ["off", "1k", "4k", "16k"]);
        assert_eq!(levels("qwen", "qwen3.8-flash"), ["off", "low", "medium", "xhigh"]);
        assert_eq!(levels("openai", "gpt-5-2025-08-07"), ["minimal", "low", "medium", "high"]);
        assert_eq!(levels("openai", "gpt-5.2-2026-01-15"), OFF_TO_XHIGH);
        assert_eq!(levels("openai", "gpt-4o-mini"), NONE);
        assert_eq!(levels("openai", "gpt-4.1"), NONE);
        assert_eq!(levels("custom", "glm-4v-plus"), OFF);
    }

    /// A rule after one that takes everything it would is never reached: one with a vendor
    /// as well, by one without it, which takes the model's name without its vendor.
    #[test]
    fn no_rule_hides_another() {
        for p in PROVIDERS {
            for (i, rule) in p.reasoning.iter().enumerate() {
                let prefix = plain(rule.prefix);
                let bare = prefix.rsplit('/').next().unwrap_or_default();
                let bare = if bare == prefix || bare.is_empty() { None } else { Some(bare) };
                let before = p.reasoning[..i].iter().find(|l| {
                    let l = plain(l.prefix);
                    under(&prefix, &l) || bare.is_some_and(|b| under(b, &l))
                });
                assert!(before.is_none(), "{}: {:?} never reached, after {:?}", p.id, rule.prefix, before.map(|l| l.prefix));
            }
        }
    }

    /// The settings page puts a model's levels on a slider, so they go from least to most,
    /// each under a name of its own.
    #[test]
    fn levels_go_up() {
        const ORDER: &[&str] = &["off", "minimal", "low", "medium", "high", "xhigh", "max"];
        for p in PROVIDERS {
            for rule in p.reasoning {
                let at: Vec<_> = rule.levels.iter().map(|l| ORDER.iter().position(|o| *o == name_of(l))).collect();
                assert!(at.iter().all(Option::is_some) && at.is_sorted_by(|a, b| a < b), "{}: {:?}", p.id, rule.levels);
            }
        }
    }
}
