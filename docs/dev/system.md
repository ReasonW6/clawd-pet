# 系统联动、日志、更新、配置

## 模块之间谁用谁

- 底层的 `lock.rs`、`log.rs`、`store.rs`、`clock.rs`、`config.rs` 不用别的模块（`config.rs` 只用 `store` 和 `edges::Side`，config-dump 里垫着这两样），谁都可以用它们。
- `state.rs`（`AppState`、`apply_config`）是窗口那几块的汇合处：`apply_config` 改完配置要调 `layout`（改大小）、`tray`（刷新菜单）、`shown`（全屏让开），这几个模块又要读 `AppState`，所以它们和 `state.rs` 互相引用，这是有意的。别的模块要改配置只走 `apply_config` / `change_setting`，不自己改 `AppState.config` 再存。
- 有子目录的模块（`server/`、`memory/`、`ai/`）：子模块可以用父模块的东西（`server/permissions.rs` 用 `server.rs` 的 `emit_hook`、`EVENT_FIELDS`），外面的模块只用父模块 `pub use` 出来的那些，不直接点进子模块；例外是要注册的命令（`server::permissions::resolve_permission`、`ai::commands::…`）。

## 系统联动（`sysmon.rs`、`git.rs`）

原则是事件驱动，尽量不轮询；之前每 3 秒调一次 `SHQueryRecycleBinW` 就是 CPU 占用的大头。

| 什么 | 怎么来的 |
|---|---|
| 前台窗口切换、进出全屏 | `SetWinEventHook`，再把一个隐形窗口注册成 appbar，接收 `ABN_FULLSCREENAPP`；150 ms 去抖 |
| 文件夹、回收站 | `notify` 文件监听；回收站看各盘 `$Recycle.Bin\<SID>` 里 `$I*` 文件的增减（只看本机硬盘和插着的移动盘，`GetDriveTypeW`：断开的网络盘能让这一步等上好几秒；没插卡的读卡器照样算移动盘，它会马上答「没有」；启动时在单独的线程里建监听） |
| Git | 设置里的开关在**全局 git 配置**里写入 `trace2.eventTarget` 等 4 项，git 把每条命令写成一个文件放进 `%USERPROFILE%\.clawd-pet\git-trace`（不放在 AppData 里，见 `tooling.md` 的 MSIX 容器那条）；`git::read` 读完即删，只认用户直接执行且成功的命令。用户自己已经设了别的 `trace2.*` 值时不装（会改掉他们的追踪）；装到一半失败时把这次写进去的拿掉。trace 文件里有 git 命令的完整参数（包括 commit 信息），所以读完马上删，也不进日志 |
| 键鼠空闲、剪贴板序号、网络、电量 | 1 秒一次的轮询线程（网络每 5 秒、电量每 20 秒看一次），只做读一个数的廉价调用 |
| Claude 桌面版启动、退出 | 启动时用进程快照找已经开着的主进程（不算启动）；之后前台窗口属于一个没在跟踪的桌面版主进程（路径在 `WindowsApps\Claude_` 或 `AnthropicClaude` 下，不是 Claude Code 的 `claude.exe`）就是 `claude-open`。跟踪靠一个线程 `WaitForSingleObject` 等进程结束，结束发 `claude-quit`，前端顺带清掉 `claude-desktop` 的会话。会话的 `SessionStart` / `SessionEnd` 本身不播动画（桌面版会自己随时启停会话进程） |

## 错误日志和锁（`log.rs`、`lock.rs`）

