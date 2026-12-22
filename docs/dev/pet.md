# 前端：桌宠自己

前后端之间的事件、前端的状态机和动画、回顾、图鉴。

## 后端和前端之间

Rust 只负责「感知」和窗口，所有「演什么」都在前端决定。

- 后端发给前端的事件：`hook-event`、`permission-request`、`permission-closed`（来自 `server.rs`），`user-event { kind, detail }`（来自 `sysmon.rs` 和 `git.rs`），`ai { id, kind, text }`（来自 `ai.rs`，AI 聊天的流式回复），以及 `config`、`drag-end`、`farewell`（菜单点了退出，见下面「登场和离场」）、`play`、`play-random`、`shown`；发给设置窗口的有 `memory`（记忆变了，重新读）、`config`（只在聊天改了设置时）、`collected`（桌面上每演一个都发，带 `slug`、`first`、`count`）和 `recap-open`（点了每周小结卡片时带那周的周一；菜单的「回顾…」带空字符串，就是这周）；只发给主窗口的还有 `dream`（做梦开始、结束）、`edges` / `peek` / `peek-push` / `peek-none`（来自 `edges.rs` 和菜单）、`gaze`（来自 `gaze.rs`）、`quota`（来自 `quota.rs`）、`perm-hotkey` 和 `hotkeys`（握着哪几个动作的快捷键，变了时和每次 `permission_hotkeys` 之后都发，被别的程序占着的不在里面；都来自 `hotkeys.rs`），以及菜单发的 `quiet`（安静到什么时候，毫秒时间戳，0 是结束）、`open-chat`、`claude-pick`（要用户说在哪边打开 Claude）和 `claude-none`（没装）。
- 前端调用的命令都在 `main.rs` 的 `generate_handler!` 里注册，写在各自的模块里；每个窗口只能调它的页面用到的那些（`build.rs` 的 `COMMANDS` 和 `capabilities/main.json`、`settings.json`，测试会核对）；`window.__TAURI__` 是全局对象（`withGlobalTauri`）。前端没有打包器：主窗口的 `pet.js`、设置窗口的 `settings.js` 都以 `<script type="module">` 载入（模块脚本自带 defer，在页面解析完后才跑；模块是严格模式），用相对路径 `import` 同目录的模块；`anims.js`、`markdown.js` 仍是普通脚本，先于它载入，定义的全局照常可用。

## 前端（`ui/`）

