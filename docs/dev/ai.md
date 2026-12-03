# AI 聊天、记忆、密钥

聊天的提示词和工具、回复怎么显示、推理档位、记忆，以及 API 密钥存在哪、发给谁。

## 聊天的提示词

身份（`ai.identity`）和人设（`persona_prompts`、`custom_personas`）之外，系统提示的其余部分和工具说明都拆成 `ai::PROMPTS` 里的一段段（`key`、分组、名字、什么时候用、默认文字），设置页「身份、人设与提示词」用 `ai_prompts` 取来逐段显示。用户改过的按 key 存在 `ai.prompts`：没有这个 key 就是默认，空字符串就不发这一段（`ai::part`）。`system_prompt` 仍按状态挑用哪几段，花括号占位符由 `ai::fill` 换掉；工具说明从 `Target::edits` 取；记忆那段的框架是 `memory::CHAT_FRAME`，在 `for_chat` 里填，用户清空它（只剩空白也算）就等于这次聊天不带记忆（也就没有 `remember` 工具）。工具说明那一组例外：工具照样发给模型，所以清空就是默认（`ai::tool_part`），不会发一个没有说明的工具。花括号由 `fill` 从左往右一次换完，填进去的内容里的花括号不再换。改提示词文字时改 `ai/prompts.rs` 里的 `P_*` 常量（或原来的 `*_DESC`、`SETTING_RULE`、`MEMO_RULE`），新增一段要同时加进 `PROMPTS`。改写存的是整段全文，改了某段的默认文字，改过它的用户收不到：设置页在 `ai.promptBases` 里记着每段改写当时默认文字的哈希（`promptHash`），对不上就在那段标「默认已更新」，用户自己选「恢复默认」或「保留我的」；`PROMPTS` 里删掉的 key，设置页打开时从配置里清掉。

## 聊天改设置（`change_setting`）

模型支持工具调用时（和记忆开关无关），`Kit` 带 `change_setting { key, value }`，由 `main.rs` 的 `change_setting` 执行：只认白名单里的几项（`nickname`、`birthday`、`chatty`、`liveliness`、`sleepEnabled`、`size`），按设置页的范围严格校验，再和 `set_config` 一样经 `apply_config` 生效（窗口大小、保存、发 `config`）。设置页自己保存的 `config` 只发给主窗口；聊天改的发给所有窗口，设置页对照它记下的后端配置（`known`），只同步聊天改了的项（`onConfig`），免得之后保存时把改动盖掉，也不盖掉还没保存的输入。工具结果告诉模型改了什么，前端在回复上只显示「⚙️ 改了设置」；一轮最多 3 次；模型用不了工具时，提示词让它请用户去设置里改。

## 回复怎么来、怎么显示

- `markdown.js` 定义 `window.renderMarkdown`，把聊天回复画成 HTML（回复每打出几个字就重画一次，`chat.js` 的 `drawBlocks` 只换掉从第一个变了的块往后的部分，表格、公式的横向滚动和正被按下的链接才不会每帧被换掉）。它先转义全部文字，只输出自己拼的标签：回复可能转述网页内容，不能把模型的 HTML 放进页面（页面能调后端命令）。链接只放行 http(s) 和 mailto，点击走 `open_link` 用默认浏览器打开（后端再解析一遍：http(s) 要有 host，mailto 只留 `subject` / `body` 的原文；`ShellExecuteW` 在另开的线程里调，不卡主线程）；图片只画成链接，不加载（加载远程图片能把内容带出去）。`**粗体**` 用宽松匹配，挨着中文标点也能闭合。公式交给 `ui/vendor/katex/katex.min.js`（从 npm 的 katex 0.19.1 包原样复制，带 LICENSE），第一次遇到公式才插 `<script>` 加载，输出 MathML，不需要 KaTeX 的样式和字体；加载完回调重画那条回复。
- 有的模型把思考写在回复正文里（`<think>…</think>` 等，`ai/speaker.rs` 的 `THOUGHT_TAGS`），`Speaker` 用 `Thoughts` 在流里去掉，两种协议都过它；只认每一轮正文开头的标签，回复里提到标签不受影响。聊天模板把开头的 `<think>` 放进提示词时，正文里只有一个 `</think>`，到那时这一轮已经显示了，所以发 `ai { kind: "unsay" }`（`text` 是去掉这一轮后的全文）让前端收回。回复谈到标签时多半写在代码里，所以落单的 `</think>` 紧跟在反引号后、在代码块里，或者前面在反引号里写过开标签时，当正文（`talks_of_tags`）；思考里用平常的话提到标签，仍算思考。往模型回传的同一轮 assistant 消息仍带原文（MiniMax 这类要求带回思考）；`complete` 返回的是去掉思考后的文字。
- 上网的每一次（服务商自带的搜索、打开用户发的链接、Exa 搜索和读网页）都发 `ai { kind: "web-start" }`，回来时发 `web-done` / `web-fail`，`text` 是 `search` / `link` / `read`。服务商自带的搜索没有结束信号，以模型接着写字或这一轮结束为准（`Speaker::settle`）；只在事后露出痕迹的（智谱的 `web_search`、引用）每轮算一次（`marked`）。前端按次数标「搜第 N 次…」「搜了 N 次」，有搜索在进行时 `chatSlug` 播 `ANIMS.chatSearch` / `chatRead`。
- 推理档位：服务商的 `reasoning` 按模型名前缀给档位，空列表是这些模型没什么可设的（服务商写明不能调的，比如 Sonnet 4.5、Haiku 4.5 这类旧 Claude，单独写一条空的放在兜底前面）；服务商没提到的模型走兜底的 `any(...)`，给 `GENERIC`（低中高，`guess` 为 true，设置页据此显示「没写能调哪几档」的提示；档位连同选它时的模型存在 `reasoningModel`，这类模型只有对得上才发，免得把给别的模型选的、或者旧配置里留着的档位发过去），服务商根本没有推理开关的（混元）`reasoning` 整个为空。设置页把档位一律显示成中文（`LEVEL_NAMES`，1k / 4k / 16k 显示为低中高，数字在悬停提示里），送给接口的仍是原值。代码里不写死任何档位：聊天、「试一下」和记忆整理都带用户选的那一档，没选就不发这个参数（服务商写明的档位也会有端点不认，比如转发的接口收到 `none` 就回 400）。设置页的「试一下」调 `ai_test`，和 `ai_models` 一样只用已保存的配置，档位不被接受时在这里就能看出来。
- 聊天气泡的尺寸由弹簧控制，目标是 `.body` 的尺寸加上卡片两侧的边框（`CARD_BORDER`）。少算边框的话卡片比内容小，能被滚动（输入法、光标会把它滚上去），停下后橙色底就够不到卡片底部。

