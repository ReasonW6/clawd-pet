"""Opens the pages in a real browser engine, plays a few scenes and saves a screenshot of each.

    xvfb-run -a python tools/preview/shoot.py <out dir> [scene ...]

Starts serve.py and WebKitWebDriver (Ubuntu: apt install webkit2gtk-driver xvfb) itself.
The engine is WebKitGTK, not the WebView2 (Chromium) the pet runs in on Windows, so
fonts, emoji and small layout details differ; what a scene shows and whether the page
throws are what it checks. A scene that throws, or that the page reports errors in,
is listed at the end and the exit code is 1.
"""

import base64
import glob
import json
import os
import pathlib
import shutil
import socket
import subprocess
import sys
import time
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
# Where Debian and Ubuntu put it, for whichever architecture this is.
MINIBROWSER = next(iter(sorted(glob.glob("/usr/lib/*/webkit2gtk-4.1/MiniBrowser"))), None)
MAIN = (340, 454)  # tauri.conf.json, main window
SETTINGS = (680, 760)  # main.rs, show_settings


def free_ports(n: int) -> list[int]:
    """n different free ports: the sockets stay bound until all are picked."""
    socks = [socket.socket() for _ in range(n)]
    try:
        for s in socks:
            s.bind(("127.0.0.1", 0))
        return [s.getsockname()[1] for s in socks]
    finally:
        for s in socks:
            s.close()


def wait_port(port: int, proc: subprocess.Popen, what: str, seconds: float = 120):
    end = time.time() + seconds
    while time.time() < end:
        if proc.poll() is not None:
            raise RuntimeError(f"{what} exited with code {proc.returncode} before listening on {port}")
        with socket.socket() as s:
            if s.connect_ex(("127.0.0.1", port)) == 0:
                return
        time.sleep(0.2)
    raise RuntimeError(f"{what}: nothing listening on {port}")


class Driver:
    """The few W3C WebDriver calls the scenes need."""

    def __init__(self, port: int):
        self.base = f"http://127.0.0.1:{port}"
        caps = {"alwaysMatch": {"webkitgtk:browserOptions": {"binary": MINIBROWSER, "args": ["--automation"]}}}
        self.sid = self.call("POST", "/session", {"capabilities": caps})["sessionId"]

    def call(self, method, path, body=None):
        data = None if body is None else json.dumps(body).encode()
        url = self.base + (path if path == "/session" else f"/session/{self.sid}{path}")
        req = urllib.request.Request(url, data=data, method=method, headers={"Content-Type": "application/json"})
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        with opener.open(req, timeout=60) as r:
            return json.load(r)["value"]

    def js(self, script, *args):
        return self.call("POST", "/execute/sync", {"script": script, "args": list(args)})

    def open(self, url, size):
        self.call("POST", "/url", {"url": url})
        # The window's outer size includes the browser's chrome: grow it until the page
        # itself is the size of the pet's window.
        w, h = size
        for _ in range(3):
            self.call("POST", "/window/rect", {"width": w, "height": h})
            iw, ih = self.js("return [innerWidth, innerHeight]")
            if (iw, ih) == size:
                break
            w, h = w + size[0] - iw, h + size[1] - ih

    def find(self, css):
        el = self.call("POST", "/element", {"using": "css selector", "value": css})
        return next(iter(el.values()))

    def type(self, css, text):
        self.call("POST", f"/element/{self.find(css)}/value", {"text": text})

    def shot(self, path):
        path.write_bytes(base64.b64decode(self.call("GET", "/screenshot")))

    def quit(self):
        try:
            self.call("DELETE", "")
        except Exception:
            pass


# A desktop-ish backdrop behind the transparent main window, so the bubbles show.
BACKDROP = "document.documentElement.style.background = 'linear-gradient(160deg,#5b7083,#93a4b4)';"

EMIT = "__preview.emit(arguments[0], arguments[1]);"


def hook(event, **extra):
    return {"session_id": "11111111-2222-3333-4444-555555555555", "cwd": "C:\\code\\clawd-pet", "hook_event_name": event, "_title": "修复托盘菜单", **extra}


def scene_idle(d):
    time.sleep(3)


def scene_working(d):
    for p in (hook("SessionStart", source="startup"), hook("UserPromptSubmit"), hook("PreToolUse", tool_name="Bash", tool_input={"command": "cargo test --release"})):
        d.js(EMIT, "hook-event", p)
        time.sleep(0.3)
    time.sleep(2.5)


def scene_permission(d):
    scene_working(d)
    payload = hook("PermissionRequest", tool_name="Bash", tool_input={"command": "npm run build", "description": "构建正式版"})
    d.js(EMIT, "permission-request", {"id": 1, "payload": payload})
    time.sleep(2)


def scene_ask(d):
    scene_working(d)
    questions = [{"question": "托盘菜单要不要显示剩余分钟？", "header": "托盘", "multiSelect": False, "options": [{"label": "显示", "description": "每分钟重建一次菜单"}, {"label": "不显示", "description": "只写「不用安静了」"}]}]
    payload = hook("PermissionRequest", tool_name="AskUserQuestion", tool_input={"questions": questions})
    d.js(EMIT, "permission-request", {"id": 2, "payload": payload})
    time.sleep(2)