- `~/.clawd-pet/clawd-pet.log` 只记错误和 panic，一条一行，时间是 UTC（没有 chrono，`stamp` 自己算日期）。满 512 KB 改名成 `clawd-pet.log.old`（换掉前一个），两个加起来不超过 1 MiB。同一句话 60 秒内再来只计数（最近 32 句各记各的，几样东西轮流出错也一样），它下次再写进去、被挤出这张表或退出时（`log::flush`）补一行「又来了几次」，时间是最后那次，免得每 2 秒重试一次的东西把别的挤掉。panic 也进这张表计数（异步命令里的 panic 会被运行时接住，前端每调一次就再来一次），但只 `try_lock`、不等：表正被占着（panic 出在 `log::error` 里，或出在拿着表的线程上）就直接追加进文件；只留代码名（反引号里只有字母、数字、`:`、`()`、`_` 的，比如 `Option::unwrap()`、`None`），别的反引号段换成 `` `…` ``，带引号的单个字符换成 `'…'`，`value:` 之后的都不要，最多 120 个字（Rust 的 panic 信息会引用出事的值，可能是用户的话）；服务商的报错原文用 `log::outside` 截到 60 个字再记。
- `log::init` 在单实例检查之后、建好数据目录就调，同时装 panic hook（接在默认 hook 前面）。在那之前的错误只进 stderr。
- 设置的「关于」里「日志」有两个按钮，反馈问题时好找：「打开日志」用 `open_log` 直接打开 `clawd-pet.log`（系统里打开 `.log` 的程序，和链接一样走 `shell_execute`，但等着 Windows 的回答：文件还不存在就返回 false，那一行改说还没出过错；打不开（没有关联程序、被策略拦住）就报错，那一行写出原因，日志只记错误码。打开了就换回原来的说明）。链接走 `shell_open`，在自己的线程里打开、不等回答，打不开时同样只把错误码记进日志。「打开文件夹」用 `open_data_folder` 在资源管理器里打开 `~/.clawd-pet`。
- 失败了就算了的调用（发给窗口的事件、监听文件夹、开关 hook / 状态栏 / git / 自启动、凭据管理器、聊天和记忆整理出错）不再 `let _ =`，改用 `.or_log("做什么")`（`log::OrLog`）或 `log::error`。`store` 自己记失败，走它的调用方只管要不要重试。只记哪一步、什么错误，不记 prompt、回复、记下的卡片和密钥。
- std 的 `Mutex` 一律用 `.locked()`（`lock::Locked`），不用 `lock().unwrap()`：一个线程拿着锁 panic 了，锁就中毒，`unwrap` 会让之后每个碰它的线程跟着 panic，一个后台线程的 bug 就能拖垮整只桌宠。`#[cfg(windows)] mod imp` 这类子模块要自己 `use crate::lock::Locked;`。

## 文件读写（`store.rs`）

桌宠自己的文件（配置、记忆、回顾、图鉴、额度、口令、密钥的地址）和它改的 `settings.json` 都经 `store` 读写。

- 读不到就不启动（`held`）：启动要用的文件（`.json`、`.md` 和没有扩展名的口令；日志、下载的更新、`.bad` 副本不算）在、却被杀毒或同步软件占着，等 2 秒还读不了，就弹窗说是哪个文件，点「确定」再试，取消就退出。在 `main()` 里、建窗口和占端口之前查：有了窗口，页面会在弹窗后面自己先跑起来，拿不到配置；占了端口，Claude Code 的 hook 会等在没人应答的端口上。不能先用默认值跑着：那样这次运行改的东西要么丢，要么盖掉原来的。
- `load` / `load_text`：启动时用，没有文件就给默认值；解析不了的先改名成 `<文件名>.bad`（已有就 `.bad2`、`.bad3`…，改不了名就另存一份）再给默认值。`held` 查过之后到真正读之间又读不了的，和 `held` 一样弹窗、可以再试；解析不了、副本又存不下（没有写入权限、磁盘满）的，弹窗说是哪个文件、存不下哪份副本，再退出。两种失败分开记日志。解析不了时日志只记错在哪一类、第几行第几列（`why`），不记 serde 的原话：它会引用对不上的那个值，而这些文件里有用户的笔记、人设和自定义指令。开头的 UTF-8 BOM（PowerShell 5 的 `Set-Content -Encoding UTF8`、老记事本会加）先去掉再解析，`read` 也一样。`set_aside` 列出留着的这些副本：「全部忘掉」连它们一起删，配置的副本里和凭据管理器一样的密钥也删掉。
- `read` / `read_text`：平时用，读不了、解析不了都报错，由调用方决定。
- `write`：先写 `<文件名>.clawd-pet.tmp`，落盘（`sync_all`）后再 rename，断电也不会留下一半或全是零的文件。失败由它自己记日志；配置没写成的，下一轮保存再试。

## 卸载（`quit.rs` 的 `clean_up`、`installer/hooks.nsh`）

- 卸载程序先请用户关掉桌宠（`CheckIfAppIsRunning`，点「取消」就什么都不动），再运行 `clawd-pet.exe --uninstall`：拿掉 settings.json 里桌宠的 hook 和状态栏中继（原来的状态栏换回去；它的备份读不出来就从中继脚本里取回命令，脚本也读不出来才都留着）、全局 git 配置里的 4 项，不建窗口、不占端口，做完就退出；再删掉自启动的注册表值。`~/.clawd-pet` 和凭据管理器里的密钥留着。
- 更新也会跑卸载程序，那时不能拿掉：`$UpdateMode` 是 1 的不清理；安装包先卸旧版本时是在安装目录里直接运行卸载程序（`$EXEDIR` 就是 `$INSTDIR`，用户自己卸载时 NSIS 会先把它复制到临时目录），也不清理。