- `anims.js` 是「剧本」：全部用 `window.XXX = ...` 定义成全局（`ANIMS`、`LIFE`、`ROUTINE`、`MOODS`、`SYS_EVENTS` 等），按 slug 引用 clawd-400 的动画。`scripts/gen-triggers.mjs` 用 `node:vm` 执行这个文件来读取这些全局，所以它必须保持为普通脚本，不能改成 ES module。`gen-triggers.mjs` 里还有手写的说明表（`MOOD_INFO`、`SYS_INFO`、各个 `row({ how: ... })` 文案），写着时长、阈值这类数字，改了时长或触发条件要更新。
- `pet.js` 管桌宠自己（动画、空闲生活、睡眠、情绪、气泡、拖动）；`sessions.js` 是 Claude Code 的会话和 `onHook`（每个 hook 事件让会话变成什么状态、桌宠做什么），`chat.js` 是 AI 聊天。这两个不 `import` `pet.js`，要它做的事都走它给的 `pet` 对象（在 `pet.js` 里 boot 之前定义），所以 `sessions.js` 不碰页面，`tests/sessions.test.mjs` 用一个只记账的 `pet` 测它；改 `onHook` 时改那里的测试。
- 不碰页面的计算按主题放在各自的 ES module 里，`tests/` 直接 `import` 来测，页面脚本只管画和接事件：`days.js`（记忆和回顾的「一天」、周和月、每周小结卡片）、`sleep.js`（睡眠时段：落在哪段、午睡还是夜里、有没有重叠）、`hotkeys.js`（审批快捷键：哪个按钮显示哪个组合键，按下的键怎么读成 `hotkeys.rs` 的 `parse` 收的写法）、`ask.js`（权限气泡上怎么写一个请求、问题卡的答案、回给 Claude Code 的正文）、`notes.js`（记忆笔记的种类、名字，新笔记的路径要和 `memory.rs` 的 `note_path` 对得上）、`prompt-parts.js`（提示词各段的哈希，看默认改没改）、`address.js`（设置页填的 API 地址哪里不对，离开输入框时写在那一行下面；本机和局域网的 http 地址不算；还有服务商差什么才能聊，密钥是不是给这个地址存的听后端的 `moved`）。聊天回复的步骤怎么变在 `steps.js`，一条回复结束后问答怎么进 `history` 和 `chat.log` 在 `thread.js` 的 `replyFate`。
- 设置页（`settings.html`）的入口是 `settings.js`，它只管窗口自己的按钮、鼠标侧键和 Alt+← 的返回，等配置读进来后挨个启动各部分。各部分按页分在 `settings-*.js`：
  - 几页共用的：`settings-kit.js`（`$`、像素小图标）、`settings-config.js`（页面改的那份配置、按键名读写、存盘：改完稍等再存，一次接一次地写；聊天改了设置时 `fromChat` 把它并进来）、`settings-controls.js`（确认框、移除按钮、代替 `<select>` 的下拉列表、右键菜单、行下的错误）、`settings-nav.js`（侧栏的页、页里点进去的子页和返回）、`settings-fields.js`（带 `data-key` 的输入框原样存、`data-needs` 变灰、聊天改的设置显示出来；哪页在开关变了、聊天改了设置之后还要刷新什么，由那一页用 `afterNeeds`、`afterChat` 挂上来，它自己不认识哪一页）。
  - 一页一个：`settings-character.js`（生日、睡觉时段）、`settings-system.js`（开机自启、Claude Code 联动、状态栏中继、git 联动，和文件夹、全屏例外两张列表）、`settings-hotkeys.js`（审批快捷键）、`settings-ai.js`（服务商页：地址、模型、密钥、联网、推理档位）、`settings-effort.js`（推理滑块）、`settings-persona.js`（人设页：人设、自定义指令、系统提示词；由 `settings.js` 启动，不经服务商页）、`settings-memory.js`（记忆的三页）、`settings-recap.js`（回顾）、`settings-gallery.js`（动画图鉴）、`settings-about.js`（关于和更新）。
  - 不碰页面的计算不放在这些文件里，放在 `notes.js`、`hotkeys.js`、`levels.js`、`sleep.js`、`days.js`、`prompt-parts.js`、`address.js` 这类模块，`tests/` 直接测。各部分之间只经导出的函数来往，除了共用的那份配置，不改别的部分的状态；要上一层做的事（选了一档推理之后）用回调传进去。
- 状态机：
  - 此刻该演哪个动画由 `ui/slug.js` 的纯函数 `pickSlug` 按优先级决定（离场 > 拖动 > 权限请求 > 躲边 > 强制的单次动画 > 聊天 > 会话 > 单次动画 > 睡觉 > 看鼠标 / 待机；不强制的单次动画只在没有会话忙时演），`pet.js` 的 `desiredSlug` 把当前状态交给它；改优先级时改它和 `tests/pick-slug.test.mjs`。
  - 有几个状态的动画是每次开始时挑一个、持续期间不换的，免得每次 `render` 换来换去：权限请求挑在请求上（`req.anim`），等待、压缩、子代理挑在会话上（`sessions.js` 的 `wait` 里的 `impatientAnim`，`PreCompact` 的 `compactAnim`，第一个 `SubagentStart` 的 `squadAnim`）。`pickSlug` 拿不到时退回列表第一个。
  - 多会话状态，忙碌程度 waiting > compacting > working > thinking。
  - 空闲生活：场景由一串动画步骤组成，场景之间按活跃度休息，九个作息时段调整各类活动的权重。
  - 情绪（`feel(name, minutes)`）、睡眠、互动、气泡。
  - 睡前：每晚第一次睡下时，一半的时候演 `ANIMS.bedtime`（刷牙、热牛奶）再打哈欠，另一半演 `ANIMS.bedtimeInBed`（这两个结尾已经躺在床上，演一遍直接睡着，不再打哈欠）。
