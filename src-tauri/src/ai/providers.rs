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
    /// The reasoning levels its models take, from its documentation: the first entry
    /// whose prefix the model id starts with. An entry with no levels says that those
    /// models take none; a catch-all `any` entry is for the models it says nothing about,
    /// which get `GENERIC`; no entries at all, that the provider has no reasoning setting.
    pub reasoning: &'static [Levels],
    /// What the settings page says under the reasoning setting, beside the levels.
    pub reasoning_note: &'static str,
}

/// The reasoning levels some of a provider's models take (`AiProfile::reasoning`; empty
/// leaves it to the model, and nothing is sent).
#[derive(Serialize)]
pub struct Levels {
    /// Model ids starting with this, ignoring case; empty for the rest.
    pub prefix: &'static str,
    #[serde(skip)]
    pub how: Reasoning,
    /// What the user can pick: "off", the provider's own level names, or for a thinking
    /// budget "1k", "4k" and so on (the page names them all in words). None: nothing to
    /// set for these models.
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
    /// Off as `enable_thinking: false`; "4k" as `enable_thinking` with `thinking_budget`
    /// 4000, any other level as `reasoning_effort`.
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

pub fn rule_for(p: &Provider, model: &str) -> Option<&'static Levels> {
    let model = model.to_ascii_lowercase();
    p.reasoning.iter().find(|l| model.starts_with(&l.prefix.to_ascii_lowercase()))
}

/// What a model the provider says nothing about is offered (the settings page has it too).
const GENERIC: &[&str] = &["low", "medium", "high"];

/// How a level goes in for `model` and which ones the user may pick: the provider's,
/// or `GENERIC` for a model only its catch-all `any` entry covers.
pub fn offered(p: &Provider, model: &str) -> Option<(Reasoning, &'static [&'static str])> {
    rule_for(p, model).filter(|l| !l.levels.is_empty()).map(|l| (l.how, l.levels))
}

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
    reasoning: &[lv("", Effort, &["off", "low", "medium", "high"])],
    reasoning_note: "按 OpenAI 标准的 reasoning_effort 发，模型不认就没有效果。",
};

use Reasoning::{Anthropic as Claude, Budget, Effort, OpenRouter as Router, Thinking};

