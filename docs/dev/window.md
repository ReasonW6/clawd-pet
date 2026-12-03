# 窗口

鼠标穿透、屏幕边缘、躲边、眼睛跟着鼠标、全屏让开、WebView2 参数。

## 窗口和鼠标穿透（`main.rs`）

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