- 拖动（`DRAG`）：`startDrag` 按此刻的状态（`dragFeel`：睡着、犯困、Claude 在忙或有请求、开心、闹脾气、郁闷，否则 any）挑好离地（`lift`）和挂着（`hold`）的动画，离地演一遍后由 `liftTimer` 换成挂着的。拖动时系统挪窗口会发 `onMoved`，`onDragMove` 数左右变向（`SHAKE_*`），甩够了换成 `DRAG.shaken`。松手（`drag-end`）时按「晃过 → 挂法自己的落地（`DRAG.after`，只在已经换成挂着时）→ 拎了 `DRAG_LONG_MS` 以上 → 按状态」挑落地，强制演一遍。睡着时被拎走、没被晃过，松手不 `stir`，落地后接着睡。
- 文件拖到它身上（`onFileDrag`，Tauri 的 `onDragDropEvent`；窗口怎么收到文件见 [window.md](window.md)）：进窗口就演 `fileHover`，一直到拖走（`endOnce`）或松手，最多 60 秒（万一收不到后面的事件）。松手时开着 AI 聊天就接住（`fileDrop`），交给 `chat.js` 的 `takeFiles`，聊天没开会打开；没开 AI 聊天只是抱一下（`fileHug`），说一句怎么打开，点它去设置。模型读文件时 `chatSlug` 给 `chatFile`，等用户选在哪边打开 Claude 时给 `chatAsk`，交出去了演 `claudeHandoff`。
- 登场和离场（`ARRIVE`、`LEAVE`）：启动时 `greet` 先强制演一遍登场（从空无一物到站好），演完再说早上好或过节。菜单的「退出」由 `quit.rs` 处理：主窗口在屏幕上时发 `farewell`，开一个 `FAREWELL_MAX`（6 秒）后直接退出的线程，第二次点「退出」立刻退出；前端 `farewell` 停掉场景、关聊天和气泡，给 `body` 加 `.leaving`（CSS 藏起气泡、标签、聊天、额度卡），把离场交给 `pickSlug` 的最高优先级，演完（最后一帧是空的）撤下 `sprite` 再调 `quit_now`。隐藏或躲在边上时直接 `quit_now`。`quit_now` 只认主窗口、只在发过 `farewell` 之后（`LEAVING`）才退出，别的页面或别的时候调了没反应；兜底线程、`quit_now` 和第二次「退出」可能在不同线程上先后到，`QUITTING` 保证只有第一个存盘并退出。更新安装和卸载不走这条路。早上 / 夜里各有一半的机会用 `partOfDay` 对应的那几个。
- 每个动画在 manifest 里有 `top` 字段（画面最高像素占高度的比例），渲染时写进 CSS 变量 `--content-top`，用来把气泡放在画面正上方。
- 素材是 40×40 的像素画（clawd-400 里是放大 12 倍的 480×480，导入时缩回去；不是整数倍放大的图会原样保留）。显示它们的 `<img>` 都要写固定宽高和 `image-rendering: pixelated`。
- 安静一小时：菜单项由 `tray.rs` 的 `QUIET_UNTIL` 记着（不存盘），切换时发 `quiet` 给主窗口，到点由一个线程刷新托盘菜单的文字。前端 `quiet()` 期间不调 `idleLife`，`reactTo`、早晚安、`familyDone` 的提示和庆祝、长任务的咖啡休息、头顶的 `speech` 都跳过（开始安静时 `cancelLife` 停掉正在演的场景；会话在安静中停下时 `familyDone` 清掉它的 `speech`，免得结束后以「还在干活」的样子冒出来）；额度提醒等安静结束再说（`warnQuota` 不记已提醒，`setQuiet(0)` 时重画一遍）；权限请求和问题卡、出错的提示照常。托盘菜单只在切换和到点时重建，所以只写「不用安静了」，右键菜单每次重建，带还剩几分钟。
- 对系统事件的反应（`reactTo`，`SYS_EVENTS` 和前台应用）：动画照演，那句台词（截图「咔嚓！」、断网这类）只在开着「爱说话」（`chatty`）时说。宠物窗口里不用 emoji，小图标是 `util.js` 的 `pix`（7×7 的像素格，颜色跟着文字），和设置页的像素图标一个画法。
- 状态标签（`renderLabel`，挑哪个会话和怎么说在 `sessions.js` 的 `labelLead`、`stateText`，有测试）：气泡里有权限请求或问题卡时，说的是卡片（`perms[0]`）所属的会话，不是最忙的那个；没有卡片时跟着 `leader()`。等的是回答（问题卡，包括交回 Claude 之后、MCP 的表单）时写「等你回答」（会话的 `question`，由 `wait` 的第三个参数记下），否则「等你确认」；压缩时写「压缩上下文」，不和记忆的「整理」重名。
- Claude 完成一轮：最后一句话（或「搞定啦」）带着勾留 15 秒（`DONE_SHOW_MS`），这一轮不到 1 分钟的只留 5 秒（`DONE_SHORT_MS`）：多半是看着它做完的。`StopFailure` 的气泡用 `sessions.js` 的 `errorText` 把常见错误翻成中文、写上怎么办，留 12 秒，点它切到那个会话；`toast` 的 `error` 让它带一个红色的「!」。
- 请求提示音（`permSound`，默认关）：`permission-request` 到来、窗口显示、不在安静中时调 `chime`，后端用 `PlaySoundW` 放声音方案里的 `Notification.Default`（`SND_NODEFAULT`：方案里关掉了就不响）。
- 单击先给 `#sprite` 加 `.squish`（0.18 秒的回弹），点击的反应要等 `CLICK_SETTLE_MS` 确认不是双击才播。开了 AI 聊天时也一样：点 2–4 下、停住 `CLICK_SETTLE_MS` 才打开聊天，不在第 2 下就打开，所以连点 5 下照样生气（聊天开着时点击都交给 `chatPoke`，不计数）。
- 隐藏时暂停：WebView2 对隐藏的窗口照样渲染，所以收到 `shown: false` 后 `setShown` 会停掉 `tick`、撤下 `sprite` 的 `src`；会话状态照常跟踪，显示时恢复。`tick` 的定时器只有一个（`ticker`）：启动中途来了 `shown`，`boot` 末尾就不再另开，隐藏着也不开。
- 每秒一次的 `render` 不重复写页面：`--content-top`、状态标签的字只在变了时才写；气泡按「这是哪张气泡、窗口多大、画面多高、躲边的样子」记着上次放的位置（`placedFor`），没变就不再量高度（量高度要先改 `max-height` 再读，会逼浏览器同步排版），大小变了由 ResizeObserver 重新放，窗口或屏幕变了由 `roomAsked` 清空触发。ResizeObserver 挪了气泡也马上报点击区（`queueHitRects`）。
- 离场那几秒（`leaving`）不持有审批快捷键（`syncHotkeys`），快捷键答不了看不见的请求，新来的请求也不响提示音。允许、拒绝、提交答案都只认一次（请求已经不在 `perms` 里就不再处理），快速双击不会重复记账和播动画。
- 系统打开「减少动态效果」时，宠物窗口里的弹出、回弹、菜单、额度红条的闪烁也都停下（`style.css` 的 `prefers-reduced-motion`），红条照样是红的。
- `liveliness` 被手改成范围外的数时，按最接近的一档算，不会让启动出错。