## 记忆（`memory.rs`）

`ai.enabled && memory.enabled` 都开着才工作；关着时前端不发事件、后端也不写文件、不发请求（后端收到命令和应用结果前都会再查一遍）。

- 存储在 `~/.clawd-pet/memory/`：`note.md` 是一篇固定篇幅（约 1200 字）、分五节的笔记，每次聊天整篇放进系统提示（`for_chat` → `ai::start` 的 `memory` 参数）；`state.json` 是关系（`Bond`）、上次做梦以来按天的事件计数（`pending`）、要主动提起的话（`topics`）。状态在内存里改，置脏后由 `main.rs` 的 2 秒保存循环和退出时 `flush`；写盘走 `store`。
- 一天从 05:00 算起。Cargo 里没有 chrono，逻辑日期由前端（`memDay()`）算好随每个命令传来；后端收到某天的第一条事件时数天数、判里程碑。
- 笔记的改写都走 `ai::complete`：复用聊天的 `send`（同样流式，`Speaker` 不带 `app` 就不往前端发），不带工具和搜索，推理档位和聊天一样。`each_event` 用 `live` 判断要不要继续，所以新开、关掉聊天不会掐断它。
  - 聊天中：记忆开着、模型又不在 `NO_TOOLS` 里时，`Kit` 多一个 `remember` 工具（`memo`），由模型自己判断要不要记；后端 `memory::memo` 把变更追加到 `memos` 并马上写盘，发 `ai { kind: "remember" }`。拼记忆段时 `memos` 附在笔记后面。模型拒绝工具时随截图工具一起去掉。
  - `merge`：前端在聊天关闭时调 `memory_merge`，带上 `chat.log`。`memos` 不为空就合进笔记；模型用不了工具（`ai::without_tools`）时改看聊天记录，先过本地筛选（`worth`）。启动时 `memos` 不为空也补做一次。看过屏幕或上过网的聊天只交用户的话。
  - 合并和做梦都把当时的 `memos` 一起交给模型，应用结果时在同一把锁里删掉这几条。
  - `dream`（`Why`）：每个睡眠窗口（午睡、夜里）第一次睡着时（`fallAsleep`），或新的一天第一条事件到来而还有更早的日子没整理时（补做，只整理更早的日子）。没有新的天数也没有 `memos` 就不调模型（只有 `"day"` 这类什么都没数的事件不算新的一天，`event` 不为它建 `pending` 条目）；每次触发只试一次（`rewrite` 内部重试一遍）。午睡的 topics 只有 `anytime`。做梦中的天数先挪到 `dreaming`，失败或中途退出就并回 `pending`。设置页的「现在整理一次」等 `memory_dream` 返回（命令等梦做完才返回）；手动整理同时只有一个（`MANUAL`），它在跑也写在 `memory_get` 里，重开设置页也看得到。真正调模型时前后各发一次 `dream`（`true` / `false`）给主窗口，桌宠睡着的话按睡姿轮播 `ANIMS.dreamNight` / `dreamNap`，结束后再演 90 秒。
  - 同一时间只跑一个改写（`JOB`）；拿快照时记下 `version`，回来发现用户在设置里改过笔记就基于新笔记重做一次。`version` 只增不减，「全部忘掉」也不归零。「全部忘掉」还会让 `FORGETS` 加一；合并和做梦在拿到要整理的内容时记下它，改写时发现变了就放弃，不把忘掉前拿到的东西写回去。
  - 模型回复没有新笔记（`{"changed": false}`）时 `memos` 留着，等下一次合并或做梦；连着 `MAX_UNMERGED` 次都没合进去就丢掉（新记一条重新计数）。补做的梦紧接着昨晚的夜里那次梦（`last_night`）时，不换掉那次准备的、还没说的 topics，也不让模型再写；之后别的梦换掉了 topics，就清掉 `last_night`。
