"""Local-only smoke for the real scheduler using a disposable model endpoint.

No account, model key, real git history, phone or external traffic is required.
"""

import argparse
import json
import subprocess
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.parse import parse_qs, urlsplit
from urllib.request import ProxyHandler, Request, build_opener
from uuid import uuid4

MODEL = "qwen-test"
TEXT = "新增一份說明，保留這行原文。📋"
DECISION = {
    "choice": "新增獨立的使用說明",
    "alternative": "把操作步驟加到 README",
    "reason": "讓新讀者可直接開啟操作說明",
    "impact": "讀者可以單獨開啟 guide.md",
    "reversibility": "reversible",
}
TICKET = {
    "id": "note",
    "title": "Add a note",
    "instructions": "Write hello to guide.md",
    "depends_on": [],
    "relies_on": [],
    "promise": "",
    "write": ["guide.md"],
    "checks": [{"name": "Read the note", "run": "grep -q hello guide.md"}],
    "decision": DECISION,
}


class Model(BaseHTTPRequestHandler):
    def send(self, obj):
        body = json.dumps(obj).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        assert self.path in ("/api/tags", "/v1/models")
        assert "Authorization" not in self.headers
        self.send({"models": [{"name": MODEL}], "data": [{"id": MODEL}]})

    def do_POST(self):
        assert self.path == "/v1/chat/completions"
        assert "Authorization" not in self.headers
        packet = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert packet["model"] == MODEL
        prompt = json.loads(packet["messages"][-1]["content"])
        assert "NEVER_SHARE_MARKER" not in str(prompt)
        assert "README.md" in prompt["files"]
        task = self.server.mode
        if "add" in prompt["schema"]["properties"]:
            self.server.events.append("plan")
            answer = {
                "title": "Add guide",
                "note": "One ticket",
                "add": [getattr(self.server, "ticket", TICKET)],
                "change": [],
                "remove": [],
                "areas": [],
            }
        else:
            self.server.events.append("work")
            assert DECISION["alternative"] not in json.dumps(packet["messages"], ensure_ascii=False)
            assert DECISION["reason"] not in json.dumps(packet["messages"], ensure_ascii=False)
            answer = {
                "summary": "Wrote the guide",
                "files": [{"path": "guide.md", "content": "hello\n"}],
            }
            if task == "scope":
                answer["files"].append({"path": "README.md", "content": "not allowed"})
        message = {"content": json.dumps(answer)}
        if task == "refuse":
            message["refusal"] = "declined"
        self.send(
            {"model": MODEL, "choices": [{"message": message, "finish_reason": "stop"}]}
        )

    def log_message(self, *args):
        pass


def workspace(root, binary, port):
    folder = root / "example"
    folder.mkdir()
    home = root / "home"
    home.mkdir()
    env = {
        "HOME": str(home),
        "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
        "LANG": "en_US.UTF-8",
        "SHELL": "/bin/sh",
        "TMPDIR": str(root),
        "AIXLARITY_OLLAMA_MODEL": MODEL,
        "AIXLARITY_OLLAMA_PORT": str(port),
    }

    def cmd(*args):
        return subprocess.run(
            list(args), check=True, env=env, cwd=folder, capture_output=True
        )

    cmd("git", "init", "-q")
    (folder / "README.md").write_text("Sample project\n")
    (folder / ".env").write_text("NEVER_SHARE_MARKER")
    (folder / "credentials.txt").write_text("NEVER_SHARE_MARKER")
    (folder / "private.txt").write_text("Authorization: Bearer NEVER_SHARE_MARKER")
    (folder / "shortcut").symlink_to(folder / "credentials.txt")
    cmd("git", "add", "-A")
    cmd(
        "git",
        "-c",
        "user.email=fixture@example.invalid",
        "-c",
        "user.name=Fixture",
        "commit",
        "-qm",
        "one",
    )
    cmd(binary, "trust", "set", "trusted", folder)
    return folder, env


class App:
    def __init__(self, binary, folder, env):
        self.folder = str(folder)
        self.proc = subprocess.Popen(
            [binary, "app", "--shell"],
            cwd=folder,
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
        )
        self.proc.stdin.write("link\n")
        self.proc.stdin.flush()
        while line := self.proc.stdout.readline():
            link = json.loads(line).get("link")
            if link:
                break
        info = urlsplit(link)
        self.root = f"http://{info.netloc}"
        assert info.hostname == "127.0.0.1"
        self.headers = {"Origin": self.root}
        self.http = build_opener(ProxyHandler({}))
        entry = self.post("/api/enter", parse_qs(info.fragment)["enter"][0])
        self.headers["Authorization"] = "Bearer " + entry["key"]

    def post(self, path, body):
        with self.http.open(
            Request(self.root + path, data=body.encode(), headers=self.headers),
            timeout=20,
        ) as r:
            return json.load(r)

    def call(self, method, **params):
        out = self.post(
            "/api/call",
            json.dumps({"project": self.folder, "method": method, "params": params}),
        )
        if "error" in out:
            raise ValueError(out["error"])
        return out["result"]

    def close(self):
        self.proc.stdin.close()
        self.proc.wait(timeout=10)


