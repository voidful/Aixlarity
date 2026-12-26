"""Run against an already started, disposable loopback Worker with ALLOW_RECOVERY=true.

python3 cloud/tests/bridge_smoke.py target/debug/aixlarity http://127.0.0.1:8787
"""
import http.client
import json
import os
from pathlib import Path
import re
import selectors
import signal
import subprocess
import sys
import tempfile
import time
import uuid


class Failure(Exception):
    """Only messages authored in this file should reach stdout or stderr."""


def require(ok, message):
    if not ok:
        raise Failure(message)


class Worker:
    def __init__(self, origin):
        match = re.fullmatch(r"http://(127\.0\.0\.1|\[::1\]):([0-9]{1,5})", origin)
        require(match and 1 <= int(match[2]) <= 65535, "Expected an HTTP loopback IP and explicit port")
        self.origin = origin
        self.host, self.port = match[1].strip("[]"), int(match[2])
        self.token = None

    def api(self, method, path, body=None):
        # No proxies, redirects, external hosts, raw errors or response logging.
        conn = http.client.HTTPConnection(self.host, self.port, timeout=5)
        headers = {"Content-Type": "application/json"}
        if self.token:
            headers["Authorization"] = "Bearer " + self.token
        try:
            conn.request(method, path, json.dumps(body) if body is not None else None, headers)
            reply = conn.getresponse()
            require(200 <= reply.status < 300, f"Worker rejected {method} request (HTTP {reply.status})")
            return json.loads(reply.read(65536))
        finally:
            conn.close()


def until(operation, message, timeout=35):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = operation()
        if result:
            return result
        time.sleep(0.5)
    raise Failure(message)


def stop(process):
    if process.poll() is None:
        process.send_signal(signal.SIGINT)
        try:
            process.wait(timeout=6)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def confirm(process, code, owner):
    require(re.fullmatch("[A-Z0-9]{10}", code), "Unexpected pairing code format")
    process.stdin.write((code + "\n").encode())
    process.stdin.flush()
    # Check the displayed account before sending the second line. Use a bounded
    # read so a broken CLI cannot hang the test or dump credentials on failure.
    with selectors.DefaultSelector() as ready:
        ready.register(process.stderr, selectors.EVENT_READ)
        prompt = b""
        while b"Type yes to share:" not in prompt:
            require(ready.select(12), "CLI did not request local confirmation")
            chunk = os.read(process.stderr.fileno(), 4096)
            require(chunk and len(prompt) < 8192, "Pairing failed before local confirmation")
            prompt += chunk
    require(("Account: #" + owner).encode() in prompt.splitlines(), "Paired with the wrong account")
    require(code.encode() not in prompt, "The CLI printed the pairing code")


