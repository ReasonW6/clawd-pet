# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Clawd Pet：Tauri 2 桌宠（Rust 后端 + 无构建步骤的原生 HTML/JS 前端），通过 Claude Code 的 HTTP hook 反映会话状态，空闲时按作息自己过日子，并对系统事件做反应。只在 Windows 上开发和测试。界面文字和 README 用中文，代码注释用英文。

## 命令

```bash
npm install
npm run import-assets   # 从 ../clawd-400-src（没有就用 ../clawd-400，或传入的路径）导入动画，生成 manifest.json
npm run dev             # 开发模式
npm run build           # 正式版：src-tauri/target/release/clawd-pet.exe + NSIS 安装包
npm run triggers        # 由 ui/anims.js 重新生成 docs/triggers.html
npm test                # 前端单元测试（tests/*.test.mjs，Node 22 以上）
node --test tests/quota.test.mjs        # 只跑一个文件；加 --test-name-pattern "yellow" 只跑名字对得上的
python docs/readme/make_art.py   # 重新生成 README 配图（要 Pillow 和系统的微软雅黑、Consolas）；没有参数，一跑就全部重画
cd src-tauri && cargo check --release   # 只做类型检查，比 build 快得多
cd src-tauri && cargo fmt
cd src-tauri && cargo clippy --release --all-targets -- -D warnings   # 和 CI 一样，警告也算失败
cd src-tauri && cargo test --release    # cargo test --release thinking 只跑名字里带 thinking 的
python tools/preview/serve.py           # 在浏览器里打开 ui/ 的页面（假后端 tools/preview/mock-tauri.js），不用启动桌宠
```

改完 Rust 跑 fmt、clippy、test；改完 JS 跑 `node --check` 和 `npm test`；CI 每次还会在 `tools/preview/config-dump` 里跑 fmt 和 clippy，动了 `config.rs` 时本地也跑一下。CI、发布、自检（`shoot.py`、`smoke.ps1`）、动画素材和调试 WebView 见 [docs/dev/tooling.md](docs/dev/tooling.md)。

本机运行要知道的：

- 端口 23490 兼作单实例锁：已有一只桌宠在跑时，新启动的（包括 `npm run dev`）会静默退出；`npm run build` 前也要先退出桌宠，否则 exe 被占用。
- 从 Claude 桌面版里启动的进程在它的 MSIX 容器里：对 AppData 和 HKCU 的写入会被重定向，Claude 退出时它们也一起结束。要读写真实的注册表、让桌宠独立运行，用 `explorer.exe <exe 或 .cmd>` 转手启动。所以桌宠的文件都放在 `~/.clawd-pet`，不放 AppData。
- 新克隆的仓库要先 `import-assets`，`ui/assets/clawd/` 不在仓库里。

## 全貌

Rust 只负责「感知」和窗口，所有「演什么」都在前端决定。两边只靠 Tauri 的命令（`main.rs` 的 `generate_handler!`，哪个窗口能调哪些由 `capabilities/` 定）和事件（`pet.js` 启动时的一串 `listen`）来往：

- Claude Code → hook 的 HTTP 请求 → `server.rs`（验口令、去掉正文）→ `hook-event` 事件 → `ui/sessions.js` 改会话状态 → `ui/pet.js` 挑动画、写状态标签。权限请求走 `permission-request`，`pet.js` 画成气泡，答案经命令回到 `server.rs` 里一直挂着的那个请求。
- 系统的动静（截图、断网、前台应用、Git……）→ `sysmon.rs` / `git.rs` → `user-event` → `pet.js`，演什么查 `ui/anims.js`。
- AI 聊天：`ui/chat.js` 调 `ai_chat` → `ai.rs` 请求服务商、跑工具 → 一串 `ai { id, kind, text }` 事件流回来，`chat.js` 边收边画。
- 两个窗口：主窗口（`index.html`）透明、默认鼠标穿透，页面每次变化都要把能点的区域报给后端；设置窗口（`settings.html`）改完交 `set_config`，`config.rs` 存盘，主窗口收到 `config` 事件。
- `sessions.js` 和 `chat.js` 不 `import` `pet.js`，要桌宠做的事都走它传进来的 `pet` 对象。

