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

  const answers = {
    get_config: () => structuredClone(config),
    set_config: ({ config: c }) => Object.assign(config, c) && null,
    get_edges: () => ({ left: 0, top: 0, right: 0, bottom: 0 }),
    quota_get: () => ({ desktop: null, cli: null }),
    claude_running: () => false,
    hooks_installed: () => true,
    collection_known: () => 0,
    collection_seen: () => null,
    collection_get: () => ({ since: Date.now() - 864e5 * 30, visited: 0, seen: {} }),
    recap_get: () => ({ days: {}, cardWeek: "", open: null }),
    memory_get: () => ({ met: false, known: 0, days: 0, chats: 0, tasks: 0, milestones: [], cards: [], again: 0, lastDream: "", lastTidied: 0, undo: false }),
    ai_usage: () => ({ month: "", sent: 0, cached: 0, back: 0, kinds: {} }),
    // The real lists are static data in ai.rs, which needs Tauri to build: one made-up
    // provider and persona stand in, enough for the AI pages to draw.
    ai_providers: () => [
      {
        id: "preview",
        name: "预览用服务商",
        group: "国内",
        wire: "openai",
        baseUrl: "https://example.invalid/v1",
        model: "preview-chat",
        models: ["preview-chat", "preview-reasoner"],
        keyUrl: "",
        needsKey: true,
        search: true,
        reasoning: [
          { prefix: "preview-reasoner", levels: ["off", "low", "high"], guess: false },
          { prefix: "", levels: ["low", "medium", "high"], guess: true },
        ],
        reasoningNote: "",
      },
    ],
    ai_personas: () => [{ id: "preview", name: "预览人设", prompt: "说话短，爱用颜文字。" }],
    ai_prompts: () => [],
    ai_identity: () => "你是住在用户桌面上的像素小螃蟹 Clawd。",
    ai_keys: () => ({ keys: {} }),
    autostart_get: () => [false, false],
    update_get: () => ({ current: "0.1.0", available: false, checked: null, phase: "idle" }),
    update_idle: () => true,
    statusline_get: () => false,
    git_watch_get: () => false,
    set_peek: () => false,
    menu_items: () => [
      { id: "toggle_visible", text: "隐藏桌宠" },
      { id: "random", text: "随机来一段" },
      { id: "peek", text: "躲到屏幕边上" },
      { id: "quiet", text: "安静一小时" },
      null,
      { id: "recap", text: "回顾…" },
      { id: "settings", text: "设置…" },
      null,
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
    webview: { getCurrentWebview: () => ({ onDragDropEvent: async () => () => {} }) },
  };
  window.__preview = {
    emit,
    calls,
    errors,
    respond: (cmd, f) => overrides.set(cmd, f),
    listening: (event) => (listeners.get(event)?.size || 0) > 0,
  };
})();
