# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Clawd Pet：Tauri 2 桌宠（Rust 后端 + 无构建步骤的原生 HTML/JS 前端），通过 Claude Code 的 HTTP hook 反映会话状态，空闲时按作息自己过日子，并对系统事件做反应。只在 Windows 上开发和测试。界面文字和 README 用中文，代码注释用英文。

## 命令

```bash
npm install
npm run import-assets   # 从 ../clawd-400-src（没有就用 ../clawd-400，或传入的路径）导入 GIF 到 ui/assets/clawd/（重编码为 40×40），生成 manifest.json
npm run dev             # 开发模式
npm run build           # 正式版：src-tauri/target/release/clawd-pet.exe + NSIS 安装包
npm run triggers        # 由 ui/anims.js 重新生成 docs/triggers.html
npm test                # 前端单元测试（node:test，tests/*.test.mjs；要 Node 22 以上，通配符靠 node 自己展开）
python docs/readme/make_art.py   # 由导入的动画重新生成 README 配图（docs/readme/*.gif，要 Pillow 和系统的微软雅黑、Consolas）
cd src-tauri && cargo check --release   # 只做类型检查，比 build 快得多
cd src-tauri && cargo fmt               # 按 src-tauri/rustfmt.toml 格式化；CI 跑 cargo fmt --check
cd src-tauri && cargo clippy --release --all-targets -- -D warnings   # 和 CI 一样，警告也算失败
cd src-tauri && cargo test --release    # 全部单元测试；cargo test --release thinking 只跑名字里带 thinking 的
xvfb-run -a python3 tools/preview/shoot.py <目录> [场景...]   # Linux 上用 WebKitGTK 打开 ui/ 的页面（假后端 tools/preview/mock-tauri.js），演几个场景各截一张图
pwsh tools/windows/smoke.ps1 -Exe src-tauri/target/release/clawd-pet.exe -Out <目录>   # 启动构建好的 exe，往 23490 端口发几个 hook 事件，每步截一张桌面，并检查权限请求在 Stop 时被放掉（已有桌宠在跑就拒绝开始；本机跑会像真会话一样往 `~/.clawd-pet` 的回顾、图鉴里记一笔，平常交给 CI 跑）
```

- `.github/workflows/ci.yml`（推到 main、PR 和手动触发；PR 上新的推送会取消旧的运行，main 上的不取消）：Windows 上跑 `node --check`（`ui/`、`scripts/`、`tests/`、`tools/preview/` 的脚本）、`npm test`、`cargo fmt --check`（连同 config-dump）、`cargo clippy -D warnings`、`cargo test`；Ubuntu 上跑 clippy 和 test，编的是各个 `cfg` 里非 Windows 的分支，别处都不编它们，config-dump 的 clippy 也在这里。
- CI 的 Rust 固定在 1.100（`dtolnay/rust-toolchain@1.100`，两个工作流都是），免得新的 stable 带来新 lint、所有 PR 一起变红；升级单独开 PR 改版本号、顺带修新警告。`Cargo.toml` 的 `rust-version` 是 1.92（tauri 2.13、rfd 0.18 要求的最低版本），clippy 的 `incompatible_msrv` 据此查用了更新的 API 没有。config-dump 有自己的 `rustfmt.toml`，和 `src-tauri/rustfmt.toml` 一样（它经 `#[path]` 也格式化 config.rs），改一个要同步另一个。
- `.github/workflows/self-check.yml`（PR 和手动触发，只改 Markdown 和 `docs/` 的 PR 不跑）跑上面最后两样：Windows 上 `tauri build --no-bundle` 后跑 `smoke.ps1`（桌宠有 `~/.clawd-pet/hook-token` 时带上 `X-Clawd-Token`）；Ubuntu 上跑 `shoot.py`。截图作为 artifact 上传，Windows 的截图同时以 base64 写进作业日志（给拿不到 artifact 存储的地方用）。两边都只导入 clawd-400 固定提交（`self-check.yml` 里的 `CLAWD_400_REF`，升级素材时改它）的 GIF 和 manifest，不跑它的渲染引擎，所以桌宠自己的动画（`git_*`、`cc_*`）会缺。
- `.github/workflows/release.yml`（推 `v*` 标签时）：核对标签和 `package.json`、`Cargo.toml`、`tauri.conf.json` 三处版本号一样，用固定提交的 clawd-400 克隆完整导入动画（装 Pillow，连桌宠自己的 `scenes/` 一起渲染），`tauri build` 时用 `--config` 打开 `createUpdaterArtifacts`（只在这里开：没有私钥时 `npm run build` 会因它失败），把安装包改名成不带空格的 `clawd-pet_<版本>_x64-setup.exe`，连同 `.sig` 和手写的 `latest.json`（`notes` 是标签说明）建成草稿 Release（`--draft`：桌宠只认已发布的，人先装一遍试过再在 GitHub 上发布）。标签名经 `env:` 传进脚本，不直接拼进去。签名私钥在仓库 secret `TAURI_SIGNING_PRIVATE_KEY`，公钥是 `tauri.conf.json` 的 `plugins.updater.pubkey`；`CLAWD_400_REF` 和 `self-check.yml` 的要一起改。
- `tools/preview/`：`serve.py` 把 ui/ 当网页伺服，在页面脚本前插入 `mock-tauri.js`（命令答默认值，默认配置由 `config-dump` 从 `config.rs` 生成，事件用 `__preview.emit` 发）。服务商、人设、提示词是 `ai.rs` 里的静态数据，离开 Tauri 编不了，假后端只给一份占位的。WebKitGTK 不是 WebView2，字体和细节会有出入；窗口最窄约 447 像素，主窗口截图比真实的 340 宽。

- lint 是 rustfmt（`src-tauri/rustfmt.toml`：行宽 140，尽量少折行）和 clippy，警告也算失败。单元测试写在各模块自己的 `mod tests` 里（`ai`、`collection`、`gaze`、`hotkeys`、`memory`、`quota`、`recap`、`secrets`），`secrets` 读写凭据管理器的那组只在 Windows 上编，其余在 Linux 上也能跑。加 `--release` 是为了和 `cargo check --release`、`npm run build` 走同一套配置，不用再编一遍 debug 版的依赖。`secrets` 的测试读写开发机真实的凭据管理器（`clawd-pet/test-<pid>-*`，测试结束时删掉，失败也删）。前端的测试用 `node:test`，放在 `tests/*.test.mjs`，`npm test` 跑（不用装依赖）；被测的是不碰页面的纯函数，放在 `ui/` 里的 ES module（`util.js`、`slug.js`、`quota.js`），测试直接 `import`。改完 JS 至少跑一下 `node --check` 和 `npm test`。验证方式主要是 fmt、clippy、单元测试，加上实际运行。
- `docs/readme/*.gif` 提交在仓库里，四张约 2.4 MB，每重新生成一次历史里就永久多一份，改配图时尽量攒在一起改。
- `ui/assets/clawd/` 被 gitignore，是生成物；新克隆的仓库要先有素材来源并跑 `import-assets`，否则前端和 `npm run triggers` 都会缺 `manifest.json`。
- 素材来源有两种，manifest 格式不同，`import-assets` 都能读：
  - `../clawd-400-src`：clawd-400 仓库的克隆。动画是 `scenes/*.py` 里的场景代码，在那里改完跑 `python generate.py` 重写 `gifs/` 和 `manifest.json`（几秒钟，结果是确定的），再回来 `import-assets`。修改动画走这条路，步骤见 README「修改动画」。
  - `../clawd-400`：预览网站下载的打包版，只能导入。
  - 桌宠自己的动画（`git_*`、`cc_*`）在本仓库 `scenes/*.py`，写法同 clawd-400 的场景。来源是克隆时，`import-assets` 先调 `python scripts/render-scenes.py` 用克隆里的引擎渲染它们（输出到系统临时目录），再和 400 个一起导入；slug 重复会报错。用打包版导入时它们会缺失。改完用 `python ../clawd-400-src/render.py scenes/x.py --out <目录> --sheet` 看逐帧拼图，`lint.py` 查画风。
  - 动画时长 `ms` 从 GIF 实际播放的帧算，不用源 manifest 里的数字。