def exercise(binary, worker, owner, root):
    home, repo = root / "home", root / "repo"
    home.mkdir()
    repo.mkdir()
    env = {"PATH": os.environ["PATH"], "HOME": str(home), "AIXLARITY_TRUST": "1",
           "GIT_CONFIG_NOSYSTEM": "1", "GIT_TERMINAL_PROMPT": "0"}
    local = dict(cwd=repo, env=env, stderr=subprocess.DEVNULL)

    def run(*args, check=True):
        return subprocess.run(args, **local, stdout=subprocess.PIPE, check=check, timeout=8)

    run("git", "init", "-q")
    run("git", "-c", "user.name=test", "-c", "user.email=test@example.org",
        "commit", "--allow-empty", "-qm", "initial")
    run(binary, "trust", "set", "trusted")
    goal = root / "goal.json"
    goal.write_text(json.dumps({
        "title": "private-demo", "executor": "fake", "allow_unsandboxed_checks": True,
        "limits": {"workers": 1}, "tickets": [{
            "id": "private-ticket", "title": "private-work",
            "instructions": "sleep 120000\nwrite private-file private-content",
            "mandate": {"write": ["private-file"]},
            "checks": [{"name": "private-check", "run": "test -s private-file"}],
        }, {
            "id": "private-later", "title": "private-step", "depends_on": ["private-ticket"],
            "instructions": "write private-second private-content",
            "mandate": {"write": ["private-second"]},
            "checks": [{"name": "private-check", "run": "test -s private-second"}],
        }]
    }))

    def status():
        result = run(binary, "goal", "status", "--json", check=False)
        return json.loads(result.stdout) if result.returncode == 0 else {}

    runner = subprocess.Popen([binary, "goal", "run", goal, "--yes"], **local,
                              stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
    try:
        def active():
            require(runner.poll() is None, "Fake goal ended before pairing")
            current = status()
            return current.get("counts", {}).get("working") == 1 and current["id"]

        goal_id = until(active, "Fake goal did not start", 12)
        pair = worker.api("POST", "/v1/pair", {})
        bridge = subprocess.Popen([binary, "mobile", goal_id, "--server", worker.origin],
                                  cwd=repo, env=env, stdin=subprocess.PIPE,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        try:
            confirm(bridge, pair["code"], owner)

            def devices():
                data = worker.api("GET", "/v1/me")
                require(data["account"]["id"] == owner, "Unexpected account")
                require("private-" not in json.dumps(data), "Private goal data reached the phone")
                return data["devices"]

            require(not any(d.get("status") for d in devices()), "Status shared before local confirmation")
            bridge.stdin.write(b"yes\n")
            bridge.stdin.flush()

            def progress():
                require(bridge.poll() is None, "CLI stopped before syncing")
                return next((d for d in devices() if d["online"] and d.get("status")), None)

            device = until(progress, "Phone never received a status")
            require(device["label"] == "Aixlarity" and device["allowResume"] is False, "Unsafe defaults")
            view = device["status"]
            require(view["state"] == "running" and view["working"] == 1, "Wrong fake goal status")
            require(view["dispatch"] == {"prerequisite": 1}, "Wrong dispatch counts")
            path = "/v1/devices/" + str(uuid.UUID(device["id"]))
            result = worker.api("POST", path + "/command", {"action": "pause", "sequence": view["sequence"]})
            require(result["ok"], "Pause was refused")

            def paused():
                device = progress()
                if not device or device["status"]["state"] != "paused":
                    return False
                command = device.get("command") or {}
                return command.get("action") == "pause" and command.get("result") == "applied"

            until(paused, "Pause did not reach both the CLI and phone")
            require(status()["state"] == "paused", "The local goal did not pause")
            require(not (repo / "private-file").exists(), "Fake work reached the original project")
            require(worker.api("DELETE", path)["ok"], "Device revocation failed")
            require(bridge.wait(timeout=22) == 0 and not devices(), "CLI did not stop on revocation")
        finally:
            stop(bridge)
    finally:
        stop(runner)


def main():
    require(len(sys.argv) == 3, "Usage: bridge_smoke.py <aixlarity> http://127.0.0.1:<port>")
    worker = Worker(sys.argv[2])
    binary = Path(sys.argv[1]).resolve(strict=True)
    require(binary.is_file() and os.access(binary, os.X_OK), "Expected an executable")
    with tempfile.TemporaryDirectory(prefix="aixlarity-mobile-") as folder:
        auth = worker.api("POST", "/v1/auth/register", {})
        worker.token = auth["token"]
        try:
            exercise(binary, worker, auth["account"]["id"], Path(folder))
        finally:
            removed = worker.api("DELETE", "/v1/account", {"recovery": auth["recovery"]})
            require(removed["ok"], "Temporary account deletion failed")
    print("PASS · paired locally, synced counters, paused a fake goal, revoked and deleted the test account")


if __name__ == "__main__":
    try:
        main()
    except Failure as error:
        sys.exit(str(error))
    except Exception as error:
        sys.exit("Smoke test failed (" + type(error).__name__ + "). Check the local Worker and CLI.")