## 改哪块，先看哪篇

细节（为什么这样做、踩过的坑、Claude Code 和桌面版的内部格式）按主题放在 `docs/dev/`。动手之前先读对应的那篇，改了行为就同步它。

| 改什么 | 看 |
|---|---|
| hook、权限请求和问题卡、口令、会话状态、快捷键审批、桌面版的分支会话、把活交给 Claude、Claude 额度：`server.rs` `server/` `hooks.rs` `token.rs` `transcript.rs` `hotkeys.rs` `desktop_sessions.rs` `claude_app.rs` `handoff.rs` `quota.rs`，`ui/sessions.js` `ui/quota.js` `ui/ask.js` `ui/hotkeys.js` | [claude-code.md](docs/dev/claude-code.md) |
| AI 聊天、提示词、读用户给的文件、看屏幕、推理档位、记忆、API 密钥：`ai.rs` `ai/` `screen.rs` `memory.rs` `memory/` `secrets.rs`，`ui/chat.js` `ui/files.js` `ui/quote.js` `ui/thread.js` `ui/steps.js` `ui/cites.js` `ui/trouble.js` `ui/peek.js` `ui/icons.js` `ui/boxes.js` `ui/markdown.js` `ui/levels.js` `ui/blaze.js` `ui/notes.js` `ui/prompt-parts.js` `ui/address.js`，设置页的 `ui/settings-ai.js` `ui/settings-effort.js` `ui/settings-persona.js` `ui/settings-memory.js` | [ai.md](docs/dev/ai.md) |
| 动画和状态机、前后端的事件、回顾、图鉴：`ui/pet.js` `ui/anims.js` `ui/slug.js` `ui/util.js` `ui/tokens.js` `ui/heat.js` `ui/days.js` `ui/sleep.js`，设置页 `ui/settings.js` 和其余的 `ui/settings-*.js`，`recap.rs` `tokens.rs` `collection.rs` | [pet.md](docs/dev/pet.md) |
| 窗口、鼠标穿透、靠边和躲边、全屏让开、接住拖来的文件、托盘和菜单、退出：`layout.rs` `cursor.rs` `shown.rs` `tray.rs` `quit.rs` `settings_window.rs` `edges.rs` `gaze.rs` `drops.rs` | [window.md](docs/dev/window.md) |
| 启动、共用的状态和改配置、系统联动、日志和锁、文件读写、打开链接和文件、卸载、更新、配置：`main.rs` `state.rs` `shell.rs` `sysmon.rs` `git.rs` `log.rs` `lock.rs` `clock.rs` `store.rs` `update.rs` `config.rs` | [system.md](docs/dev/system.md) |
| CI、发布、预览、动画素材、开机自启（`autostart.rs`） | [tooling.md](docs/dev/tooling.md) |

## 硬规矩

用户的东西：

- `~/.claude/settings.json` 的 hook、`statusLine` 和全局 git 配置，都只在用户在设置里点开关时才改，不要在代码里或测试时自动写入。例外只有两个：启动时给已装的 hook 补口令（`hooks::upgrade`），卸载时把桌宠自己的拿掉（`clean_up`）。只动桌宠自己的条目，从读到写都拿着 `hooks::lock_settings()`。
- prompt、文件内容、回复正文不转发给前端，也不进日志、回顾和记忆的计数。前端要读 hook 的新字段，先加进 `server.rs` 的 `EVENT_FIELDS`。
- API 密钥不给前端，只发往存它时的地址；HTTP 客户端不跟重定向。
- 推理档位只用用户选的，没选就不发；代码里不写死任何一档。
- 提示词只写事实（有哪些工具、什么开着、它记得什么），不写怎么回话：语言、长短、语气、格式只由人设和用户的自定义指令决定。
- 聊天不自己改文件、跑命令，只交给 Claude Code；任务只填进 Claude 的输入框，由用户按发送。它只能读用户给过的文件。