- 端口 23490 兼作单实例锁：已有一只桌宠在跑时，新启动的实例（包括 `npm run dev`）会静默退出。`npm run build` 前也要先退出桌宠，否则 exe 被占用。开发版和正式版共用同一份配置 `%USERPROFILE%\.clawd-pet\config.json`（新位置还没有配置时，启动会从旧位置 `%APPDATA%\dev.clawd.pet\config.json` 复制一份过来）。
- 开机自启只在正式版可用，注册表值 `HKCU\...\Run\ClawdPet` 指向构建出来的 exe。
- Claude 桌面版是 MSIX 打包应用，从 Claude Code 里启动的进程（`npm run dev`、直接运行 exe、运行安装包）都在它的容器里：
  - 对 `%APPDATA%`、`%LOCALAPPDATA%` 和 HKCU 的写入被重定向到 `%LOCALAPPDATA%\Packages\Claude_pzs8sxrjxfjjc\LocalCache` 和 Claude 的私有注册表，读到的也是合并后的视图。自启动和卸载登记也会只写进虚拟注册表。用户目录本身和 `%TEMP%` 是共享的，所以配置和 git-trace 都放在 `~/.clawd-pet` 下，不放进 AppData。
  - Claude 退出时，这些进程会被一起结束。
  - Windows 凭据管理器不被重定向：容器里外读写的是同一份（实测过：容器里用 cmdkey 写的凭据，`explorer.exe` 转手启动的进程读得到，反过来也一样），所以开发版和正式版看到的是同一组 API 密钥。
  - 要让桌宠独立运行，或者读写真实的配置和注册表，用 `explorer.exe <exe 或 .cmd>` 转手启动。
- 调试 WebView：启动前设置环境变量 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`，然后用 `http://127.0.0.1:9223/json` 列出页面，通过 CDP 执行 JS、截图（主窗口和设置窗口各是一个 page）。这个变量会整个替换 `tauri.conf.json` 里的 `additionalBrowserArgs`，所以值要写成那里的全部参数再加上 `--remote-debugging-port=9223`，否则调试时跑的是 GPU 渲染，和正式运行不一样。

## 架构

### 后端和前端之间

Rust 只负责「感知」和窗口，所有「演什么」都在前端决定。

- 后端发给前端的事件：`hook-event`、`permission-request`、`permission-closed`（来自 `server.rs`），`user-event { kind, detail }`（来自 `sysmon.rs` 和 `git.rs`），`ai { id, kind, text }`（来自 `ai.rs`，AI 聊天的流式回复），以及 `config`、`drag-end`、`play`、`play-random`、`shown`；发给设置窗口的有 `memory`（记忆变了，重新读）、`config`（只在聊天改了设置时）、`collected`（桌面上每演一个都发，带 `slug`、`first`、`count`）和 `recap-open`（点了每周小结卡片时带那周的周一；菜单的「回顾…」带空字符串，就是这周）；只发给主窗口的还有 `dream`（做梦开始、结束）、`edges` / `peek` / `peek-push` / `peek-none`（来自 `edges.rs` 和菜单）、`gaze`（来自 `gaze.rs`）、`quota`（来自 `quota.rs`）、`perm-hotkey`（来自 `hotkeys.rs`），以及菜单发的 `quiet`（安静到什么时候，毫秒时间戳，0 是结束）和 `open-chat`。
- 前端调用的命令都在 `main.rs` 的 `generate_handler!` 里注册；`window.__TAURI__` 是全局对象（`withGlobalTauri`）。前端没有打包器：`pet.js` 以 `<script type="module">` 载入（模块脚本自带 defer，在页面解析完后才跑），用相对路径 `import` 同目录的模块；`anims.js`、`markdown.js` 仍是普通脚本，先于它载入，定义的全局照常可用。

### Claude Code 联动

- `hooks.rs` 往 `~/.claude/settings.json` 写 `type: "http"` 的 hook（第一次改之前备份为 `settings.json.clawd-pet.bak`，之后不再覆盖它，所以它一直是桌宠动它之前的样子）。改 settings.json 的地方（这里的 hook、`quota.rs` 的状态栏中继）从读到写都拿着 `hooks::lock_settings()`，免得两个开关接连点时互相盖掉。它只识别、删改 URL 以 `http://127.0.0.1:23490/clawd-pet/` 开头的条目。
- `server.rs` 是手写在 std 上的 HTTP 服务：
  - 门禁（`admit`，读请求体之前就判）：Host 必须是 `127.0.0.1:23490`，带 `Origin` 头的一律 403（浏览器里的网页发 POST 必带，Claude Code 用 axios 不带）；除了 `GET /clawd-pet/ping`（只认这一个路径，别的 GET 一样要口令；它不读请求体，说自己带了请求体的，即 `Content-Length` 不是 0 或带 `Transfer-Encoding`，回 400），都要带 `X-Clawd-Token`，对不上 401（`token.rs`：`~/.clawd-pet/hook-token`，64 位十六进制，启动时没有就生成；比较不提前退出）。旧版本装的 hook 没有口令：启动时 `hooks::upgrade` 给已装的、桌宠自己的条目补上（这是唯一不经开关改 settings.json 的地方），并让 `token::allow_missing` 在 12 小时内放行不带这个头的请求（Claude Code 会话启动时读 hook，开着的旧会话还按旧的发）。不因为来了第一个带对口令的请求就提前结束：那只说明开了一个新会话，桌面版的旧会话常常开很久；网页的请求反正被 Host / Origin 挡着，宽限期里多放进来的只有本机别的程序。状态栏中继脚本把口令写在脚本里，启动时 `quota::refresh_relay` 发现脚本里不是当前口令就重写（只改 `~/.clawd-pet` 里自己的脚本）。请求行加头最多 64 KiB，分块长度行最多 1 KiB，分块累加用 `checked_add`；连接分两道限：还在读请求头的最多 32 个（`Waiting`，`MAX_WAITING`），整个请求头要在 5 秒内读完（`Timed`：每次读之前按剩下的时间设读超时，一个字节一个字节地挤也挤不过去），读完就让出位子；满了不拒新来的，而是 `shutdown` 掉等得最久的那个、把位子给新的（真 hook 一次发完请求头，几毫秒就让出位子，光开连接不发东西的程序挡不住它）。放进来的（过了门禁，也就是带对口令的；ping 不占）另算 32 个（`MAX_CONNECTIONS`），请求体 30 秒内读完，满了回 503。不带口令的连接到不了这一道。不合格的 `transcript_path` 第一次被丢掉时记一条错误日志。`transcript_path` 只收 `~/.claude/projects`（或 `CLAUDE_CONFIG_DIR/projects`）下的 `.jsonl`（`transcript::allowed`：路径里不能有 `..`，存在的那段 canonicalize 后比较，不在里面的直接从事件里删掉这个字段）。
  - `/clawd-pet/event` 立即应答。转发给前端的 `hook-event` 只带 `EVENT_FIELDS` 里列出的字段、`tool_input.command` 和后端加的 `_entry` / `_title`；prompt、文件内容、回复正文都不转发（回复只有 `transcript.rs` 读出的第一行，见下）。`pet.js` 要读新字段时，先把它加进 `EVENT_FIELDS`。
  - `/clawd-pet/permission` 一直挂着连接，直到前端调用 `resolve_permission`，或者用户在原界面先作答了，这时发 `permission-closed`。`permission-request` 带的是完整的请求内容，气泡要显示 `tool_input`。`AskUserQuestion` 也走这里，前端画成问题卡（`drawAsk`），回 `allow` 加 `updatedInput`：原样带回 `tool_input`，再加 `answers`（问题原文 → 选项 label；多选用 `", "` 连接；自己写的就是那段文字）。不能改动 `tool_input` 里已有的字段，Claude Code 会拒收。问题卡在终端里被答掉时 `permission-closed` 的 `outcome` 是 null，这时不改会话状态，留给随后的 `PostToolUse` 播「你答完了」。`ExitPlanMode` 仍直接交还原界面。
  - 终端里在原界面作答，Claude Code 会断开连接。桌面版不会：它让钩子和应用内的弹窗同时跑，用户在应用里答完也不取消钩子，连接要挂到超时。所以要从后面发生的事看出请求已经答过了：
    - 对应到具体调用：PermissionRequest 不带 `tool_use_id`，紧挨在它前面的 `PreToolUse` 带。`Shared::observe` 记下最近的 `PreToolUse`，请求到来时按会话、子代理 `agent_id`、工具名和输入认领一个（`claim`）。之后同一个 `tool_use_id` 的 `PostToolUse` / `PostToolUseFailure` 到了，就放掉请求。
    - Bash / PowerShell 在应用里允许后马上开跑，`PostToolUse` 要等命令跑完。Claude Code 每次跑命令都在 `<temp>\claude\<hash>\<会话 id>\tasks` 里新建一个 `b*.output`（`a*.output` 是子代理的，不算），`ShellRuns` 在等待循环里每 200 ms 看一眼，出现新文件就当已允许。只在这个会话没有别的挂着的会建输出文件的请求（Bash、PowerShell、Monitor）、也没有别的进行中的调用（`calls` 里没认领的，只等子代理的 Agent / Task 不算）时才算数，免得把并行的另一条命令当成它。子代理的命令、后台命令和 Monitor 也往会话的这个目录建文件，而后台命令和 Monitor 立刻返回、文件留着，所以还要看会话的「动静」计数（`Shared::stirs`：每个 `PreToolUse`、每放掉一个 Bash / PowerShell / Monitor 请求都加一）：看文件前后的计数要相同，还要等于基线，新文件才算。基线从这个请求自己的 `PreToolUse` 算起（开始等时会话不安静就先不定），只在会话安静（上面两个条件都满足）时挪到那次看文件之前的计数，所以别的调用在它之后开始、建的文件，等到会话安静了也不会被认成它的。Bash / PowerShell / Monitor 请求被放掉、而那次调用可能还会跑（气泡里允许、没作答，在终端里答了，等满超时放弃）时，它的调用放回 `calls`（标成 `let_go`，不会再被认领），直到它的 `PostToolUse` / `PostToolUseFailure`、这个线程一轮结束或被叫停，所以它晚建的文件不会被同一会话另一个挂着的请求认走。计数只记 UUID 格式的会话 id（`is_session_id`），在会话没有挂着的请求时，主线程这一轮结束或 `SessionEnd` 就删掉，记到 512 个会话时清掉没有挂着请求的。看到的文件不管算不算都记下，之后不再算。这是 Claude Code 内部的目录结构，找不到就照旧等 `PostToolUse`。
    - 在应用里拒绝并留言时，这一轮接着跑，没有任何 hook；`transcript.rs` 看到用户消息里那次调用的 `tool_result`（按 JSON 认，不只是字符串里出现 id）就调 `server::answered`。中断时调 `server::interrupted`，放掉整个会话的请求，子代理的也算（子代理的 transcript 不监听），并清掉主线程记下的进行中调用（`calls`）。
    - 这一轮结束也放掉（`Stop`、`SubagentStop`、`UserPromptSubmit`，只放同一个线程的；`SessionEnd` 放掉整个会话的）。
    - `/event` 先 `observe` 再回包：Claude Code 等着这个回包，所以下一个请求不会抢在这个事件之前。`observe` 之前还先调 `transcript::on_hook`：一轮结束时 transcript 最后读的那一遍要赶在 `Stop` 放掉全部请求之前，读到的结果才按原结果放。
    - `permission-closed` 带 `answered`：只是等满超时放弃的为 false，这时 Claude Code 还在原界面等着，前端保持「等你确认」。还带 `outcome`：调用跑起来或跑完了（`ShellRuns`、`PostToolUse`、transcript 里那次调用真的跑过的结果）为 `"allow"`；用户拒绝了（结果以 `DENIALS` 的固定文字开头、不带「Correction to the text above」，并且用户记录的 `toolDenialKind` 是 `user-rejected`；没有这个字段的旧版本只看文字）为 `"deny"`；终端断开、一轮结束、被叫停，或者结果是没跑成的那几种（`toolDenialKind` 是别的值，旧版本里出错又不是拒绝的固定文字，或带「Correction to the text above」：允许后又被停下）时看不出来，为 null。读到的结果要等后面的记录来定：先读到 assistant 记录就按原结果放掉；先读到中断标记，就是中断写进去的，当作 null。两样可能分两次落盘，所以还没定的结果跟着读取位置留着（`Followed::unsettled`），等 1 秒（`SETTLE`，到时另起线程再读一遍）还没读到中断就按原结果放：拒绝并留言后，Claude 写出下一条记录可能要几十秒。`Stop` 时还没定的也按原结果放。所以不留言的拒绝和中断都是 null，播叫停的动画，而中断之前带留言的拒绝仍是 deny。前端按它播和在气泡里作答一样的动画。
