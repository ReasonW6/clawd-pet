"""Serves ui/ on http://127.0.0.1:<port>/ with mock-tauri.js loaded before each page's scripts.

    python tools/preview/serve.py [port]       (default 8765)

The default config comes from config-dump (cargo run, once per start), so it follows
src-tauri/src/config.rs. Needs ui/assets/clawd/ from `npm run import-assets`.
"""

import functools
import http.server
import pathlib
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
UI = HERE.parent.parent / "ui"
# The chat's prompt parts, which mock-tauri.js reads as ai/prompts.rs does.
PROMPTS = HERE.parent.parent / "src-tauri" / "src" / "ai" / "prompts.md"
MOCK = '<script src="/__preview/mock-tauri.js"></script>\n    <script src='


def default_config() -> bytes:
    # stdout is the config; cargo's own output (and the compiler's errors, when config.rs
    # or what it uses doesn't build here) goes to the terminal as it comes.
    run = subprocess.run(
        ["cargo", "run", "-q", "--manifest-path", str(HERE / "config-dump" / "Cargo.toml")],
        stdout=subprocess.PIPE,
    )
    if run.returncode != 0:
        sys.exit(f"config-dump failed (cargo exited with {run.returncode}): see cargo's output above")
    return run.stdout


class Handler(http.server.SimpleHTTPRequestHandler):
    config = b"{}"

    def do_GET(self):
        path = self.path.split("?", 1)[0]
        if path == "/__preview/default-config.json":
            return self.send(self.config, "application/json")
        if path == "/__preview/mock-tauri.js":
            return self.send((HERE / "mock-tauri.js").read_bytes(), "text/javascript")
        if path == "/__preview/prompts.md":
            return self.send(PROMPTS.read_bytes(), "text/markdown; charset=utf-8")
        if path in ("/", "/index.html", "/settings.html"):
            page = UI / ("index.html" if path == "/" else path[1:])
            html = page.read_text("utf-8").replace("<script src=", MOCK, 1)
            return self.send(html.encode("utf-8"), "text/html; charset=utf-8")
        return super().do_GET()

    def send(self, body: bytes, kind: str):
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def end_headers(self):
        # The scripts of ui/ too: one of them left over from before an edit breaks the page.
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_message(self, *args):
        pass


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8765
    Handler.config = default_config()
    handler = functools.partial(Handler, directory=str(UI))
    with http.server.ThreadingHTTPServer(("127.0.0.1", port), handler) as server:
        print(f"preview on http://127.0.0.1:{port}/", flush=True)
        server.serve_forever()


if __name__ == "__main__":
    main()
