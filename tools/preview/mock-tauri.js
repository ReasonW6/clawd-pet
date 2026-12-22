// A stand-in for window.__TAURI__ so the pages in ui/ run in an ordinary browser.
// serve.py loads it before the page's own scripts. Commands answer with harmless
// defaults (the real config's defaults come from config-dump); a test drives the
// page through window.__preview: emit backend events, override commands, read the log.
(() => {
  const listeners = new Map(); // event -> Set of handlers
  const overrides = new Map(); // command -> (args) => value
  const calls = [];
  const errors = [];
  addEventListener("error", (e) => {
    // Browsers report this as an error, but it only means layout took another pass.
    if (!/^ResizeObserver loop/.test(e.message)) errors.push(String(e.message || e));
  });
  addEventListener("unhandledrejection", (e) => errors.push(String(e.reason?.stack || e.reason)));
  // A script that fails to load (a module whose import 404s, say) fires "error" on its
  // own element, which doesn't bubble: catch it on the way down.
  addEventListener(
    "error",
    (e) => {
      if (e.target instanceof HTMLScriptElement) errors.push(`script failed to load: ${e.target.src}`);
    },
    true,
  );
  const xhr = new XMLHttpRequest();
  xhr.open("GET", "/__preview/default-config.json", false);
  xhr.send();
  const config = JSON.parse(xhr.responseText);
  const prompts = readPrompts();
  /** The API keys there are, by provider: { tail, base }, `base` the address it was saved for. */
  const keys = {};
  const baseOf = (which) => config.ai.profiles[which]?.baseUrl || "";
  /** As `ai_keys` tells of them: `moved` once the address is another. */
  const keysStatus = () => ({
    keys: Object.fromEntries(Object.entries(keys).map(([which, { tail, base }]) => [which, { tail, moved: base !== baseOf(which) }])),
  });

  /** The chat's prompt parts as ai/prompts.rs reads them from prompts.md, without the
   *  pet's own (`# 内部`). */
  function readPrompts() {
    const get = new XMLHttpRequest();
    get.open("GET", "/__preview/prompts.md", false);
    get.send();
    const parts = [];
    let group = "";
    let head = false;
    for (const line of get.responseText.split(/\r?\n/)) {
      if (line.startsWith("## ")) {
        const [key, ...name] = line.slice(3).trim().split(" ");
        parts.push({ key, group, name: name.join(" ").trim(), when: "", text: "" });
        head = true;
      } else if (line.startsWith("# ")) {
        group = line.slice(2).trim();
      } else if (parts.at(-1)?.group === group) {
        const p = parts.at(-1);
        if (head && line.startsWith(">")) p.when += line.slice(1).trim();
        else {
          head = false;
          p.text += line + "\n";
        }
      }
    }
    for (const p of parts) p.text = p.text.replace(/^\n+|\n+$/g, "");
    return parts.filter((p) => p.group !== "内部");
  }

  /** A drawing `w` by `h`, as a data URL. */
  function drawn(w, h) {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 16 10" preserveAspectRatio="none"><rect width="16" height="10" fill="#7fa8b8"/><rect x="2" y="1" width="9" height="6" fill="#fff"/><rect x="2" y="1" width="9" height="1" fill="#2b2b2b"/><rect x="9" y="4" width="5" height="4" fill="#ffe27a"/></svg>`;
    return `data:image/svg+xml;base64,${btoa(svg)}`;
  }

  const answers = {
    get_config: () => structuredClone(config),
    set_config: ({ config: c }) => Object.assign(config, c) && null,
    get_edges: () => ({ left: 0, top: 0, right: 0, bottom: 0 }),
    quota_get: () => ({ desktop: null, cli: null }),
    claude_running: () => false,
    hooks_state: () => "installed",
    collection_known: () => 0,
    collection_seen: () => null,
    collection_get: () => ({ since: Date.now() - 864e5 * 30, visited: 0, seen: {} }),
    recap_get: () => ({ days: {}, cardWeek: "", open: null }),
    tokens_get: () => ({ slots: [] }),
    memory_get: () => ({ met: false, known: 0, days: 0, chats: 0, tasks: 0, milestones: [], notes: [], lastDream: "", lastTidied: 0, portrait: "", portraitDay: "", portraitMine: false, undo: null }),
    ai_usage: () => ({ month: "", sent: 0, cached: 0, back: 0, kinds: {} }),
    // The real lists are static data in ai.rs, which needs Tauri to build: one made-up
    // provider and two personas stand in, enough for the AI pages to draw.
    ai_providers: () => [
      {
        id: "preview",
        name: "预览用服务商",
        group: "国内",
        wire: "openai",
        baseUrl: "https://example.invalid/v1",
        model: "preview-chat",
        models: ["preview-chat", "preview-reasoner", "preview-max", "preview-budget", "preview-plain"],
        keyUrl: "",
        needsKey: true,
        search: true,
        reasoning: [
          // As many levels as DeepSeek has, all there are, a thinking budget's, and none.
          { prefix: "preview-reasoner", levels: ["off", "low", "high", "max"], guess: false },
          { prefix: "preview-max", levels: ["off", "minimal", "low", "medium", "high", "xhigh", "max"], guess: false },
          { prefix: "preview-budget", levels: ["off", "1k", "4k", "16k"], guess: false },
          { prefix: "preview-plain", levels: [], guess: false },
          { prefix: "", levels: ["low", "medium", "high"], guess: true },
        ],
        reasoningNote: "",
      },
    ],
    ai_personas: () => [
      { id: "plain", name: "默认", prompt: "你是 Clawd，住在用户电脑桌面上的橙色像素小螃蟹。" },
      { id: "preview", name: "预览人设", prompt: "你是 Clawd，住在用户电脑桌面上的橙色像素小螃蟹。\n说话短，爱用颜文字。" },
    ],
    ai_prompts: () => prompts,
    ai_keys: keysStatus,
    // Kept by the last few characters, as secrets.rs tells of them; the key itself goes nowhere.
    ai_key_set: ({ which, key }) => {
      if (key.trim()) keys[which] = { tail: key.trim().slice(-4), base: baseOf(which) };
      else delete keys[which];
      return keysStatus();
    },
    ai_key_page: () => null,
    ai_test: () => "你好呀，我在～",
    ai_models: () => ["preview-chat", "preview-reasoner", "preview-max", "preview-budget", "preview-plain"],
    hooks_set: ({ install }) => (install ? "installed" : "missing"),
    hotkey_check: () => null,
    hotkeys_pause: () => null,
    // Every hotkey set can be had; told a moment later, as hotkeys.rs does.
    permission_hotkeys: ({ on, always }) => {
      const held = ["allow", "deny", ...(always ? ["always"] : [])].filter((a) => on && config.hotkeys.enabled && config.hotkeys[a]);
      setTimeout(() => emit("hotkeys", held));
      return null;
    },
    statusline_set: ({ install }) => install,
    git_watch_set: ({ on }) => on,
    autostart_set: ({ enable }) => enable,
    autostart_get: () => [false, false],
    update_get: () => ({ current: "0.1.0", available: false, checked: null, phase: "idle" }),
    update_idle: () => true,
    statusline_get: () => false,
    git_watch_get: () => false,
    set_peek: () => false,
    open_log: () => true,
    // Files as ai/files.rs tells of them, by their names alone.
    ai_files: ({ paths }) =>
      paths.map((path, i) => {
        const name = path.split(/[\\/]/).pop();
        const kind = /\.(png|jpe?g)$/.test(name) ? "picture" : /\.pdf$/.test(name) ? "pdf" : name.includes(".") ? "text" : "folder";
        const bad = /\.exe$/.test(name);
        return { id: Date.now() + i, name, path, kind: bad ? "" : kind, size: kind === "folder" ? 0 : 23456, error: bad ? "读不了这种文件" : null };
      }),
    ai_picture: () => ({ id: Date.now(), name: "粘贴的图片", path: "粘贴的图片 1", kind: "picture", size: 34567, error: null }),
    // A made-up desktop, for any picture the page shows; a made-up icon, for some of the sites.
    ai_picture_get: () => drawn(1568, 980),
    site_icon: ({ url }) => (/github|wiki/.test(url) ? drawn(32, 32) : null),
    copied_files: () => [],
    ai_chat: () => "",
    menu_items: () => [
      { id: "random", text: "随机来一段" },
      { id: "peek", text: "躲到屏幕边上" },
      { id: "quiet", text: "安静一小时" },
      null,
      { id: "recap", text: "回顾…" },
      { id: "claude", text: "打开 Claude" },
      { id: "settings", text: "设置…" },
      null,
      { id: "toggle_visible", text: "隐藏桌宠" },
      { id: "quit", text: "退出" },
    ],
  };

  async function invoke(cmd, args = {}) {
    calls.push({ cmd, args, at: Date.now() });
    const f = overrides.get(cmd) || answers[cmd];
    return f ? f(args) : null;
  }
  async function listen(event, handler) {
    if (!listeners.has(event)) listeners.set(event, new Set());
    listeners.get(event).add(handler);
    return () => listeners.get(event).delete(handler);
  }
  function emit(event, payload) {
    for (const h of listeners.get(event) || []) h({ event, payload });
  }
  const win = {
    startDragging: async () => {},
    isVisible: async () => true,
    close: async () => {},
    minimize: async () => {},
    hide: async () => {},
    show: async () => {},
    setFocus: async () => {},
    onFocusChanged: async () => () => {},
    // A test moves the window with __preview.emit("tauri://move", { x, y }).
    onMoved: (handler) => listen("tauri://move", handler),
  };

  window.__TAURI__ = {
    core: { invoke },
    event: { listen, emit: async (e, p) => emit(e, p), emitTo: async (_t, e, p) => emit(e, p) },
    window: { getCurrentWindow: () => win },
    // A test drags files over the pet with __preview.emit("tauri://drag-drop", { type, paths }).
    webview: { getCurrentWebview: () => ({ onDragDropEvent: (handler) => listen("tauri://drag-drop", handler) }) },
  };
  window.__preview = {
    emit,
    calls,
    errors,
    respond: (cmd, f) => overrides.set(cmd, f),
    listening: (event) => (listeners.get(event)?.size || 0) > 0,
  };
})();