- `transcript.rs` 从一轮的第一个事件到 `Stop` 之间监听该会话的 transcript，补上 hook 不报的两样东西，都作为合成的 `hook-event` 发出。不是每一轮都从 `UserPromptSubmit` 开始（后台任务回来、桌面版唤醒会话都会自己开一轮），所以 `PreToolUse` 等事件也会开始监听；`UserPromptSubmit` 则把读取位置挪到文件末尾，免得把上一轮的中断标记算进来。只有主线程的事件（不带 `agent_id`）会开始监听和挪位置。两小时既没有事件、文件也没写入的，就停止监听（桌面版退出时，会话没有 `Stop` 就没了）。
  - `Interrupt`：中断（Esc、Desktop 停止按钮）不触发任何 hook，Desktop 也收不到 `idle_prompt`；读到 `[Request interrupted by user` 开头的用户消息就发。
  - `Reply`：Claude 每写完一个文本块，transcript 就追加一条 assistant 记录；只取第一行（去掉 Markdown 记号，截到 80 字）放进 `text`。这是唯一转发的回复内容，设置里的 `replies` 关掉时不读。收到 `Stop` 时先把文件再读一遍再停止监听，最后一句才不会漏，所以 `Reply` 总在 `Stop` 之前到前端。
- 快捷键审批（`hotkeys.rs`）：`RegisterHotKey` 把热键绑在注册它的线程上，所以由一个专门的线程注册、注销并跑消息循环收 `WM_HOTKEY`；别的线程改 `STATE` 里想要的东西，再 `PostThreadMessageW` 叫醒它（`reconcile`）。只在气泡显示请求时持有（显示的是问题卡 `req.ask` 时不持有：没有允许、拒绝可选）：前端在 `renderBubble` 和隐藏时调 `permission_hotkeys { on, always }`（有「总是允许」按钮才要第三个），设置页录新组合键时调 `hotkeys_pause` 先全放掉（设置窗口关了也会恢复）。按下发 `perm-hotkey`（`"allow"` / `"deny"` / `"always"`），前端按 `perms[0]` 走 `decide`，和点按钮完全一样，但只在它已经显示了 `HOTKEY_SETTLE_MS`（700 ms，从 `drawBubble` 第一次在可见时画它算起，隐藏后重来）之后：热键不知道是给哪个请求按的，连按第二下、或者按下时原来那个刚在别处答掉，都会落到用户没看过的下一个上。默认组合是 `Ctrl+Alt+Y` / `Ctrl+Alt+N`，「总是允许」写的是持久规则，默认不绑。`combos` 把和前面某个动作重复的组合（写法不同也算）置空，设置页也按归一后的写法查重；按钮上不显示快捷键。注册失败（别的程序占着）就不持有，下次变化时再试；设置页用 `hotkey_check` 试注册一下再放掉来判断占没占用（自己持有的算可用）。没用 global-shortcut 插件：Win32 调用本来就都走 `windows-sys`，这点事几十行就够，不必多一个依赖。
- 子代理的事件带 `agent_id`（会话 id 和主线程一样）。子代理自己的 `UserPromptSubmit` 不算会话的新一轮；会话已经回到待命时，子代理的 `PreToolUse` / `PostToolUse` / `PostToolUseFailure` 也不再让它忙起来：后台子代理会比这一轮活得久，中断后也可能还有零星事件。
- 嵌套会话（`desktop_sessions.rs`）：桌面版的 /btw 分支、侧会话在 Claude Code 里是独立的会话，hook 不带来源。桌面版自己的会话记录 `<数据目录>\claude-code-sessions\<账号>\<组织>\local_<应用 id>.json` 里有：`cliSessionId` 是 hook 里的 `session_id`，`spawnedFrom.sessionId` 是来源会话的应用 id。数据目录在商店版是 `%LOCALAPPDATA%\Claude-Data\<包名>`，否则是 `%APPDATA%\Claude`。`cliSessionId` 总在文件开头，所以只读每个文件的前 256 字节来找；还没有记录的会话，全部记录最多每 5 秒重新搜一遍。来源会话被 rewind 后 `cliSessionId` 会变，所以每 30 秒重读一次它的文件开头。找到的来源作为 `_parent` / `_parent_title` / `_parent_cwd` 加进事件。前端用 `rootOf` 把一家子归到最上面那个会话名下，一家子都停了才庆祝完成。用过桌面版开会话的工具（`SPAWN_TOOLS`）的那一轮，结束后先等 8 秒，让刚开的会话报到。这是桌面版的内部格式，读不到就当没有来源。
- 点 Claude 说的话（干活中的气泡、完成气泡和完成时的小螃蟹、没开对话进度时的「搞定啦」）切到桌面版会话（`claude_app.rs`，前端的 `goTo`）：桌面版的 `claude://code/<id>` 被功能开关关着，要的也是应用内部的 id，所以用 UI Automation 在它的侧边栏里按会话标题找 Invoke 按钮去点（行的名字是「标题」或「标题 运行中」这样带状态的）。依赖 `windows` crate（和 tauri 用的同一版本），只用于这里的 COM 调用；其余 Win32 调用仍用 `windows-sys`。`SetForegroundWindow` 只在桌宠刚被点过、自己是前台时才管用，所以 `focus_claude` 要在点击处理里同步调用，不能等。

### 记忆（`memory.rs`）

