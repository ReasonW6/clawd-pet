# 构建、CI、素材、调试

## CI 和发布

- `.github/workflows/ci.yml`（推到 main、PR 和手动触发；PR 上新的推送会取消旧的运行，main 上的不取消）：Windows 上跑 `node --check`（`ui/`、`scripts/`、`tests/`、`tools/preview/` 的脚本）、`npm test`、`cargo fmt --check`（连同 config-dump）、`cargo clippy -D warnings`、`cargo test`；Ubuntu 上跑 clippy 和 test，编的是各个 `cfg` 里非 Windows 的分支，别处都不编它们，config-dump 的 clippy 也在这里。
- Rust 固定在 1.100.1：本机由仓库根的 `rust-toolchain.toml` 定，CI 由 `dtolnay/rust-toolchain` 的 `toolchain: 1.100.1` 定（三个工作流都有）。两边都写全：文件里写成 `1.100`，rustup 会另装一份不带 clippy 的；工作流写成 `1.100`，出了新的补丁版就装新的，和文件对不上，cargo 用文件里那份，又没有 clippy 和 rustfmt，CI 就挂了（1.100.1 出来时挂过一次）。免得新的 stable 带来新 lint、所有 PR 一起变红，也免得本机过得了、CI 过不了。升级单独开 PR，这几处一起改，顺带修新警告。`Cargo.toml` 的 `rust-version` 是 1.92（tauri 2.13、rfd 0.18 要求的最低版本），clippy 的 `incompatible_msrv` 据此查用了更新的 API 没有。config-dump 有自己的 `rustfmt.toml`，和 `src-tauri/rustfmt.toml` 一样（它经 `#[path]` 也格式化 config.rs），改一个要同步另一个。
- `.github/workflows/self-check.yml`（PR 和手动触发，只改 Markdown 和 `docs/` 的 PR 不跑）跑 `smoke.ps1` 和 `shoot.py`：Windows 上 `tauri build --no-bundle` 后跑 `smoke.ps1`（桌宠有 `~/.clawd-pet/hook-token` 时带上 `X-Clawd-Token`）；Ubuntu 上跑 `shoot.py`。截图作为 artifact 上传，Windows 的截图同时以 base64 写进作业日志（给拿不到 artifact 存储的地方用）。素材都来自 clawd-400 的固定提交（`self-check.yml` 里的 `CLAWD_400_REF`，升级素材时改它）：Windows 只导入它的 GIF 和 manifest，不跑渲染引擎，桌宠自己的动画（`git_*`、`cc_*`）会缺；Ubuntu 和发版一样完整导入（装 Pillow，用克隆里的引擎跑 `render-scenes.py`），场景渲染出错、主题没归进 `CATEGORIES`、slug 重复都在这里红，导入后再跑 `gen-triggers.mjs`，`docs/triggers.html` 和提交的不一样（`anims.js` 改了没重新生成，或引用了不存在的 slug）也算失败。
- `.github/workflows/release.yml`（推 `v*` 标签时）分四个作业：`check` 核对标签和 `package.json`、`Cargo.toml`、`tauri.conf.json` 三处版本号一样，且标签指的提交在 main 上；`ci` 把 `ci.yml` 整个跑一遍（它带 `workflow_call`）；`build` 用固定提交的 clawd-400 克隆完整导入动画（连桌宠自己的 `scenes/` 一起渲染），像 `npm run build` 那样打出不签名的安装包，作为 artifact 交出去；`publish` 等前三个都过了，把安装包改名成不带空格的 `clawd-pet_<版本>_x64-setup.exe`，用 `tauri signer sign --app-version <版本>` 签名（和 `tauri build` 打开 `createUpdaterArtifacts` 时签的一样），连同 `.sig` 和手写的 `latest.json`（`notes` 是标签说明，签名过的标签去掉末尾的 PGP / SSH 签名）建成草稿 Release（`--draft`：桌宠只认已发布的，人先装一遍试过再在 GitHub 上发布）。发版说明在 `check` 里读（那里有 token，checkout 只留下轻量标签时能把标签对象取回来，仓库是私有的也行），作为 artifact 交给 `publish`。标签名经 `env:` 传进脚本，不直接拼进去。签名私钥在 Actions secret `TAURI_SIGNING_PRIVATE_KEY`（最好放在 `release` 环境里，见下），公钥是 `tauri.conf.json` 的 `plugins.updater.pubkey`；`CLAWD_400_REF` 和 `self-check.yml` 的要一起改。
- 发版的供应链防护：这把私钥能给所有开着自动更新的桌宠推任意安装包，所以跑整棵依赖树（npm、cargo 和它们的构建脚本、pip、clawd-400 的引擎）的 `build` 只有只读权限、拿不到私钥；私钥只在 `publish` 的签名那一步出现，那个作业只装 Tauri CLI（`npm ci --ignore-scripts`），不跑别的依赖。工作流默认没有权限（`permissions: {}`），每个作业自己要；所有 checkout 都是 `persist-credentials: false`，不把 token 留在 `.git/config`；Windows 的 pwsh 不会因程序失败而停，每条命令后面查 `$LASTEXITCODE`，Tauri CLI 用 `npm exec --no --` 只从 `node_modules` 取。第三方 action（`dtolnay/rust-toolchain`、`Swatinem/rust-cache`、`taiki-e/install-action`）固定到提交，后面注释写着版本；GitHub 自己的 `actions/*` 用大版本标签。pip 只装 `.github/requirements.txt`：固定版本的 Pillow，带哈希（`--require-hashes`，pip 只装哈希在列表里的文件；手写时是 runner 用的两个 wheel 的，Dependabot 升级时可能把新版本所有文件的都列上），升级时连哈希一起换。
- 私钥放进 `release` 环境（要仓库主人在 GitHub 上手动做一次，工作流改不了仓库设置）：`publish` 写着 `environment: release`，第一次运行时 GitHub 会自动建一个没有任何限制的同名环境，取 secret 时找不到环境里的就退回仓库级的，所以挪之前照常能发版，但别的分支上随便加一个工作流也读得到私钥。挪法：Settings → Environments → `release`（没有就 New environment），Deployment branches and tags 选 Selected branches and tags，加一条 Tag 规则 `v*`；在这个环境里新建 `TAURI_SIGNING_PRIVATE_KEY`（有密码再加 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`），值和仓库级的一样；确认之后到 Settings → Secrets and variables → Actions 删掉仓库级的这两个，不删的话别的分支照样读得到。
- 光有 `v*` 规则还不够：环境只看 ref 的名字，有推送权限的人（或漏出去的可写 token）可以在任何没合并的提交上推一个 `v9.9.9`，那个提交里的 `release.yml` 可以是删掉了「标签在 main 上」检查的版本，它照样进得了 `release` 环境、拿得到私钥。所以再做下面至少一样（推荐两样都做，都在仓库设置里，工作流不用改）：环境上勾 **Required reviewers** 加上自己，每次签名都要人点一下批准（公开仓库免费）；或者 Settings → Rules → Rulesets 新建一条规则集，目标选 Tag、匹配 `v*`，只允许自己创建、更新和删除这类标签。这两样防的是别的有写权限的人和他们的 token；仓库主人自己的 token 漏了两样都挡不住（规则集的绕过名单里有主人，批准也能用这个 token 经 REST 点掉），只能赶紧吊销。点批准之前看一眼这次运行的提交是不是 main 上的，不然审批就是走过场。
- 这些防的是私钥被偷，防不了 `build` 被某个依赖塞了东西：那样打出来的安装包 `publish` 一样会签。真正兜底的是草稿加人先装一遍，签过名不等于安全，别跳过试装直接发布。
- `.github/workflows/audit.yml`：两份 `Cargo.lock`（`src-tauri/`、`tools/preview/config-dump/`）变了、推到 main 和每周一跑 `cargo audit`，查 RustSec 公告。`.github/dependabot.yml` 每月为 cargo（两份）、npm（`@tauri-apps/cli`，只提补丁版）、pip（`.github/requirements.txt` 的 Pillow，连哈希一起换）和 GitHub Actions 提更新 PR（cargo 和 Actions 兼容的小版本合成一个），走 CI 和审查；tauri 的 crate 和 `@tauri-apps/cli` 要同一个小版本：crate 的新小版本随 Rust 那组 Dependabot PR 自动来，在那个 PR 里手动把 CLI 升到同一个小版本。

## 测试和预览

```bash
xvfb-run -a python3 tools/preview/shoot.py <目录> [场景...]   # Linux 上用 WebKitGTK 打开 ui/ 的页面，演几个场景各截一张图
pwsh tools/windows/smoke.ps1 -Exe src-tauri/target/release/clawd-pet.exe -Out <目录>   # 启动构建好的 exe，往 23490 端口发几个 hook 事件，每步截一张桌面（截之前查一下标题为 Clawd Pet 的主窗口显示着，没显示就失败），并检查权限请求在 Stop 时被放掉
```

- `smoke.ps1` 在已有桌宠在跑时拒绝开始；本机跑会像真会话一样往 `~/.clawd-pet` 的回顾、图鉴里记一笔，平常交给 CI 跑。
- `tools/preview/`：`serve.py` 把 ui/ 当网页伺服，在页面脚本前插入 `mock-tauri.js`（命令答默认值，默认配置由 `config-dump` 从 `config.rs` 生成，事件用 `__preview.emit` 发）。每个回应都带 `Cache-Control: no-store`，改完刷新就是新的，不会留着旧脚本。服务商、人设是 `ai/` 里的静态数据，离开 Tauri 编不了，假后端只给一份占位的；提示词由 `serve.py` 直接送出 `ai/prompts.md`，`mock-tauri.js` 照 `prompts.rs` 的写法读。WebKitGTK 不是 WebView2，字体和细节会有出入；窗口最窄约 447 像素，主窗口截图比真实的 340 宽。
- lint 是 rustfmt（`src-tauri/rustfmt.toml`：行宽 140，尽量少折行）和 clippy，警告也算失败。单元测试写在各模块自己的 `mod tests` 里（`ai`、`collection`、`gaze`、`hotkeys`、`memory`、`quota`、`recap`、`secrets`、`store` 等），`secrets` 读写凭据管理器的那组只在 Windows 上编，其余在 Linux 上也能跑。加 `--release` 是为了和 `cargo check --release`、`npm run build` 走同一套配置，不用再编一遍 debug 版的依赖。`secrets` 的测试读写开发机真实的凭据管理器（`clawd-pet/test-<pid>-*`，测试结束时删掉，失败也删）。前端的测试用 `node:test`，放在 `tests/*.test.mjs`，`npm test` 跑（不用装依赖）；被测的是 `ui/` 里不碰页面的 ES module（`slug.js`、`quota.js`、`sessions.js`、`thread.js`、`files.js`、`steps.js`、`cites.js`、`trouble.js`、`boxes.js`、`tokens.js`、`heat.js`、`levels.js`、`blaze.js`、`days.js`、`sleep.js`、`hotkeys.js`、`ask.js`、`notes.js`、`prompt-parts.js`、`address.js`，还有 `peek.js` 里算位置的部分），测试直接 `import`；`markdown.js` 是普通脚本，`cites.test.mjs`、`markdown.test.mjs` 和 `markdown-safety.test.mjs` 给它一个假的 `window` 执行（后者连 KaTeX 一起载入，拿一批对抗输入查模型写的东西变不成 HTML）；`anims.js` 也是普通脚本，`sessions.test.mjs` 和 `holidays.test.mjs` 同样用 `node:vm` 执行它（后者查农历节日表至少写到今年之后两年，过期了 CI 会红）。改完 JS 至少跑一下 `node --check` 和 `npm test`。验证方式主要是 fmt、clippy、单元测试，加上实际运行。

## 动画素材

- `docs/readme/*.gif` 提交在仓库里，四张约 2.4 MB，每重新生成一次历史里就永久多一份，改配图时尽量攒在一起改。
- `ui/assets/clawd/` 被 gitignore，是生成物；新克隆的仓库要先有素材来源并跑 `import-assets`，否则前端和 `npm run triggers` 都会缺 `manifest.json`。
- 素材来源有两种，manifest 格式不同，`import-assets` 都能读：
  - `../clawd-400-src`：clawd-400 仓库的克隆。动画是 `scenes/*.py` 里的场景代码，在那里改完跑 `python generate.py` 重写 `gifs/` 和 `manifest.json`（几秒钟，结果是确定的），再回来 `import-assets`。修改动画走这条路，步骤见 README「修改动画」。
  - `../clawd-400`：预览网站下载的打包版，只能导入。
  - 桌宠自己的动画（`git_*`、`cc_*`、拖动的 `lift_*` / `drag_*` / `drop_*`、登场离场的 `in_*` / `out_*`，以及爱好、音乐、家务、作息、心情、方块世界、战术射击这些生活场景）在本仓库 `scenes/*.py`，写法同 clawd-400 的场景，一个文件一个主题，每个主题归进图鉴的哪一类写在 `import-assets.mjs` 的 `CATEGORIES`（没写的导入时报错；`video`、`summer` 这两个主题里什么都有，个别动画按 slug 另外归类，见 `ELSEWHERE`）。下划线开头的文件（`_common.py`、`_stage.py`）是几个场景文件共用的画法，不是主题：`render-scenes.py` 跳过它们，并把 `scenes/` 放进 `sys.path`，场景文件 `from _common import ...`；场景文件之间不要互相 import（会把对方的动画再注册一遍）。要写汉字用 `_common.py` 的 `hanzi` / `board`（`HANZI` 里手画的 12×12 字形，新字加在那里），不用 clawd-400 的 `P.cjk` / `P.sign`：它们读 `C:/Windows/Fonts/simsun.ttc`，在别的系统上渲染会直接报错。clawd-400 里不要的动画列在 `import-assets.mjs` 的 `LEFT_OUT`（现在是被登场取代的 `emo_nihao`）。来源是克隆时，`import-assets` 先调 `python scripts/render-scenes.py` 用克隆里的引擎渲染它们（输出到系统临时目录），再和 400 个一起导入；slug 重复会报错。用打包版导入时它们会缺失。改完用 `python ../clawd-400-src/render.py scenes/x.py --out <目录> --sheet` 看逐帧拼图，`lint.py` 查画风。
  - 动画时长 `ms` 从 GIF 实际播放的帧算，不用源 manifest 里的数字。

## 本机运行和调试

- 端口 23490 兼作单实例锁：已有一只桌宠在跑时，新启动的实例（包括 `npm run dev`）会静默退出。`npm run build` 前也要先退出桌宠，否则 exe 被占用。开发版和正式版共用同一份配置 `%USERPROFILE%\.clawd-pet\config.json`。
- 开机自启只在正式版可用，注册表值 `HKCU\...\Run\ClawdPet` 指向构建出来的 exe。
- Claude 桌面版是 MSIX 打包应用，从 Claude Code 里启动的进程（`npm run dev`、直接运行 exe、运行安装包）都在它的容器里：
  - 对 `%APPDATA%`、`%LOCALAPPDATA%` 和 HKCU 的写入被重定向到 `%LOCALAPPDATA%\Packages\Claude_pzs8sxrjxfjjc\LocalCache` 和 Claude 的私有注册表，读到的也是合并后的视图。自启动和卸载登记也会只写进虚拟注册表。用户目录本身和 `%TEMP%` 是共享的，所以配置和 git-trace 都放在 `~/.clawd-pet` 下，不放进 AppData。
  - Claude 退出时，这些进程会被一起结束。
  - Windows 凭据管理器不被重定向：容器里外读写的是同一份（实测过：容器里用 cmdkey 写的凭据，`explorer.exe` 转手启动的进程读得到，反过来也一样），所以开发版和正式版看到的是同一组 API 密钥。
  - 要让桌宠独立运行，或者读写真实的配置和注册表，用 `explorer.exe <exe 或 .cmd>` 转手启动。
- 调试 WebView：启动前设置环境变量 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`，然后用 `http://127.0.0.1:9223/json` 列出页面，通过 CDP 执行 JS、截图（主窗口和设置窗口各是一个 page）。这个变量会整个替换 `tauri.conf.json` 里的 `additionalBrowserArgs`，所以值要写成那里的全部参数再加上 `--remote-debugging-port=9223`，否则调试时跑的是 GPU 渲染，和正式运行不一样。