## 回顾（`recap.rs`）

和 AI、记忆的开关无关，一直在记。`~/.clawd-pet/recap.json` 按天存（一天从 05:00 算起，前端用 `days.js` 的 `memDay()` 算好，连同 `at`「HH:MM」一起传来）：

- 每个钟点的忙碌秒数（`busy`）和完成的任务数（`done`），下标是钟点 0–23；桌宠开着的钟点（`seen` 位图）；当天最晚完成的时间（`last`，凌晨比晚上晚）；会话、批过的权限、出错次数；按项目文件夹的任务数和分钟数（每天最多 30 个文件夹；桌面版不带文件夹开的临时会话，工作目录在 `<数据目录>\scratch-workspaces\...\scratch-<日期>-<id>`，前端 `inFolder` 认出来后不报项目名，只算任务）。
- 不在文件里的天、`seen` 里没有的钟点是「没数据」，页面上和零分开画。不记会话标题、prompt、文件内容；不打分，不连续打卡，不导出。
- 保留 190 天，新的一天第一条事件到来时删掉更早的。和记忆一样置脏后由 2 秒的保存循环和退出时 `flush`。每分钟的 `time` 只在忙碌秒数或 `seen` 真变了时置脏。
- 前端 `recap(kind, detail)`：任务和 `remember("task")` 在同一处（`familyDone`）。忙碌时间每 10 秒采样一次（有会话在思考、干活、压缩，等你确认不算；超过 `STALE_BUSY_MS` 没有动静的忙碌会话也不算，隐藏时 `tick` 不跑、不会把它们改回待命；两次采样隔得太久说明电脑睡过，不算），每分钟报一次，这个定时器在隐藏时也跑。会话按 `rootOf` 一家子每天记一次，后端也按根会话 id 的哈希（`counted`，只留当天的）去重，重启后不再记一次。权限在气泡里作答，或 `permission-closed` 带了 `outcome` 时记一次；问题卡不是权限，两边都不记。
- 每周小结卡片（开关 `weeklyCard`）：`idleLife` 里每 10 分钟看一次。周日 19:00 起（含它凌晨 0–5 点）该举这周的，否则是上周的（哪一周、卡片上写什么由 `days.js` 的 `cardWeek`、`weekCard` 算）；`card_week` 记着举过的那周，那周一个任务都没有也记上，不举。卡片那一拍 `idleLife` 不再做别的（`return weeklyCard(d)`），`bringUp` 拿到话后看到气泡已被占也不举。卡片走 `toast` 的 `card` 参数（`weeklyCardEl` 画），点击调 `recap_open`：设置窗口开着就发 `recap-open`，没开就先存着，页面启动时由 `recap_get` 取走。
- 热力图（`settings-recap.js` 的 `drawHeat`）一格是一天，一列是一周（周一在上），最右一列是这一周，共 26 周，和保留的天数差不多。有两种，右上角切换，打开页面时总是忙碌的那种：「忙碌」用上面的 `busy`，「Token」用下面的。两种共用一套画法，各自的数、分档、文字都由 `heatOf` 给出。
  - 深浅分四档，分界取所有天的四分位，再换成一个好读的数（`heat.js` 的 `stepsOf`，在 `MINUTES`、`TOKENS` 里挑最近的）：忙得多和忙得少的人都看得出深浅，切换正在看的那段时间也不会变。图例（`drawLegend`）把分界写在色条下面；没数据的天是一个小点，开着但没忙的是一块浅格子，图上有才写进图例。
  - 图在最上面，不跟着下面的「按天、按周、按月」变，只用一圈黑边标出正在看的是哪几天（`outlineOf`）。黑边的 svg 用 `grid-area` 钉在格子那一块上，不靠 `right: 0`：月份名占两列，落在最后一列的只占一列、从右边往左写（`.month.last`），不然会多撑出一条隐式列，格子整体左移、和黑边错开。点一天就看那天，点月份的名字看那个月；悬停出小卡片（`showDayTip`），上面放不下就放下面（`.under`）。
  - 每格是 `role="button"`，`aria-label` 写着日期和那天的数（`dayWords`，`drawHeat` 换颜色时一起换）。Tab 只停在一格上（起初是今天，之后是最后拿到焦点的那格，点过的也算），方向键上下换一天、左右换一周，焦点到哪格小卡片就出在哪，页面滚动时（方向键走到半露的格子会滚）它跟着那格走，不收起；Enter、空格和点一样。
  - 哪天在哪一格、月份写在哪、黑边怎么走、分档都在 `ui/heat.js`，不碰页面（`tests/heat.test.mjs`）。