`ai.enabled && memory.enabled` 都开着才工作；关着时前端不发事件、后端也不写文件、不发请求（后端收到命令和应用结果前都会再查一遍）。

- 存储在 `~/.clawd-pet/memory/`：`note.md` 是一篇固定篇幅（约 1200 字）、分五节的笔记，每次聊天整篇放进系统提示（`for_chat` → `ai::start` 的 `memory` 参数）；`state.json` 是关系（`Bond`）、上次做梦以来按天的事件计数（`pending`）、要主动提起的话（`topics`）。状态在内存里改，置脏后由 `main.rs` 的 2 秒保存循环和退出时 `flush`；写盘一律先写 `.tmp` 再 rename。
- 一天从 05:00 算起。Cargo 里没有 chrono，逻辑日期由前端（`memDay()`）算好随每个命令传来；后端收到某天的第一条事件时数天数、判里程碑。
- 笔记的改写都走 `ai::complete`：复用聊天的 `send`（同样流式，`Speaker` 不带 `app` 就不往前端发），不带工具和搜索，推理取该模型最低档。`each_event` 用 `live` 判断要不要继续，所以新开、关掉聊天不会掐断它。
  - 聊天中：记忆开着、模型又不在 `NO_TOOLS` 里时，`Kit` 多一个 `remember` 工具（`memo`），由模型自己判断要不要记；后端 `memory::memo` 把变更追加到 `memos` 并马上写盘，发 `ai { kind: "remember" }`。拼记忆段时 `memos` 附在笔记后面。模型拒绝工具时随截图工具一起去掉。
  - `merge`：前端在聊天关闭时调 `memory_merge`，带上 `chat.log`。`memos` 不为空就合进笔记；模型用不了工具（`ai::without_tools`）时改看聊天记录，先过本地筛选（`worth`）。启动时 `memos` 不为空也补做一次。看过屏幕或上过网的聊天只交用户的话。
  - 合并和做梦都把当时的 `memos` 一起交给模型，应用结果时在同一把锁里删掉这几条。
  - `dream`（`Why`）：每个睡眠窗口（午睡、夜里）第一次睡着时（`fallAsleep`），或新的一天第一条事件到来而还有更早的日子没整理时（补做，只整理更早的日子）。没有新的天数也没有 `memos` 就不调模型（只有 `"day"` 这类什么都没数的事件不算新的一天，`event` 不为它建 `pending` 条目）；每次触发只试一次（`rewrite` 内部重试一遍）。午睡的 topics 只有 `anytime`。做梦中的天数先挪到 `dreaming`，失败或中途退出就并回 `pending`。设置页的「现在整理一次」等 `memory_dream` 返回（命令等梦做完才返回）；手动整理同时只有一个（`MANUAL`），它在跑也写在 `memory_get` 里，重开设置页也看得到。真正调模型时前后各发一次 `dream`（`true` / `false`）给主窗口，桌宠睡着的话按睡姿轮播 `ANIMS.dreamNight` / `dreamNap`，结束后再演 90 秒。
  - 同一时间只跑一个改写（`JOB`）；拿快照时记下 `version`，回来发现用户在设置里改过笔记就基于新笔记重做一次。`version` 只增不减，「全部忘掉」也不归零。「全部忘掉」还会让 `FORGETS` 加一；合并和做梦在拿到要整理的内容时记下它，改写时发现变了就放弃，不把忘掉前拿到的东西写回去。
  - 模型回复没有新笔记（`{"changed": false}`）时 `memos` 留着，等下一次合并或做梦；连着 `MAX_UNMERGED` 次都没合进去就丢掉（新记一条重新计数）。补做的梦紧接着昨晚的夜里那次梦（`last_night`）时，不换掉那次准备的、还没说的 topics，也不让模型再写；之后别的梦换掉了 topics，就清掉 `last_night`。
- 笔记用中立的第三人称写，不带人设口吻；只有 `topics` 按做梦时的人设写，并记下人设 id，换了人设就丢掉。
- 称呼和生日以设置为准：`remember` 的说明和整理的提示词都不让记这两样，笔记里已有的在下次整理时删掉；聊天的系统提示直接从配置带上它们。聊天里改称呼走 `change_setting`。
- 事件只记计数、时长和项目文件夹名，不记会话标题（桌面版的标题是从用户的话里生成的）。

### 回顾（`recap.rs`）

和 AI、记忆的开关无关，一直在记。`~/.clawd-pet/recap.json` 按天存（一天从 05:00 算起，前端用 `memDay()` 算好，连同 `at`「HH:MM」一起传来）：

- 每个钟点的忙碌秒数（`busy`）和完成的任务数（`done`），下标是钟点 0–23；桌宠开着的钟点（`seen` 位图）；当天最晚完成的时间（`last`，凌晨比晚上晚）；会话、批过的权限、出错次数；按项目文件夹的任务数和分钟数（每天最多 30 个文件夹；桌面版不带文件夹开的临时会话，工作目录在 `<数据目录>\scratch-workspaces\...\scratch-<日期>-<id>`，前端 `inFolder` 认出来后不报项目名，只算任务；旧版本记下的这类名字在 `load` 时删掉）。
- 不在文件里的天、`seen` 里没有的钟点是「没数据」，页面上和零分开画。不记会话标题、prompt、文件内容；不打分，不连续打卡，不导出。
- 保留 190 天，新的一天第一条事件到来时删掉更早的。和记忆一样置脏后由 2 秒的保存循环和退出时 `flush`，先写 `.tmp` 再 rename。每分钟的 `time` 只在忙碌秒数或 `seen` 真变了时置脏。
- 前端 `recap(kind, detail)`：任务和 `remember("task")` 在同一处（`familyDone`）。忙碌时间每 10 秒采样一次（有会话在思考、干活、压缩，等你确认不算；超过 `STALE_BUSY_MS` 没有动静的忙碌会话也不算，隐藏时 `tick` 不跑、不会把它们改回待命；两次采样隔得太久说明电脑睡过，不算），每分钟报一次，这个定时器在隐藏时也跑。会话按 `rootOf` 一家子每天记一次，后端也按根会话 id 的哈希（`counted`，只留当天的）去重，重启后不再记一次。权限在气泡里作答，或 `permission-closed` 带了 `outcome` 时记一次；问题卡不是权限，两边都不记。
- 每周小结卡片（开关 `weeklyCard`）：`idleLife` 里每 10 分钟看一次。周日 19:00 起（含它凌晨 0–5 点）该举这周的，否则是上周的；`card_week` 记着举过的那周，那周一个任务都没有也记上，不举。卡片那一拍 `idleLife` 不再做别的（`return weeklyCard(d)`），`bringUp` 拿到话后看到气泡已被占也不举。卡片走 `toast` 的 `card` 参数（`weeklyCardEl` 画），点击调 `recap_open`：设置窗口开着就发 `recap-open`，没开就先存着，页面启动时由 `recap_get` 取走。

### 动画图鉴（`collection.rs`）

设置页的图鉴是收集册：只有在桌面上真正演过的动画算收集到。

- `pet.js` 的 `play` 在 GIF 加载好、换上 `sprite` 时调 `collection_seen`。隐藏时 `play` 不加载，所以不算；重新显示时接着演的那个（`resumeSlug`，等于隐藏前最后算过的 `countedSlug`）不再算一次；图鉴发来的 `play` 走 `playOnce(..., { preview: true })`，也不算。跟着鼠标看的那几帧（`ANIMS.gaze`）一秒能换好几次，同一次「看」里每个方向只算一次（`glanced`）；它们不带每次都变的查询串，启动时预载一遍（`preloadGaze`），换方向时直接用缓存里的图，不重新加载。每次算都发 `collected`（带 `first`、`count`）给设置页，图鉴开着时次数跟着变。启动时先用 `collection_known` 把 manifest 里的全部 slug 交给后端：不在里面的不记，数里程碑时也不算已经改名、删掉的。
- 记录（`since`、`visited`、`cheered`、`pending`、每个 slug 的 `first` 和 `count`）在内存里改，由 `main.rs` 的 2 秒保存循环和退出时 `flush` 写进 `~/.clawd-pet/collection.json`（`memory::write`：先写 `.tmp` 再 rename）。新收集到、里程碑、`visited` 变了马上写；只有次数变了（`counted`）最多每分钟写一次，退出时（`flush(true)`）补上。
- 启动时文件不存在才从零开始；读不了（被杀毒、同步盘占着）就这次运行不写盘（`writable`），解析不了就先改名成 `collection.json.bad` 再开新的，改名失败也不写盘。
- 里程碑是每 `STEP`（50）个和全部收集齐。开始收集（`since`）后 24 小时内不庆祝，免得老用户第一天连着庆祝；之后第一次新收集到时，只庆祝已达到的最高那个。达到时只记进 `pending`，前端把它放进 `collectCheer`，在 `idleLife` 里等用户在场（`!leftAlone`）、没有别的气泡时播 `ANIMS.collected` / `collectedAll`，开演时调 `collection_cheered` 才记进 `cheered`。没演就退出的，下次启动时 `collection_known` 把它交回前端。
- 设置页：缩略图用 `ImageDecoder` 取 GIF 中间一帧画在 canvas 上，没见过的用 `source-in` 填成影子色；滚到附近才解码（`IntersectionObserver`），解码结果按 slug 缓存。卡片只在鼠标放上去时换成 GIF。没见过的名字不显示、搜不到，点了不发 `play`。「新」是上次打开图鉴以后收集的：第一次点图鉴标签时调 `collection_visit` 记下时间，这一页里用的还是之前的；从没打开过就算最近一天的。