## 更新（`update.rs`）

- 用 `tauri-plugin-updater`（只在 Rust 这边用，不给页面权限），清单是 GitHub Releases 的 `releases/latest/download/latest.json`，安装包下载后先验签。只在 Windows 正式版可用（`available`），开发版不检查。
- 状态（`Phase`：`idle` / `checking` / `latest` / `downloading` / `ready` / `failed`）在 `STATE` 里，每变一次发 `update` 给所有窗口；`check` 发现新版本就接着下载，安装包写进 `~/.clawd-pet/update.bin` 等安装（写不进去才留在内存里；启动时删掉上次留下的），`ready` 之后不再检查。安装时读回来先 `verify`，读不出来或验签不过（文件被截断、被改过）就删掉文件、回到 `idle`，下一次检查重新下载；插件装之前也会再验一次。`autoUpdate` 开着时启动 1 分钟后检查一次，之后每 6 小时一次，在设置里从关打开时（`apply_config`）也马上检查一次；关于页的按钮随时检查、安装。
- 安装：插件运行 NSIS 安装包（`passive`，带 `/UPDATE`）后直接 `std::process::exit`，不走正常退出，所以 `on_before_exit` 调 `save_all`（和托盘的「退出」同一套）先存盘；Tauri 的安装包带 `/R` 才在装完后重新启动程序，插件在 passive 模式下自己会带上（`restart_after_install` 默认开着），不要再用 `installer_arg` 加：自己加的参数排在 `/ARGS` 后面，会变成传给重新启动的程序的参数。安装包装回上次的安装目录（`RestorePreviousInstallLocation` 读注册表）。
- 前端：`pet.js` 收到 `ready` 后，在 `tick` 里看 `updateCalm`（没有忙的会话、请求、单次动画、拖动、聊天，没有气泡，窗口显示着，不在安静中，`autoUpdate` 开着），再问后端 `update_idle`（`update::idle`：记忆没有在补记或整理，`memory::busy`；设置窗口没开着），都满足才说一句，3 秒后再看一遍 `updateCalm`，变了就不装、等下次；还满足才调 `update_install { auto: true }`，后端再查一遍 `idle`，不空闲回 `"busy"`，前端一分钟后再试；别的失败先 `update_get` 看还是不是这个版本的 `ready`，是才一小时后再试，不是就等下一次检查下载好。关于页的「立即安装」带 `auto: false`，不看这些。隐藏时 `tick` 不跑，所以全屏游戏里不会弹出安装进度条。

## 配置（`config.rs`）

- 结构体带 `#[serde(default, rename_all = "camelCase")]`：新增字段会自动取默认值，改名时用 `#[serde(alias = ...)]` 兼容旧配置。
- 改默认值不会影响已经存在的配置文件。
- `carry_over` 在读进来以后把旧写法换成新的，只在内存里改，下次保存才写盘。只该做一次的（给用户写的人设补上它是谁）要有一个字段记着做过：它用字段自己的 `#[serde(default)]`，旧配置里没有就是 `false`，新用户的 `Default` 是 `true`。
- `tools/preview/config-dump` 用 `#[path]` 单独编译 `config.rs`，它往外引用的 `crate::` 模块（现在是 `edges::Side`，`store` 的 `load` 和 `write`）要在那边垫上，否则预览和 Self-check 的页面截图都跑不起来。
- `set_config` 是设置页的唯一写入口；它会按需重设窗口大小、重建文件监听（`rewatch`），并重新判断全屏让开。它和 `memory_edit`、`ai_key_set` 一样是 `#[tauri::command(async)]`：`store::write` 要等落盘，不在主线程上等。这样几次保存可能落在不同线程上，所以设置页把 `set_config` 一个接一个地发（`after`），后一次不会先到。存好了右下角闪一下「已保存」；没存上就一直显示「没保存上：原因」和「重试」（`showSaved`）。改动后 150 ms 存；人设、自定义指令、提示词这类长文本框停手 600 ms（`TYPING_MS`）或离开输入框时才存，不是每个停顿都写盘、让主窗口重跑一遍 `applyConfig`。一次保存在路上时聊天改了设置（`chatChanges` 变了），这次可能把聊天的改动盖掉，所以存完再存一次（页面的 `config` 里已经有聊天改的那项）。点关闭先把等着的保存发出去（存完又补了一次的也等它），没存上就不关；正在写、没存的笔记会先问一句。（写盘失败时 `set_config` 仍返回成功、只等下次重试，页面那时也会显示「已保存」：要后端把成败返回，还没改。）