- 笔记用中立的第三人称写，不带人设口吻；只有 `topics` 按做梦时的人设写，并记下人设 id，换了人设就丢掉。
- 称呼和生日以设置为准：`remember` 的说明和整理的提示词都不让记这两样，笔记里已有的在下次整理时删掉；聊天的系统提示直接从配置带上它们。聊天里改称呼走 `change_setting`。
- 事件只记计数、时长和项目文件夹名，不记会话标题（桌面版的标题是从用户的话里生成的）。

## API 密钥（`secrets.rs`）

- API 密钥（`secrets.rs`）存在 Windows 凭据管理器里，每个一条普通凭据，名字是 `clawd-pet/<服务商 id>`、`clawd-pet/exa`；用的是 `windows-sys` 的 `CredWriteW` / `CredReadW` / `CredDeleteW` / `CredEnumerateW`，密钥按 UTF-16 存（和 cmdkey 一样）。会改它的 `migrate`、`set`、`rename` 拿着 `VAULT` 锁，写进去再读回来核对之间不会插进别的改动；读写真实凭据管理器的测试也拿一把测试锁一个接一个跑（在 Windows runner 上并行跑时出现过刚写进去就读不到）。
  - 启动时 `secrets::migrate` 把 `config.json` 里还有的 `apiKey` / `exaKey` 写进去、读回来核对，对上了才从配置里删掉再保存；存不进去的留在配置里照常用（`secrets::key` 先看配置里的，再看凭据管理器），原因记在 `TROUBLE` 里给设置页看，下次启动再试。这两个字段为空时不写出来。新配置里一个明文都不剩之后，旧位置 `%APPDATA%\dev.clawd.pet\config.json` 里的密钥也删掉（`strip_file`），但只删和凭据管理器里一样的：那边后来填的新密钥别处没有副本，留着。
  - 密钥只发往存它时的地址：`~/.clawd-pet/key-urls.json` 记着服务商 id → 地址（前端写不了这个文件），`ai_key_set` 存密钥时按当时已保存的配置记下（设置页先 `saveNow` 再存密钥），`ai_key_move` 跟着搬；记的是 `ai::key_address`：用户自己填的地址，没填、用内置地址时记空字符串（内置地址在代码里，页面改不了；以后的版本换了某家的默认地址，用户也不用重填密钥）。更早的开发版把内置地址本身记了进去，`load_bindings` 读到这种（服务商仍在用内置地址、记的又正是它，`ai::builtin_bound`）就改写成空字符串。连地址都没有（自定义服务商还没填）时不让存密钥。`ai::target` 发现对不上就报错、不带密钥，报错里写出现在的地址，让用户先看一眼再重填。没记过的（这个功能之前存的）只在启动时 `bind_unbound` 按当时的地址补上（`key-urls.json` 坏过、有 `.bad` 副本的就不补，请用户重填：地址可能已经改过），运行中遇到还没记的一律拒发、请用户重填，免得页面先改了配置再触发请求，把密钥绑到它的地址上。Exa 的地址写死在代码里，不管。请求一律不跟重定向（`ai/target.rs` 的 `builder`）：reqwest 跟着跳转时只去掉 `Authorization`，`x-api-key` 会原样带到别的主机。
  - 前端读不到密钥：`get_config` 和 `config` 事件都过一遍 `secrets::hide`；设置页存回来的配置不带密钥，`apply_config` 用 `secrets::keep` 把配置里原有的放回去。`ai_models` 只用已保存的配置，不收页面传来的（设置页先 `saveNow`）。能调命令的页面用 `set_config` 改掉地址，后端也不会把密钥发过去（见上一条）。设置页只通过 `ai_keys`（每个密钥的最后 4 个字符，短于 12 个字符的不给；以及是不是还在配置里）、`ai_key_set`（空的就是删掉）、`ai_key_move`（旧的「自定义」模板设置变成用户自己的服务商时搬密钥）打交道。