### 聊天的提示词

身份（`ai.identity`）和人设（`persona_prompts`、`custom_personas`）之外，系统提示的其余部分和工具说明都拆成 `ai::PROMPTS` 里的一段段（`key`、分组、名字、什么时候用、默认文字），设置页「身份、人设与提示词」用 `ai_prompts` 取来逐段显示。用户改过的按 key 存在 `ai.prompts`：没有这个 key 就是默认，空字符串就不发这一段（`ai::part`）。`system_prompt` 仍按状态挑用哪几段，花括号占位符由 `ai::fill` 换掉；工具说明从 `Target::edits` 取；记忆那段的框架是 `memory::CHAT_FRAME`，在 `for_chat` 里填，用户清空它（只剩空白也算）就等于这次聊天不带记忆（也就没有 `remember` 工具）。工具说明那一组例外：工具照样发给模型，所以清空就是默认（`ai::tool_part`），不会发一个没有说明的工具。花括号由 `fill` 从左往右一次换完，填进去的内容里的花括号不再换。改提示词文字时改 `ai.rs` 里的 `P_*` 常量（或原来的 `*_DESC`、`SETTING_RULE`、`MEMO_RULE`），新增一段要同时加进 `PROMPTS`。改写存的是整段全文，改了某段的默认文字，改过它的用户收不到：设置页在 `ai.promptBases` 里记着每段改写当时默认文字的哈希（`promptHash`），对不上就在那段标「默认已更新」，用户自己选「恢复默认」或「保留我的」；`PROMPTS` 里删掉的 key，设置页打开时从配置里清掉。

### 聊天改设置（`change_setting`）

模型支持工具调用时（和记忆开关无关），`Kit` 带 `change_setting { key, value }`，由 `main.rs` 的 `change_setting` 执行：只认白名单里的几项（`nickname`、`birthday`、`chatty`、`liveliness`、`sleepEnabled`、`size`），按设置页的范围严格校验，再和 `set_config` 一样经 `apply_config` 生效（窗口大小、保存、发 `config`）。设置页自己保存的 `config` 只发给主窗口；聊天改的发给所有窗口，设置页对照它记下的后端配置（`known`），只同步聊天改了的项（`onConfig`），免得之后保存时把改动盖掉，也不盖掉还没保存的输入。工具结果告诉模型改了什么，前端在回复上只显示「⚙️ 改了设置」；一轮最多 3 次；模型用不了工具时，提示词让它请用户去设置里改。

### Claude 额度（`quota.rs`）

5 小时和每周两个窗口用掉的比例，两个来源，都可能没有；后端原样把两边最后的数字（`{ desktop, cli }`）发给主窗口，由 `ui/quota.js` 的 `quotaWindow` 按当前时间合起来（`pet.js` 调它）：每个窗口取较新的数字，重置时间只有终端给，过了就不再用；终端报过的重置时间已经过了、而手上的数字比它早，就当窗口已重置（0%，「已重置」）。

- 桌面版：`<数据目录>\plan-usage-history.json`（数据目录同 `desktop_sessions.rs`），`{"version":2,"samples":[{"t":毫秒,"org":..,"u":{"fh":5 小时 %,"sd":每周 %,..}}]}`，桌面版开着时每次拿到用量就追加一条（至少隔 4.5 分钟，平常 5～15 分钟），只有百分比。用 `notify` 监听数据目录（不递归），文件变了才读最后一条。同时监听新数据目录会出现的地方（`Claude-Data`，它还没有时是 `%LOCALAPPDATA%`；`%APPDATA%`，都不递归），桌宠启动后才装、才第一次运行的桌面版建出数据目录时，`rewatch` 把它加进来（在另开的线程里，不在 notify 的回调线程里加）。只认新建、改名进来的事件：已有的目录里每写一个文件，父目录的监听也会报一次它「改了」。曾试过从用量的起落推算重置时间，每周的重置并不规律，所以不推算。这是桌面版的内部格式，读不到就当没有。
- 终端：Claude Code 把 `rate_limits.{five_hour,seven_day}.{used_percentage,resets_at（秒）}` 交给 `statusLine` 命令（Pro / Max 才有，会话第一次回复之后才有，窗口过了重置时间就不带了）。桌面版和 IDE 扩展以 `--output-format stream-json` 无界面模式跑 Claude Code，不跑状态栏。设置里的开关（`install` / `uninstall`，状态读 settings.json，不存在配置里）把 `statusLine` 换成 `bash '<~/.clawd-pet/statusline.sh>'`，原来的 `statusLine` 对象存进 `~/.clawd-pet/statusline-original.json`，`padding`、`refreshInterval` 等原样留在新的里；认 `command` 里有 `.clawd-pet/statusline.sh` 的为自己的。中继脚本把原来的命令写成单引号字符串，`eval` 它，输入用 here-string 给；转发用 bash 的 `/dev/tcp` 在后台子 shell 里发 `POST /clawd-pet/status`：Windows 上连一个没人监听的本地端口要约 2 秒才被拒绝，不能让状态栏等它，而 Git Bash 里每起一个进程都要时间，所以除了后台那个子 shell 不起别的进程。`Content-Length` 在 `LC_ALL=C` 下取 `${#input}`，是字节数。中继只能在 Git Bash 里跑，找不到 Git Bash（`CLAUDE_CODE_GIT_BASH_PATH`、PATH 里 git 的同级 `bin\bash.exe`、常见安装位置）就拒绝安装。
- `/clawd-pet/status` 只取 `rate_limits`，其余（cwd、transcript 路径等）不看；数字变了才写 `~/.clawd-pet/quota.json`；数字没变时，比文件里的时间新出 10 分钟（`RESAVE_MS`）也写一次，重启后才不会把刚确认过的数字当成旧的。
- 前端：窗口合并、变旧、提醒档位这些不碰页面的算法在 `ui/quota.js`（`tests/quota.test.mjs`），`pet.js` 只管画和提醒。状态标签左边两条 10 格的像素条（`#quota`），悬停显示 `#quota-card`。只在 Claude 开着时显示（`checkClaudeOpen` 算 `claudeOpen`）：桌面版主进程在跑（启动时用 `claude_running` 问一次，等它回来期间来过 `claude-open` / `claude-quit` 就不用它的回答，之后跟着这两个事件；`sysmon::claude_app` 找到还没跟着的进程会顺手跟上，退出时才有 `claude-quit`），或者还有会话（`render` 里每次看一眼；桌面版的也算，可能没跟踪到它的进程），或者终端的状态栏 40 分钟内报过数字（只开状态栏中继、没装 hook 的也看得到；到时由 `renderQuota` 的定时器再看一遍）。关着时也不提醒。40 分钟没更新变灰，24 小时没有就不显示；数字会自己变旧、窗口会自己重置，所以 `renderQuota` 只设一个到下一个变化时刻的 `setTimeout`，不轮询。到 80%、95% 各提醒一次（`ANIMS.quotaNear` / `quotaOut`，记在 `localStorage` 的 `quotaWarned`，回到 50% 以下清零）。

### 前端（`ui/`）