def open_chat(d, replies):
    """Turns the AI chat on, opens it, sends a message; `replies` is what the backend
    then sends, as [delay ms, kind, text]."""
    d.js(
        """
        const replies = arguments[0];
        __preview.respond("ai_chat", ({ id }) => {
          let t = 0;
          for (const [ms, kind, text] of replies) {
            t += ms;
            setTimeout(() => __preview.emit("ai", { id, kind, text }), t);
          }
          return null;
        });
        __TAURI__.core.invoke("get_config").then((c) => {
          c.ai.enabled = true;
          __preview.emit("config", c);
          __preview.emit("open-chat");
        });
        """,
        replies,
    )
    time.sleep(1.5)
    d.type("#chat textarea, #chat input", "帮我查一下明天东京的天气")
    time.sleep(0.4)
    d.type("#chat textarea, #chat input", "\ue007")  # Enter


def scene_chat_search(d):
    look = {"how": "search", "what": ["东京 明天 天气"]}
    open_chat(d, [[300, "text", "我查一下。"], [300, "web-start", look], [100, "web-done", {"how": "search"}], [100, "web-start", look]])
    time.sleep(2)


def scene_chat_reply(d):
    # A model that writes its thinking in the reply with only the closing tag: the text
    # shows first, then `unsay` takes it back (PR #19), then the answer comes.
    open_chat(
        d,
        [
            [300, "web-start", {"how": "search", "what": ["东京 明天 天气"]}],
            [500, "web-done", {"how": "search"}],
            [200, "text", "用户想知道明天东京的天气，我先整理一下搜索结果"],
            [600, "unsay", ""],
            [300, "text", "明天东京**晴转多云**，最高 14°C、最低 6°C。\n\n早晚有点凉，出门带件外套就好～"],
            [100, "done", ""],
        ],
    )
    time.sleep(5)


def scene_quiet(d):
    d.js("__preview.emit('quiet', Date.now() + 3600e3);")
    time.sleep(1.5)


def scene_settings(d):
    time.sleep(2)


def tab(name):
    def play(d):
        time.sleep(1)
        d.call("POST", f"/element/{d.find(f'nav button[data-tab={name}]')}/click", {})
        time.sleep(1.5)

    return play


def scene_recap(d):
    """Some days with Claude, made up: more at work in some weeks than in others, none on Sundays."""
    d.js(
        """
        const days = {};
        for (let i = 0; i < 150; i++) {
          const t = new Date();
          t.setDate(t.getDate() - i);
          const day = [t.getFullYear(), t.getMonth() + 1, t.getDate()].map((n) => String(n).padStart(2, "0")).join("-");
          const at = (h) => (t.getDay() && h > 8 && h < 20 ? (i * 7 + h * 5) % 11 : 0);
          const hours = [...Array(24).keys()].map(at);
          const busy = hours.map((n) => n * 60 * (i % 9));
          const done = hours.map((n) => (n > 8 ? 1 : 0));
          days[day] = { busy, done, seen: 2 ** 24 - 1, last: t.getDay() ? "19:42" : "", sessions: 4, approvals: 9, errors: 1, projects: { "clawd-pet": [5, 190], "side-tool": [2, 45] } };
        }
        __preview.respond("recap_get", () => ({ days, cardWeek: "", open: null }));
        """
    )
    tab("recap")(d)


SCENES = {
    "idle": ("/", MAIN, scene_idle),
    "working": ("/", MAIN, scene_working),
    "permission": ("/", MAIN, scene_permission),
    "ask": ("/", MAIN, scene_ask),
    "chat-search": ("/", MAIN, scene_chat_search),
    "chat-reply": ("/", MAIN, scene_chat_reply),
    "quiet": ("/", MAIN, scene_quiet),
    "settings": ("/settings.html", SETTINGS, scene_settings),
    "settings-recap": ("/settings.html", SETTINGS, scene_recap),
    "settings-ai": ("/settings.html", SETTINGS, tab("ai")),
    "settings-gallery": ("/settings.html", SETTINGS, tab("gallery")),
}


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    names = sys.argv[2:] or list(SCENES)
    if not shutil.which("WebKitWebDriver"):
        sys.exit("WebKitWebDriver not found (apt install webkit2gtk-driver)")
    if not MINIBROWSER:
        sys.exit("MiniBrowser not found under /usr/lib/*/webkit2gtk-4.1 (apt install webkit2gtk-driver)")

    web, wd = free_ports(2)
    env = {k: v for k, v in os.environ.items() if not k.lower().endswith("_proxy")}
    procs = [
        subprocess.Popen([sys.executable, str(HERE / "serve.py"), str(web)]),
        subprocess.Popen(["WebKitWebDriver", f"--port={wd}"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL),
    ]
    failed = []
    try:
        wait_port(web, procs[0], "serve.py")
        wait_port(wd, procs[1], "WebKitWebDriver")
        for name in names:
            url, size, play = SCENES[name]
            d = Driver(wd)
            try:
                d.open(f"http://127.0.0.1:{web}{url}", size)
                if url == "/":
                    d.js(BACKDROP)
                time.sleep(1)
                play(d)
                d.shot(out / f"{name}.png")
                errors = d.js("return __preview.errors")
                print(f"{name}: {'ok' if not errors else 'page errors'}", flush=True)
                for e in errors:
                    print(f"  {e}", flush=True)
                if errors:
                    failed.append(name)
            except Exception as e:
                print(f"{name}: failed: {e}", flush=True)
                failed.append(name)
            finally:
                d.quit()
    finally:
        for p in procs:
            p.terminate()
    if failed:
        print("failed:", ", ".join(failed))
        sys.exit(1)


if __name__ == "__main__":
    main()