### Token（`tokens.rs`、`ui/tokens.js`）

- 从 Claude Code 的对话记录（`~/.claude/projects/**/*.jsonl`，子代理的也在里面）里数：每条 `assistant` 记录的 `message.usage` 分新输入、写缓存、读缓存、输出四种。一条消息的每个内容块各有一条记录，用量重复写，先写的几条还可能没算全；分支出来的会话又把之前的消息原样抄一遍。所以按消息 id 去重，各取最大的用量、最早的时间；没有 `message.id` 的记录不算（分不出哪几块是同一条，API 的回复都有）。去重用的消息只留最近 2 天（`RECENT_DAYS`，`forget`）：一条消息的几块几秒内就写完了，分支会话抄过来的旧消息就算再数一遍，那个 15 分钟也只在新数比存着的大时才换，不会多算。桌宠自己的 AI 聊天不在这里，那是另外的用量（`ai_usage`）。
- 只数数字，不记别的：`~/.clawd-pet/tokens.json` 按 1970 年以来的第几个 15 分钟存（各地时区都差整数个 15 分钟），前端 `daysOf` 换成用户的日子（同样从 05:00 算起）。保留 190 天。
- 只在要看时才数（`tokens_get` → `snapshot`，不在主线程上）：记录可能有几个 GB，第一次要读几秒（实测 2.5 GB 用 2 秒），之后只读每个文件新长出来的部分（约 40 ms）。每个文件读到哪（按路径的哈希存，不留路径，`key`）、最近 2 天的消息（id 的哈希和数字）也存在 `tokens.json` 里，重启后接着读，不从头再来。已经不在的文件，读到哪也一起丢掉。第一次读进的 190 天的消息丢掉大半后，`shrink_to_fit` 把那块内存还回去。看过一次以后，每天回顾收到第一条事件时自己数一次（`new_day`），因为 Claude Code 默认 30 天后就删记录：同一个 15 分钟新数出来的比存着的少，说明记录被删了，留着存着的。
- 总数里绝大部分是读缓存，所以下面的数字和悬停的小卡片里把四种分开写。