- `anims.js` 是「剧本」：全部用 `window.XXX = ...` 定义成全局（`ANIMS`、`LIFE`、`ROUTINE`、`MOODS`、`SYS_EVENTS` 等），按 slug 引用 clawd-400 的动画。`scripts/gen-triggers.mjs` 用 `node:vm` 执行这个文件来读取这些全局，所以它必须保持为普通脚本，不能改成 ES module。
- `markdown.js` 定义 `window.renderMarkdown`，把聊天回复画成 HTML（回复每打出几个字就重画一次，`pet.js` 的 `drawBlocks` 只换掉从第一个变了的块往后的部分，表格、公式的横向滚动和正被按下的链接才不会每帧被换掉）。它先转义全部文字，只输出自己拼的标签：回复可能转述网页内容，不能把模型的 HTML 放进页面（页面能调后端命令）。链接只放行 http(s) 和 mailto，点击走 `open_link` 用默认浏览器打开（后端再解析一遍：http(s) 要有 host，mailto 只留 `subject` / `body` 的原文；`ShellExecuteW` 在另开的线程里调，不卡主线程）；图片只画成链接，不加载（加载远程图片能把内容带出去）。`**粗体**` 用宽松匹配，挨着中文标点也能闭合。公式交给 `ui/vendor/katex/katex.min.js`（从 npm 的 katex 0.19.1 包原样复制，带 LICENSE），第一次遇到公式才插 `<script>` 加载，输出 MathML，不需要 KaTeX 的样式和字体；加载完回调重画那条回复。
- 有的模型把思考写在回复正文里（`<think>…</think>` 等，`ai.rs` 的 `THOUGHT_TAGS`），`Speaker` 用 `Thoughts` 在流里去掉，两种协议都过它；只认每一轮正文开头的标签，回复里提到标签不受影响。聊天模板把开头的 `<think>` 放进提示词时，正文里只有一个 `</think>`，到那时这一轮已经显示了，所以发 `ai { kind: "unsay" }`（`text` 是去掉这一轮后的全文）让前端收回。回复谈到标签时多半写在代码里，所以落单的 `</think>` 紧跟在反引号后、在代码块里，或者前面在反引号里写过开标签时，当正文（`talks_of_tags`）；思考里用平常的话提到标签，仍算思考。往模型回传的同一轮 assistant 消息仍带原文（MiniMax 这类要求带回思考）；`complete` 返回的是去掉思考后的文字。
- 上网的每一次（服务商自带的搜索、打开用户发的链接、Exa 搜索和读网页）都发 `ai { kind: "web-start" }`，回来时发 `web-done` / `web-fail`，`text` 是 `search` / `link` / `read`。服务商自带的搜索没有结束信号，以模型接着写字或这一轮结束为准（`Speaker::settle`）；只在事后露出痕迹的（智谱的 `web_search`、引用）每轮算一次（`marked`）。前端按次数标「搜第 N 次…」「搜了 N 次」，有搜索在进行时 `chatSlug` 播 `ANIMS.chatSearch` / `chatRead`。
- 推理档位：服务商的 `reasoning` 按模型名前缀给档位，空列表是这些模型没什么可设的（服务商写明不能调的，比如 Sonnet 4.5、Haiku 4.5 这类旧 Claude，单独写一条空的放在兜底前面）；服务商没提到的模型走兜底的 `any(...)`，给 `GENERIC`（低中高，`guess` 为 true，设置页据此显示「没写能调哪几档」的提示；档位连同选它时的模型存在 `reasoningModel`，这类模型只有对得上才发，免得把给别的模型选的、或者旧配置里留着的档位发过去），服务商根本没有推理开关的（混元）`reasoning` 整个为空。设置页把档位一律显示成中文（`LEVEL_NAMES`，1k / 4k / 16k 显示为低中高，数字在悬停提示里），送给接口的仍是原值。记忆整理（`complete`）只用服务商写明的档位（`levels_for`）。设置页的「试一下」调 `ai_test`，和 `ai_models` 一样只用已保存的配置，并且和聊天一样带用户选的档位（`ask`，不走 `complete` 的最低档），档位不被接受时在这里就能看出来。
- `tauri.conf.json` 设了 CSP：脚本只能是 `ui/` 里的文件（不能写内联 `<script>` 或 `onclick=` 这类属性），图片只能是本地、`data:` 和 `blob:`，样式可以内联。加新的外部资源前先改 CSP。
- 聊天气泡的尺寸由弹簧控制，目标是 `.body` 的尺寸加上卡片两侧的边框（`CARD_BORDER`）。少算边框的话卡片比内容小，能被滚动（输入法、光标会把它滚上去），停下后橙色底就够不到卡片底部。
- `pet.js` 是状态机：
  - 此刻该演哪个动画由 `ui/slug.js` 的纯函数 `pickSlug` 按优先级决定（拖动 > 权限请求 > 躲边 > 强制的单次动画 > 聊天 > 会话 > 单次动画 > 睡觉 > 看鼠标 / 待机；不强制的单次动画只在没有会话忙时演），`pet.js` 的 `desiredSlug` 把当前状态交给它；改优先级时改它和 `tests/pick-slug.test.mjs`。
  - 多会话状态，忙碌程度 waiting > compacting > working > thinking。
  - 空闲生活：场景由一串动画步骤组成，场景之间按活跃度休息，九个作息时段调整各类活动的权重。
  - 情绪（`feel(name, minutes)`）、睡眠、互动、气泡。
- 每个动画在 manifest 里有 `top` 字段（画面最高像素占高度的比例），渲染时写进 CSS 变量 `--content-top`，用来把气泡放在画面正上方。
- 素材是 40×40 的像素画（clawd-400 里是放大 12 倍的 480×480，导入时缩回去；不是整数倍放大的图会原样保留）。显示它们的 `<img>` 都要写固定宽高和 `image-rendering: pixelated`。
- 安静一小时：菜单项由 `main.rs` 的 `QUIET_UNTIL` 记着（不存盘），切换时发 `quiet` 给主窗口，到点由一个线程刷新托盘菜单的文字。前端 `quiet()` 期间不调 `idleLife`，`reactTo`、早晚安、`familyDone` 的提示和庆祝、长任务的咖啡休息、头顶的 `speech` 都跳过（开始安静时 `cancelLife` 停掉正在演的场景；会话在安静中停下时 `familyDone` 清掉它的 `speech`，免得结束后以「还在干活」的样子冒出来）；额度提醒等安静结束再说（`warnQuota` 不记已提醒，`setQuiet(0)` 时重画一遍）；权限请求和问题卡、出错的提示照常。托盘菜单只在切换和到点时重建，所以只写「不用安静了」，右键菜单每次重建，带还剩几分钟。
- 请求提示音（`permSound`，默认关）：`permission-request` 到来、窗口显示、不在安静中时调 `chime`，后端用 `PlaySoundW` 放声音方案里的 `Notification.Default`（`SND_NODEFAULT`：方案里关掉了就不响）。
- 单击先给 `#sprite` 加 `.squish`（0.18 秒的回弹），点击的反应要等 `CLICK_SETTLE_MS` 确认不是双击才播。
- 隐藏时暂停：WebView2 对隐藏的窗口照样渲染，所以收到 `shown: false` 后 `setShown` 会停掉 `tick`、撤下 `sprite` 的 `src`；会话状态照常跟踪，显示时恢复。

### 改了行为就要同步 `docs/triggers.html`

`docs/triggers.html` 提交在仓库里。`gen-triggers.mjs` 里有手写的说明表（`MOOD_INFO`、`SYS_INFO`、各个 `row({ how: ... })` 文案），里面写着时长、阈值这类数字。改了 `pet.js` 的时长或触发条件、或者改了 `anims.js` 之后，要更新这些文案，再跑 `npm run triggers`。

### 窗口和鼠标穿透（`main.rs`）