Rust：

- 读写桌宠的文件和 `settings.json` 一律走 `store`（坏掉、读不到的文件不会被默认值盖掉）。
- std 的 `Mutex` 用 `.locked()`，不用 `lock().unwrap()`；失败了就算了的调用用 `.or_log("做什么")`，不写 `let _ =`（`store::write` 自己会记，除外）。
- 事件驱动，尽量不轮询。
- 命令写在它调的那个模块里（`hooks.rs` 的 `hooks_set`、`ai/commands.rs` 这样），`main.rs` 只管启动和注册。加一个命令要改三处：`main.rs` 的 `generate_handler!`、`build.rs` 的 `COMMANDS`，以及调它的那个窗口的 `capabilities/main.json` 或 `settings.json`（`allow-命令名`，下划线换成连字符）；`main.rs` 的测试会核对每个窗口的 capability 正好是它的页面调的那些。
- 配置加字段自动取默认值，改名用 `#[serde(alias = ...)]`；`config.rs` 往外多引用一个 `crate::` 模块，要在 `tools/preview/config-dump` 里垫上。
- 显示、隐藏主窗口走 `sysmon::set_shown` 再 `tell_shown`，不用 `w.hide()` / `w.show()`。唯一的例外是启动时第一次显示用 `w.show()`：tao 要记住窗口是显示的，否则之后任何改窗口标志的调用（比如切鼠标穿透）都会把它藏掉。设置窗口要在新线程里创建。WebView2 参数只写在 `tauri.conf.json` 一处。

前端：

- `anims.js`、`markdown.js` 必须保持为普通脚本，不能改成 ES module（`gen-triggers.mjs` 和测试直接执行 `anims.js`）。`pet.js`、`settings.js` 和它们引的都是 ES module（严格模式）。
- 算法和页面分开：不碰页面的计算放进单独的 ES module（`quota.js`、`thread.js`、`boxes.js` 这类），`tests/` 直接 `import` 来测。
- CSP 只许 `ui/` 里的脚本：不写内联 `<script>`、`onclick=` 这类属性；加外部资源先改 `tauri.conf.json` 的 CSP。模型写的东西不能当 HTML 放进页面，页面能调后端命令。
- 显示素材的 `<img>` 写固定宽高和 `image-rendering: pixelated`（40×40 的像素画）。
- 设置页的按钮只用 `settings.css` 里 `button {}` 上面那段注释写的几种：普通、`.primary`（这一处主要做的事）、`.danger`（删除）、`.ghost`（取消、撤销这类轻的）、`.new`（新建、添加，唯一用虚线的）、`.link`（去别处的，「去申请 ↗」这类，看着是链接）、`.back`（子页面左上角的返回，放在 `.page-head` 里），另有排版用的 `.wide`（和卡片一样宽，放在卡片下面）和 `.icon`（只有图标的小按钮）。
- 设置页说出错了只用两种样子，都是红字前面带红色的「!」：`.error`（卡片里单独一条，放在说的那一行下面）和 `small.bad`（那一行说明里的一句）。别拿普通的灰色说明写错误。
- 改了时长、触发条件或 `anims.js`，要更新 `scripts/gen-triggers.mjs` 里手写的文案，再跑 `npm run triggers`（`docs/triggers.html` 提交在仓库里）。

要一起改的：

- Rust 版本：`rust-toolchain.toml` 和三个工作流里 `dtolnay/rust-toolchain` 下的 `toolchain:`。
- `src-tauri/rustfmt.toml` 和 config-dump 的 `rustfmt.toml`。
- `CLAWD_400_REF`：`self-check.yml`、`release.yml` 和 README「快速开始」里 checkout 的那个提交。
- 版本号：`package.json`、`Cargo.toml`、`tauri.conf.json`。
- `docs/readme/*.gif` 每重新生成一次，仓库历史永久多约 2.4 MB，配图攒在一起改。