def trial(binary, root, host, mode):
    host.mode = mode
    host.events = []
    folder, env = workspace(root, binary, host.server_port)
    app = App(binary, folder, env)
    try:
        sources = app.call("goals/executors", funding="client")
        local = next(s for s in sources["executors"] if s["id"] == "ollama")
        assert local["local"] and not local["problem"], local
        assert sources["machine"]["sandbox"], "This check needs a real sandbox"
        plan = {
            "text": TEXT,
            "executor": "ollama",
            "funding": "client",
            "workers": 1,
            "budget_usd": 3,
            "quotas": {"ollama": {"usd": 3, "workers": 1}},
            "run": mode != "review",
        }
        try:
            app.call("goals/plan", **(plan | {"funding": "api"}))
            raise AssertionError("accepted incompatible source")
        except ValueError:
            pass
        if mode == "run":
            previous = app.call("goals/executors", funding="api")
            # No live credentials. Even with a second window pointing at
            # the same service, a stale request must stop before planning.
            dummy = "fixture-only-placeholder"
            updated = app.call("goals/key", executor="openai", funding="api", key=dummy)
            assert dummy not in json.dumps(updated)
            assert updated["key_revision"] > previous["key_revision"]
            try:
                app.call(
                    "goals/plan",
                    **(
                        plan
                        | {
                            "funding": "api",
                            "key_revision": previous["key_revision"],
                        }
                    ),
                )
                raise AssertionError("accepted a different session credential")
            except ValueError as err:
                assert "API key changed" in str(err), str(err)
            assert not host.events
            app.call("goals/key", executor="openai", funding="api", key=None,
                     key_revision=updated["key_revision"])
        plan["submission"] = str(uuid4())
        with ThreadPoolExecutor(2) as pool:
            one, two = pool.map(
                lambda _: app.call("goals/plan", **plan)["goal"], range(2)
            )
        assert one["id"] == two["id"]
        goal = one
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            time.sleep(0.15)
            goal = app.call("goals/view", goal=goal["id"])["goal"]
            if not goal["running"] and (host.events or goal["state"] != "draft"):
                break
        print(mode, host.events, goal["state"], goal["counts"], flush=True)
        assert not (folder / "guide.md").exists()
        assert (folder / "README.md").read_text() == "Sample project\n"
        assert goal["funding"] == "client"
        assert app.call("goals/plan", **plan)["goal"]["id"] == goal["id"]
        assert len(app.call("goals/list")["goals"]) == 1
        report = app.call("goals/explain", goal=goal["id"])
        if mode != "refuse":
            decision, = report["tickets"]
            assert decision["decision"] == DECISION
            assert decision["proven"] == (mode == "run")
            dossier = app.call("goals/dossier", goal=goal["id"], ticket="note")
            assert "decision" not in dossier["spec"], "A guest can open this ticket view"
        if mode == "run":
            assert (
                host.events == ["plan", "work"] and goal["counts"]["integrated"] == 1
            ), goal
            assert goal["state"] == "finished", goal
        elif mode == "review":
            assert (
                host.events == ["plan"]
                and goal["counts"]["total"] == 1
                and goal["mode"] == "draft"
            ), goal
            pending, = report["plan_decisions"]
            assert goal["has_plan_decisions"] and pending["decision"] == DECISION
        elif mode == "refuse":
            assert host.events == ["plan"] and goal["counts"]["total"] == 0, goal
            assert not report["tickets"] and not report.get("plan_decisions")
        elif mode == "scope":
            assert "work" in host.events and goal["counts"]["integrated"] == 0, goal
        return dict(calls=list(host.events), state=goal["state"], integrated=goal["counts"]["integrated"],
                    tickets=goal["counts"]["total"])
    finally:
        app.close()


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", type=Path, default=Path("target/debug/aixlarity"))
    ap.add_argument("--case", choices=["run", "review", "refuse", "scope"])
    ap.add_argument("--out", type=Path)
    a = ap.parse_args()
    results = {}
    server = ThreadingHTTPServer(("127.0.0.1", 0), Model)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        for mode in [a.case] if a.case else ["run", "review", "refuse", "scope"]:
            with TemporaryDirectory() as tmp:
                results[mode] = trial(a.binary.resolve(), Path(tmp).resolve(), server, mode)
        if a.out:
            a.out.mkdir(exist_ok=True, parents=True)
            (a.out / "runs.json").write_text(json.dumps(results, indent=2) + "\n")
    finally:
        server.shutdown()
        server.server_close()