- 主窗口透明、置顶、整体默认鼠标穿透。前端用 `set_hit_rects` 上报可点区域（小螃蟹、气泡）。后台线程读光标位置来切换 `set_ignore_cursor_events`：光标在附近时每 40 ms 一次，远时每 200 ms 一次。
- 屏幕边缘（`edges.rs`）：
  - `set_hit_rects` 同时带上 `body`（`#pet-hit` 的位置）。窗口被子类化，在 `WM_MOVING` 里改系统要移到的位置：小螃蟹的身体（只有身体）不出光标所在显示器的工作区，窗口的其余部分可以出去（`settle`）。所以拖到边上就停住，而不是松手后再弹回来，往上也能一直拖到屏幕顶。拖动中窗口顶边可以出屏幕，但松手时系统拖动循环收尾（`WM_EXITSIZEMOVE` 之前）会把顶边出了屏幕的窗口挪回来：tao 给无边框窗口也留着 `WS_CAPTION`，系统要让标题栏露在屏幕上。所以 `WM_MOVING` 记下最后定下的顶边（`DRAGGED`），拖动循环里的 `WM_WINDOWPOSCHANGING` 要把窗口往下挪、而这个顶边又在所在显示器工作区的顶边之上时，就改回这个高度；按 Esc 取消拖动、换 DPI 时的挪动不拦。
  - 不经过拖动的移动由 `fit` 挪回来：身体位置变了（`set_body`，改大小、开关聊天后页面会报新的身体位置，所以 `resize_anchored` 自己不调 `fit`：那时 `BODY` 还是旧布局的）、DPI 变了（子类里在 `DefSubclassProc` 之后处理 `WM_DPICHANGED`，tao 那时才把窗口挪到位；不要放进 `ScaleFactorChanged` 或 `Resized`）、显示器或任务栏变了。
  - 窗口从上到下是：气泡的地方（`bubble_room`：`BUBBLE_SPACE`，开着 AI 聊天再加 `CHAT_SPACE`）、小螃蟹、状态标签（`LABEL_SPACE`）、再一份同样大的气泡的地方（CSS 的 `--below`）。宽度取 `window_size` 里的公式：小螃蟹的身体顶着屏幕左右边时，留在屏幕上的部分（身体加上靠里那一半）也有 `ROOM_WIDTH`（最宽的气泡、状态标签 300 px 加两边留白），所以靠边时它们不用变窄。窗口里小螃蟹的位置不在底部，凡是要「小螃蟹在屏幕哪儿」的地方（启动时看它在不在屏幕上、全屏让开、聊天看屏幕）用 `on_pet`，改大小时按脚底锚定（`feet`）。配置里的 `width` 记着存 `x` 时的窗口宽度，窗口宽度变了（比如老版本存的）启动时按差值的一半挪，小螃蟹留在原处。
  - 靠边、靠上下时窗口有一部分在屏幕外。`edges` 事件告诉前端每边各有多少（逻辑像素，只在变了时发；页面启动时用 `get_edges` 取一次），前端写进 CSS 变量 `--off-*`：气泡区、聊天栏缩进能看见的部分。状态标签宽度不随靠边变（最多 300 px），`placeStatus` 把它放在小螃蟹正下方，放不下就贴着屏幕边停住，小螃蟹可以接着往边上走；拖到任务栏上时它抬高到脚上。`placeBubble` 把气泡尽量放在小螃蟹正上方，尾巴位置（`--tail-x`）跟着算；聊天栏由 `fitChat` 定位，`placeX` 按小螃蟹在栏里的位置（`petX`，不一定是栏的正中）放尾巴。
  - 上面放不下就放下面（`pickSide`）：气泡（`#bubble-area`）和聊天栏（`#chat`）默认在小螃蟹上方；屏幕上留在上方的部分装不下它们完整的高度（气泡按 `max-height: none` 量，聊天按各条的 `nh` 加起来），而下方的更多时，加 `.below` 换到状态标签下面，往下长，尾巴朝上（聊天的 `frame` 里位移和缩放原点跟着反过来）。换回上方要多留 `FLIP_SLACK` 的余量，免得内容或脚下的动画一变就来回跳；换边时先关掉过渡，不从小螃蟹身上滑过去。
- 躲到屏幕边上（edge peek，也在 `edges.rs`）：
  - `PEEK` 记着躲在哪一侧，以及屏幕边缘切在窗口的哪里（`cut`，离窗口左边的逻辑像素）。切在哪由页面定：缩着、悬停按 `PEEK_CUT`（精灵 40 列里露出几列，帧是按这个画的），完全出来时切在 `#pet-hit` 的边上。页面每次 `queueHitRects` 时调 `syncPeek`，`cut` 变了才在最近一次 `set_hit_rects` 之后（`hitDone`）调 `set_peek`，发之前再看一眼它还是不是最新的、页面还躲不躲着（后端要先知道身体在哪才判断得了能不能躲；万一 `BODY` 还是 None，`peek` 先记下这一侧和 `cut`、返回 true，等 `set_body` 的 `fit` 来判断）；`set_peek` 返回 false 时后端已经清掉 `PEEK`、滑回屏幕里，页面也跟着不躲；后端用 `slide` 在另一个线程里分 12 步滑过去（`SLIDE` 计数，新的滑动、拖动、`fit` 都会让旧的停下）。
  - 只有那一侧外面没有别的显示器、工作区边就是显示器边（没有任务栏）时才能躲（`open`）。菜单项一直可点（托盘菜单在页面报身体之前就建好，之后也不是每次挪动都重建），点了由后端当场算出近的那一侧发 `peek` 给页面，页面再调 `set_peek`；两侧都不能躲就发 `peek-none`，页面说一句。`fit` 在显示器、任务栏、DPI 变了时按 `cut` 重新放好；那一侧不能躲了就清掉 `PEEK`，发 `peek: null`。
  - 拖动时 `WM_MOVING` 里看系统要放的位置：身子出了某侧工作区三成以上、那一侧能躲，就发 `peek-push`，页面松手时躲过去。`drag_started` 会清掉 `PEEK`（拖开就不躲了），并改配置。
  - `config.peek` 记住躲在哪一侧，和 `x` / `y` 一样归窗口所有（`apply_config` 保留当前值）。启动时 `edges::restore` 先记下这一侧、不带 `cut`，这时 `fit` 不动窗口，等页面调 `set_peek`。
  - 页面：有权限请求、提示、完成的那句话、聊天、拖动时完全出来（`peekOut`），其他时候缩着，播 `ANIMS.peek`，干活中的那行进度气泡不画，`#status` 由 `placeStatus` 贴到露出来的一侧。`renderBubble` 发现该出来或该缩回时调 `render`。
  - 悬停滑出来要 `mouseenter` 和 `gaze.near` 都成立：光标一下甩开时，窗口可能先变成鼠标穿透、页面收不到 `mouseleave`，`:hover` 就一直留着。
- 眼睛跟着鼠标（`gaze.rs`）：鼠标穿透的那个轮询线程顺便按 `edges::body()` 算光标在眼睛的哪个方向（0 正对、1–8 从上开始顺时针，和 `ANIMS.gaze` 的顺序一致）、离得够不够近，变了才发 `gaze`。后端一靠近就报，3 秒的延迟（`GAZE_DELAY_MS`）和离开后的 1.5 秒（`GAZE_LINGER_MS`）都在 `pet.js` 里算。页面只在光标停够 3 秒、又本该播 `idleBase` 的时候换成看鼠标的帧，所以别的动画、忙、睡觉、聊天、躲边都优先；窗口隐藏时 `cursor_in` 返回 None，不发。
- 全屏让开（`step_aside`）：
  - 判定：前台窗口铺满小螃蟹所在的显示器、没有标题栏、不是 explorer，也不在例外名单里。
  - 显示和隐藏一律走 `sysmon::set_shown`（原生 `ShowWindow`），不要用 `w.hide()` / `w.show()`。那两个会改掉用户自己选择的显示状态，`show()` 还会抢走焦点；而且混用会让 tao 记录的可见状态跟实际不一致。
- 凡是显示或隐藏主窗口的地方（`step_aside`、`toggle_visible`），之后都要调 `tell_shown` 通知前端，否则隐藏期间页面还在全速渲染。
- 设置窗口用 `decorations(false)`，页面自己画标题栏。它要在新线程里创建：在主线程的事件回调里直接创建会死锁。
- WebView2 启动参数写在 `tauri.conf.json` 主窗口的 `additionalBrowserArgs` 里：
  - `--disable-gpu --in-process-gpu` 改用软件渲染、去掉 GPU 进程，内存少约 20 MB，代价是多占 1～2% 单核 CPU。
  - 设了这个字段就会替换 wry 的默认参数，所以 `--disable-features=msWebOOUI,...` 要一起保留。
  - 共用同一个数据目录的 WebView 启动参数必须一致，所以 `show_settings` 从主窗口的配置里读同一组参数；不要给设置窗口另写一份。

### 系统联动（`sysmon.rs`、`git.rs`）

原则是事件驱动，尽量不轮询；之前每 3 秒调一次 `SHQueryRecycleBinW` 就是 CPU 占用的大头。

| 什么 | 怎么来的 |
|---|---|
| 前台窗口切换、进出全屏 | `SetWinEventHook`，再把一个隐形窗口注册成 appbar，接收 `ABN_FULLSCREENAPP`；150 ms 去抖 |
| 文件夹、回收站 | `notify` 文件监听；回收站看各盘 `$Recycle.Bin\<SID>` 里 `$I*` 文件的增减 |
| Git | 设置里的开关在**全局 git 配置**里写入 `trace2.eventTarget` 等 4 项，git 把每条命令写成一个文件放进 `%USERPROFILE%\.clawd-pet\git-trace`（不放在 AppData 里，见上面 MSIX 容器那条；配置还指向旧位置 `%APPDATA%\dev.clawd.pet\git-trace` 时，打开开关会把它改过来）；`git::read` 读完即删，只认用户直接执行且成功的命令 |
| 键鼠空闲、剪贴板序号、网络、电量 | 1 秒一次的轮询线程，只做读一个数的廉价调用 |
| Claude 桌面版启动、退出 | 启动时用进程快照找已经开着的主进程（不算启动）；之后前台窗口属于一个没在跟踪的桌面版主进程（路径在 `WindowsApps\Claude_` 或 `AnthropicClaude` 下，不是 Claude Code 的 `claude.exe`）就是 `claude-open`。跟踪靠一个线程 `WaitForSingleObject` 等进程结束，结束发 `claude-quit`，前端顺带清掉 `claude-desktop` 的会话。会话的 `SessionStart` / `SessionEnd` 本身不播动画（桌面版会自己随时启停会话进程） |