/// Claude's levels, by model.
const CLAUDE_ALL: &[&str] = &["off", "low", "medium", "high", "xhigh", "max"];
const CLAUDE_ON: &[&str] = &["low", "medium", "high", "xhigh", "max"];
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
        // Most specific first: "claude-opus-5" would take Opus 5.5 too.
        reasoning: &[
            lv("claude-opus-5-5", Claude, CLAUDE_ON),
            lv("claude-fable-5", Claude, CLAUDE_ON),
            lv("claude-mythos-5", Claude, CLAUDE_ON),
            lv("claude-opus-5", Claude, CLAUDE_ALL),
            lv("claude-sonnet-5", Claude, CLAUDE_ALL),
            lv("claude-haiku-5", Claude, CLAUDE_ALL),
            lv("claude-opus-4-8", Claude, CLAUDE_ALL),
            lv("claude-opus-4-7", Claude, CLAUDE_ALL),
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
            any(Claude),
        ],
        reasoning_note: "Claude Opus 5.5 和 Fable 关不掉思考；Haiku 4.5 这类旧模型不能调。",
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
        reasoning: &[
            lv("gpt-6.1-sol", Effort, &["low", "medium", "high", "xhigh", "max"]),
            lv("gpt-6.2-", Effort, &["minimal", "low", "medium", "high", "xhigh", "max"]),
            lv("gpt-6-astra", Effort, &["minimal", "low", "medium", "high", "xhigh", "max"]),
            lv("", Effort, &["off", "minimal", "low", "medium", "high", "xhigh", "max"]),
        ],
        reasoning_note: "不是每个模型都有全部档位，选了它不认的会报错。",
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
            lv("gemini-4-hydrogen", Effort, &["low", "medium", "high", "xhigh"]),
            lv("gemini-4-neon", Effort, &["low", "medium", "high", "xhigh"]),
            lv("gemini-4", Effort, &["low", "medium", "high"]),
            lv("gemini-3", Effort, &["minimal", "low", "medium", "high"]),
            lv("gemini-2.5-flash", Effort, &["off", "low", "medium", "high"]),
            lv("", Effort, &["low", "medium", "high"]),
        ],
        reasoning_note: "Gemini 3、4 和 2.5 Pro 关不掉思考，想快就选最低一档。",
        ..BASE
    },
    Provider {
        id: "xai",
        name: "xAI Grok",
        group: "国际",
        base_url: "https://api.x.ai/v1",
        key_url: "https://console.x.ai",
        reasoning: &[
            lv("grok-4.7", Effort, &["low", "medium", "high", "xhigh"]),
            lv("grok-4.6", Effort, &["low", "medium", "high", "xhigh"]),
            lv("grok-4.3", Effort, &["off", "low", "medium", "high"]),
            lv("", Effort, &["low", "medium", "high"]),
        ],
        reasoning_note: "Grok 4.5 以后关不掉思考。",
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
        reasoning_note: "Small 和 Medium 选「关」时只想一点点；Large 4 关不掉思考。",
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
        reasoning_note: "只有 GPT-OSS、Qwen 等少数模型能调。",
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
        reasoning: &[lv("", Router, &["off", "minimal", "low", "medium", "high", "xhigh"])],
        reasoning_note: "用 OpenRouter 统一的 reasoning 参数转给各家模型；必须思考的模型选「关」会报错。",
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
        reasoning: &[lv("", Thinking, &["off", "low", "high", "max"])],
        reasoning_note: "关掉思考时，DeepSeek 不让看屏幕和它自带的搜索同时用；Exa 搜索没有这个限制。",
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
            lv("kimi-k3", Thinking, &["low", "high", "max"]),
            lv("kimi-k2.6", Thinking, &["off"]),
            // The older Moonshot models don't think.
            lv("moonshot-v1", Thinking, &[]),
            any(Thinking),
        ],
        reasoning_note: "Kimi K3 系列一直在思考，只能调深浅；K2.6 只能关掉。",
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
        reasoning: &[lv("glm-5.3", Thinking, &[]), lv("", Thinking, &["off"])],
        reasoning_note: "智谱只能关掉思考，不分档位；GLM-5.3 系列关不掉。",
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
            lv("qwen3.7-plus", Budget, &["1k", "4k", "16k"]),
            lv("qwen3.8-2.4t", Budget, &["1k", "4k", "16k"]),
            lv("", Budget, &["off", "1k", "4k", "16k"]),
        ],
        reasoning_note: "低、中、高最多想约 1k、4k、16k token。",
        ..BASE
    },
    Provider {
        id: "doubao",
        name: "火山方舟 · 豆包",
        group: "国内",
        base_url: "https://ark.cn-beijing.volces.com/api/v3",
        key_url: "https://console.volcengine.com/ark/region:ark+cn-beijing/apiKey",
        reasoning: &[
            lv("doubao-seed", Thinking, &["off", "low", "medium", "high"]),
            lv("deepseek-v4", Thinking, &["off", "low", "high", "max"]),
            lv("glm-5-3", Thinking, &["low", "high", "max"]),
            lv("glm-5-2", Thinking, &["off", "high", "max"]),
            lv("kimi-k3", Thinking, &["low", "high", "max"]),
            lv("", Thinking, &["off"]),
        ],
        reasoning_note: "档位按方舟上各模型的说明分。",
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
        reasoning_note: "低、中、高最多想约 1k、4k、16k token；能不能关看模型。",
        ..BASE
    },
    Provider {
        id: "minimax",
        name: "MiniMax",
        group: "国内",
        base_url: "https://api.minimaxi.com/v1",
        key_url: "https://platform.minimaxi.com/user-center/basic-information/interface-key",
        reasoning: &[
            lv("minimax-m3.1-flash", Effort, &["low", "medium", "high", "xhigh", "max"]),
            lv("minimax-m3", Thinking, &["off"]),
            // The older abab models don't think.
            lv("abab", Effort, &[]),
            any(Effort),
        ],
        reasoning_note: "MiniMax-M3.1-Flash 关不掉思考；MiniMax-M3 只能关掉。",
        ..BASE
    },
    Provider {
        id: "hunyuan",
        name: "腾讯混元",
        group: "国内",
        base_url: "https://api.hunyuan.cloud.tencent.com/v1",
        key_url: "https://console.cloud.tencent.com/hunyuan/api-key",
        reasoning: &[],
        reasoning_note: "混元的接口没有能调的推理开关。",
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
            lv("ernie-light-dt", Thinking, &["low", "high", "max"]),
            lv("glm-5.3", Thinking, &[]),
            lv("ernie-5.5-flash", Thinking, &[]),
            lv("", Thinking, &["off"]),
        ],
        reasoning_note: "千帆按模型分：大多只能关掉思考，GLM-5.3 这类关不掉。",
        ..BASE
    },
    Provider {
        id: "stepfun",
        name: "阶跃星辰",
        group: "国内",
        base_url: "https://api.stepfun.com/v1",
        key_url: "https://platform.stepfun.com/interface-key",
        reasoning: &[lv("", Effort, &["low", "medium", "high"])],
        reasoning_note: "阶跃的推理模型关不掉思考。",
        ..BASE
    },
    Provider {
        id: "ollama",
        name: "Ollama",
        group: "本地",
        base_url: "http://localhost:11434/v1",
        needs_key: false,
        reasoning_note: "关不掉思考的模型选「关」时用它最低的一档；它不支持的档位按模型默认。",
        ..BASE
    },
    Provider { id: "lmstudio", name: "LM Studio", group: "本地", base_url: "http://localhost:1234/v1", needs_key: false, ..BASE },
    Provider { id: "custom", name: "自定义（OpenAI 兼容）", group: "自定义", needs_key: false, ..BASE },
    Provider {
        id: "custom-anthropic",
        name: "自定义（Anthropic 兼容）",
        group: "自定义",
        wire: Wire::Anthropic,
        needs_key: false,
        reasoning: &[lv("", Claude, CLAUDE_ALL)],
        reasoning_note: "按 Anthropic 的 thinking 和 effort 发，兼容服务不一定认。",
        ..BASE
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_nobody_describes_get_the_common_levels() {
        let p = |id: &str| PROVIDERS.iter().find(|p| p.id == id).unwrap();
        let levels = |id: &str, model: &str| offered(p(id), model).map(|(_, l)| l);
        assert_eq!(levels("mistral", "mistral-small-2"), Some(&["off", "high"][..]));
        assert_eq!(levels("mistral", "codestral-9"), Some(GENERIC));
        // Named with nothing to set, or a provider without the setting: none.
        assert_eq!(levels("zhipu", "glm-5.3-air"), None);
        assert_eq!(levels("hunyuan", "hunyuan-t2"), None);
        // Ones it says take none aren't guessed at: a level picked for another model
        // isn't sent to them.
        assert_eq!(levels("anthropic", "claude-haiku-4-5"), None);
        assert_eq!(levels("anthropic", "claude-sonnet-4-5-20250929"), None);
        assert_eq!(levels("anthropic", "claude-opus-5-5"), Some(CLAUDE_ON));
        assert_eq!(levels("anthropic", "claude-zeta-7"), Some(GENERIC));
        assert_eq!(levels("groq", "llama-4-scout"), None);
    }
}