## 动画图鉴（`collection.rs`）

设置页的图鉴是收集册：只有在桌面上真正演过的动画算收集到。

- `pet.js` 的 `play` 在 GIF 加载好、换上 `sprite` 时调 `collection_seen`。隐藏时 `play` 不加载，所以不算；重新显示时接着演的那个（`resumeSlug`，等于隐藏前最后算过的 `countedSlug`）不再算一次；图鉴发来的 `play` 走 `playOnce(..., { preview: true })`，也不算。跟着鼠标看的那几帧（`ANIMS.gaze`）一秒能换好几次，同一次「看」里每个方向只算一次（`glanced`）；它们不带每次都变的查询串，启动时预载一遍（`preloadGaze`），换方向时直接用缓存里的图，不重新加载。每次算都发 `collected`（带 `first`、`count`）给设置页，图鉴开着时次数跟着变。启动时先用 `collection_known` 把 manifest 里的全部 slug 交给后端：不在里面的不记，数里程碑时也不算已经改名、删掉的。
- 记录（`since`、`visited`、`cheered`、`pending`、每个 slug 的 `first` 和 `count`）在内存里改，由 `cursor.rs` 的 2 秒保存循环和退出时 `flush` 写进 `~/.clawd-pet/collection.json`。新收集到、里程碑、`visited` 变了马上写；只有次数变了（`counted`）最多每分钟写一次，退出时（`flush(true)`）补上。
- 里程碑是每 `STEP`（50）个和全部收集齐。开始收集（`since`）后 24 小时内不庆祝，免得老用户第一天连着庆祝；之后第一次新收集到时，只庆祝已达到的最高那个。达到时只记进 `pending`，前端把它放进 `collectCheer`，在 `idleLife` 里等用户在场（`!leftAlone`）、没有别的气泡时播 `ANIMS.collected` / `collectedAll`，开演时调 `collection_cheered` 才记进 `cheered`。没演就退出的，下次启动时 `collection_known` 把它交回前端。
- 分类一共七个（日常、情绪、运动爱好、编程工作、角色游戏、节日季节、桌面互动），在 `import-assets.mjs` 的 `CATEGORIES` 里由场景的主题并成，导入时写进 manifest 的 `theme` / `themeZh`。新主题并进最接近的那类，不要再加新的分类。
- 设置页：缩略图用 `ImageDecoder` 取 GIF 中间一帧画在 canvas 上，没见过的用 `source-in` 填成影子色；滚到附近才解码（`IntersectionObserver`），解码结果按 slug 缓存；画上之前是一块浅色方块（`.tile:not(.drawn)`）。卡片只在鼠标放上去时换成 GIF。没见过的名字不显示、搜不到，点了不发 `play`。「新」是上次打开图鉴以后收集的：第一次点图鉴标签时调 `collection_visit` 记下时间，这一页里用的还是之前的；从没打开过就算最近一天的。