`~/.claude/settings.json` 的 hook、`statusLine` 和全局 git 配置，都只在用户在设置里点开关时才改，不要在代码里或测试时自动写入。例外只有启动时给已装的 hook 补口令（`hooks::upgrade`，见 Claude Code 联动）。

### 错误日志和锁（`log.rs`、`lock.rs`）

- `~/.clawd-pet/clawd-pet.log` 只记错误和 panic，一条一行，时间是 UTC（没有 chrono，`stamp` 自己算日期）。满 512 KB 改名成 `clawd-pet.log.old`（换掉前一个），两个加起来不超过 1 MiB。同一句话 60 秒内再来只计数（最近 32 句各记各的，几样东西轮流出错也一样），它下次再写进去、被挤出这张表或退出时（`log::flush`）补一行「又来了几次」，时间是最后那次，免得每 2 秒重试一次的东西把别的挤掉。panic 也进这张表计数（异步命令里的 panic 会被运行时接住，前端每调一次就再来一次），但只 `try_lock`、不等：表正被占着（panic 出在 `log::error` 里，或出在拿着表的线程上）就直接追加进文件；只留代码名（反引号里只有字母、数字、`:`、`()`、`_` 的，比如 `Option::unwrap()`、`None`），别的反引号段换成 `` `…` ``，带引号的单个字符换成 `'…'`，`value:` 之后的都不要，最多 120 个字（Rust 的 panic 信息会引用出事的值，可能是用户的话）；服务商的报错原文用 `log::outside` 截到 60 个字再记。
- `log::init` 在单实例检查之后、建好数据目录就调，同时装 panic hook（接在默认 hook 前面）。在那之前的错误只进 stderr。
- 失败了就算了的调用（发给窗口的事件、监听文件夹、开关 hook / 状态栏 / git / 自启动、凭据管理器、聊天和记忆整理出错）不再 `let _ =`，改用 `.or_log("做什么")`（`log::OrLog`）或 `log::error`。`memory::write` 自己记失败，走它的（记忆、图鉴、回顾、配置）调用方只管要不要重试。只记哪一步、什么错误，不记 prompt、回复、笔记内容和密钥。
- std 的 `Mutex` 一律用 `.locked()`（`lock::Locked`），不用 `lock().unwrap()`：一个线程拿着锁 panic 了，锁就中毒，`unwrap` 会让之后每个碰它的线程跟着 panic，一个后台线程的 bug 就能拖垮整只桌宠。`#[cfg(windows)] mod imp` 这类子模块要自己 `use crate::lock::Locked;`。

### 更新（`update.rs`）

- 用 `tauri-plugin-updater`（只在 Rust 这边用，不给页面权限），清单是 GitHub Releases 的 `releases/latest/download/latest.json`，安装包下载后先验签。只在 Windows 正式版可用（`available`），开发版不检查。
- 状态（`Phase`：`idle` / `checking` / `latest` / `downloading` / `ready` / `failed`）在 `STATE` 里，每变一次发 `update` 给所有窗口；`check` 发现新版本就接着下载，安装包写进 `~/.clawd-pet/update.bin` 等安装（写不进去才留在内存里；启动时删掉上次留下的），`ready` 之后不再检查。安装时读回来先 `verify`，读不出来或验签不过（文件被截断、被改过）就删掉文件、回到 `idle`，下一次检查重新下载；插件装之前也会再验一次。`autoUpdate` 开着时启动 1 分钟后检查一次，之后每 6 小时一次，在设置里从关打开时（`apply_config`）也马上检查一次；关于页的按钮随时检查、安装。
- 安装：插件运行 NSIS 安装包（`passive`，带 `/UPDATE`）后直接 `std::process::exit`，不走正常退出，所以 `on_before_exit` 调 `save_all`（和托盘的「退出」同一套）先存盘；Tauri 的安装包带 `/R` 才在装完后重新启动程序，插件在 passive 模式下自己会带上（`restart_after_install` 默认开着），不要再用 `installer_arg` 加：自己加的参数排在 `/ARGS` 后面，会变成传给重新启动的程序的参数。安装包装回上次的安装目录（`RestorePreviousInstallLocation` 读注册表）。
- 前端：`pet.js` 收到 `ready` 后，在 `tick` 里看 `updateCalm`（没有忙的会话、请求、单次动画、拖动、聊天，没有气泡，窗口显示着，不在安静中，`autoUpdate` 开着），再问后端 `update_idle`（`update::idle`：记忆没有在合并、做梦或排队等着做，`memory::busy`；设置窗口没开着），都满足才说一句，3 秒后再看一遍 `updateCalm`，变了就不装、等下次；还满足才调 `update_install { auto: true }`，后端再查一遍 `idle`，不空闲回 `"busy"`，前端一分钟后再试；别的失败先 `update_get` 看还是不是这个版本的 `ready`，是才一小时后再试，不是就等下一次检查下载好。关于页的「立即安装」带 `auto: false`，不看这些。隐藏时 `tick` 不跑，所以全屏游戏里不会弹出安装进度条。

### 配置（`config.rs`）

- 结构体带 `#[serde(default, rename_all = "camelCase")]`：新增字段会自动取默认值，改名时用 `#[serde(alias = ...)]` 兼容旧配置。
- 改默认值不会影响已经存在的配置文件。
- `tools/preview/config-dump` 用 `#[path]` 单独编译 `config.rs`，它往外引用的 `crate::` 模块（现在是 `edges::Side` 和 `memory::write`）要在那边垫上，否则预览和 Self-check 的页面截图都跑不起来。
- `set_config` 是设置页的唯一写入口；它会按需重设窗口大小、重建文件监听（`rewatch`），并重新判断全屏让开。
- API 密钥（`secrets.rs`）存在 Windows 凭据管理器里，每个一条普通凭据，名字是 `clawd-pet/<服务商 id>`、`clawd-pet/exa`；用的是 `windows-sys` 的 `CredWriteW` / `CredReadW` / `CredDeleteW` / `CredEnumerateW`，密钥按 UTF-16 存（和 cmdkey 一样）。会改它的 `migrate`、`set`、`rename` 拿着 `VAULT` 锁，写进去再读回来核对之间不会插进别的改动；读写真实凭据管理器的测试也拿一把测试锁一个接一个跑（在 Windows runner 上并行跑时出现过刚写进去就读不到）。
  - 启动时 `secrets::migrate` 把 `config.json` 里还有的 `apiKey` / `exaKey` 写进去、读回来核对，对上了才从配置里删掉再保存（`Config::save` 先写 `.tmp` 再 rename）；存不进去的留在配置里照常用（`secrets::key` 先看配置里的，再看凭据管理器），原因记在 `TROUBLE` 里给设置页看，下次启动再试。这两个字段为空时不写出来。新配置里一个明文都不剩之后，旧位置 `%APPDATA%\dev.clawd.pet\config.json` 里的密钥也删掉（`strip_file`），但只删和凭据管理器里一样的：那边后来填的新密钥别处没有副本，留着。
  - 密钥只发往存它时的地址：`~/.clawd-pet/key-urls.json` 记着服务商 id → 地址（前端写不了这个文件），`ai_key_set` 存密钥时按当时已保存的配置记下（设置页先 `saveNow` 再存密钥），`ai_key_move` 跟着搬；记的是 `ai::key_address`：用户自己填的地址，没填、用内置地址时记空字符串（内置地址在代码里，页面改不了；以后的版本换了某家的默认地址，用户也不用重填密钥）。更早的开发版把内置地址本身记了进去，`load_bindings` 读到这种（服务商仍在用内置地址、记的又正是它，`ai::builtin_bound`）就改写成空字符串。连地址都没有（自定义服务商还没填）时不让存密钥。`ai::target` 发现对不上就报错、不带密钥，报错里写出现在的地址，让用户先看一眼再重填。没记过的（这个功能之前存的）只在启动时 `bind_unbound` 按当时的地址补上，运行中遇到还没记的一律拒发、请用户重填，免得页面先改了配置再触发请求，把密钥绑到它的地址上。Exa 的地址写死在代码里，不管。
  - 前端读不到密钥：`get_config` 和 `config` 事件都过一遍 `secrets::hide`；设置页存回来的配置不带密钥，`apply_config` 用 `secrets::keep` 把配置里原有的放回去。`ai_models` 只用已保存的配置，不收页面传来的（设置页先 `saveNow`）。能调命令的页面用 `set_config` 改掉地址，后端也不会把密钥发过去（见上一条）。设置页只通过 `ai_keys`（每个密钥的最后 4 个字符，短于 12 个字符的不给；以及是不是还在配置里）、`ai_key_set`（空的就是删掉）、`ai_key_move`（旧的「自定义」模板设置变成用户自己的服务商时搬密钥）打交道。
