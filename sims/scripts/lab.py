"""Loopback only. No account, shell, credentials, actual model, or outbound connection.

The same fixture drives the interview and regression sessions. Read-only copies
of the real UI run in the browser. End-to-end tests exercise the separate
runtime and scheduler with their own temporary git repositories.
"""

import argparse
import json
import time
from http.server import BaseHTTPRequestHandler
from http.server import ThreadingHTTPServer as _Server
from pathlib import Path
from urllib.parse import urlsplit


def preflight(funding, blocked=False, spent=False):
    now = int(time.time() * 1000)
    offers = []
    for name, capacity, left in [
        ("claude", 20, 46),
        ("codex", 16, 0 if spent else 76),
        ("gemini", 4, None),
        ("antigravity", 8, None),
        ("copilot", 3, None),
    ]:
        use = (name == "gemini") if funding == "api" else (name != "gemini")
        problem = None
        if blocked or name == "copilot" or not use:
            problem = {
                "says": "Codex is not signed in." if name == "codex" else "Setup needed"
            }
        offers.append(
            {
                "id": name,
                "compatible": use,
                "models": ["small", "large"],
                "problem": problem,
                "most_workers": capacity,
                "version": "Fixture",
                "window": None
                if left is None
                else {"percent_left": left, "until": now + 120000},
            }
        )
    offers.append({"id": "fake", "models": [], "most_workers": 100})
    return {
        "funding": funding,
        "executors": offers,
        "inventory": ["Muse Code", "Grok Build", "OpenCode"],
        "machine": {
            "processors": 8,
            "free_bytes": 40 * 2**30,
            "sandbox": True,
            "low_disk": False,
            "checked_at": now,
        },
    }


def response(method, params, bad=False, spent=False, path="/work/Recipe"):
    return {
        "goals/list": {
            "workspace": path,
            "trusted": True,
            "goals": [],
            "prices": {},
            "recent": {},
        },
        "goals/files": {"files": []},
        "goals/sizes": {"sizes": {}},
        "goals/folders": {"folders": []},
        "projects/list": {
            "projects": [{"name": "Recipe", "path": path, "goals": 0, "activity": []}],
            "shelf": "/work",
        },
        "projects/browse": {
            "path": "/work",
            "folders": [{"path": path, "name": "Recipe", "repository": True}],
        },
        "projects/open": {"repository": True, "path": path},
        "goals/executors": preflight(params.get("funding"), blocked=bad, spent=spent),
    }.get(method, {})


class ThreadingHTTPServer(_Server):
    # Three fresh browser engines request dozens of ES modules at once.
    # The default Python 3.12 queue holds only five connections.
    request_queue_size = 128


class Lab(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def handle(self):
        try:
            super().handle()
        except (ConnectionResetError, BrokenPipeError):
            # Closing a browser context discards its idle keep-alive sockets.
            # The browser separately records any failed asset requests.
            pass

    def send(self, data, content="application/json"):
        if isinstance(data, dict):
            data = json.dumps(data).encode()
        self.send_response(200)
        self.send_header("Content-Type", content)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        name = urlsplit(self.path).path[1:] or "index.html"
        if self.server.ui.joinpath(name).parent != self.server.ui:
            return self.send_error(404)
        kind = {
            ".html": "text/html",
            ".js": "text/javascript",
            ".css": "text/css",
            ".svg": "image/svg+xml",
        }.get(Path(name).suffix)
        file = self.server.ui / name
        if not kind or not file.is_file() or file.is_symlink():
            return self.send_error(404)
        self.send(file.read_bytes(), kind + "; charset=utf-8")

    def do_POST(self):
        data = self.rfile.read(
            min(1 << 20, int(self.headers.get("Content-Length", "0")))
        )
        if self.path == "/api/follow":
            self.send_response(200)
            self.send_header("Content-Type", "application/x-ndjson")
            self.send_header("Connection", "close")
            self.close_connection = True
            self.end_headers()
            for _ in range(600):
                try:
                    self.wfile.write(b"\n")
                    self.wfile.flush()
                except (ConnectionError, OSError):
                    break
                time.sleep(1)
            return
        if self.path != "/api/call":
            return self.send({})
        req = json.loads(data)
        method = req["method"]
        params = req.get("params") or {}
        project = req.get("project") or "/work/Recipe"
        if method == "goals/plan":
            # Do not store user text or keys, even in the test facility.
            print(
                "Plan captured",
                {
                    k: params.get(k)
                    for k in [
                        "executor",
                        "funding",
                        "workers",
                        "budget_usd",
                        "run",
                        "team",
                        "reviewer",
                    ]
                },
                flush=True,
            )
            return self.send(
                {
                    "error": "Test only · Received. No AI was used. 測試已收到，未使用 AI。"
                }
            )
        bad = (
            project.endswith("/Recover")
            and method == "goals/executors"
            and not self.server.recovered
        )
        if bad:
            self.server.recovered = True
        return self.send(
            {
                "result": response(
                    method, params, bad, project.endswith("/Full"), project
                ),
                "at": int(time.time() * 1000),
            }
        )

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--ui", type=Path, default=Path("crates/aixlarity-cli/ui"))
    ap.add_argument("--port", type=int, default=0)
    opt = ap.parse_args()
    server = ThreadingHTTPServer(("127.0.0.1", opt.port), Lab)
    server.ui = opt.ui.resolve()
    server.recovered = False
    print("http://127.0.0.1:" + str(server.server_port), flush=True)
    server.serve_forever()
