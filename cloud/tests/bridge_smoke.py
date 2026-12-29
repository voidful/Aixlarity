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

    def api(self, method, path, body=None, *, expected=200):
        # No proxies, redirects, external hosts, raw errors or response logging.
        conn = http.client.HTTPConnection(self.host, self.port, timeout=5)
        headers = {"Content-Type": "application/json"}
        if self.token:
            headers["Authorization"] = "Bearer " + self.token
        try:
            conn.request(method, path, json.dumps(body) if body is not None else None, headers)
            reply = conn.getresponse()
            require(reply.status == expected, f"Unexpected {method} result (HTTP {reply.status})")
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


def exercise(binary, worker, owner, root, *, change_budget, paid):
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
        # A quiet, sleeping agent alone cannot exercise the gap between
        # heartbeats. A second ticket should integrate during that gap.
        "limits": {"workers": 2}, "tickets": [{
            "id": "private-quick", "title": "private-progress",
            "instructions": "sleep 6000\nwrite private-fast ok",
            "mandate": {"write": ["private-fast"]},
            "checks": [{"name": "private-fast-check", "run": "test -s private-fast"}],
        }, {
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
            return current.get("counts", {}).get("working") == 2 and current["id"]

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

            require(not any(d.get("status") or d.get("progress") for d in devices()),
                    "Status shared before local confirmation")
            bridge.stdin.write(b"yes\n")
            bridge.stdin.flush()

            def progress():
                require(bridge.poll() is None, "CLI stopped before syncing")
                return next((d for d in devices() if d["online"] and d.get("progress")), None)

            device = until(progress, "Phone never received a status")
            require(device["label"] == "Aixlarity" and device["allowResume"] is False, "Unsafe defaults")
            path = "/v1/devices/" + str(uuid.UUID(device["id"]))
            if not paid:
                require(device["status"] is None and device["command"] is None, "Free exposed details")
                require(device["progress"] == {"integrated": 0, "total": 3}, "Unexpected free summary")
                for action in ("pause", "resume", "drain"):
                    result = worker.api("POST", path + "/command", {"action": action, "sequence": 1}, expected=403)
                    require(result == {"error": "pro_required"}, "Free command was not rejected")
                require(status()["state"] == "running", "Desktop should still be running")
                require(worker.api("DELETE", path)["ok"], "Device revocation failed")
                require(bridge.wait(timeout=22) == 0 and not devices(), "CLI did not stop on revocation")
                return
            view = device["status"]
            require(view["state"] == "running" and view["working"] == 2 and view["integrated"] == 0,
                    "Both agents must still be working on the first heartbeat")
            require(view["dispatch"] == {"prerequisite": 1}, "Wrong dispatch counts")
            result = worker.api("POST", path + "/command", {"action": "pause", "sequence": view["sequence"]})
            require(result["ok"], "Pause was refused")
            # The same progress happens in both runs. A local decision in
            # the gap must still fence the phone's previous view of the goal.
            if change_budget:
                run(binary, "goal", "budget", "250", "--goal", goal_id)
            expected = "stale" if change_budget else "applied"
            state = "running" if change_budget else "paused"

            def receipt():
                device = progress()
                if not device:
                    return False
                command = device.get("command") or {}
                require(command.get("result") in ("pending", expected), "Expected pause result " + expected)
                return (device["status"]["state"] == state and command.get("action") == "pause"
                        and command.get("result") == expected and device)

            seen = until(receipt, "Phone did not show the expected outcome")["status"]
            current = status()
            require(seen["integrated"] == 1 and current["counts"]["integrated"] == 1,
                    "A ticket must integrate while the request is pending")
            require(current["state"] == state, "Unexpected local state after the phone request")
            if change_budget:
                require(seen["sequence"] > view["sequence"] and seen["working"] == 1,
                        "Local budget change did not invalidate the old request")
            require(not list(repo.glob("private-*")), "Fake work reached the original project")
            require(worker.api("DELETE", path)["ok"], "Device revocation failed")
            require(bridge.wait(timeout=22) == 0 and not devices(), "CLI did not stop on revocation")
        finally:
            stop(bridge)
    finally:
        stop(runner)


def main():
    paid = sys.argv[3:] == ["--pro-fixture"]
    require(len(sys.argv) == 3 or paid, "Usage: bridge_smoke.py <aixlarity> http://127.0.0.1:<port> [--pro-fixture]")
    worker = Worker(sys.argv[2])
    binary = Path(sys.argv[1]).resolve(strict=True)
    require(binary.is_file() and os.access(binary, os.X_OK), "Expected an executable")
    auth = worker.api("POST", "/v1/auth/register", {})
    worker.token = auth["token"]
    try:
        for change_budget in ((False, True) if paid else (False,)):
            with tempfile.TemporaryDirectory(prefix="aixlarity-mobile-") as folder:
                exercise(binary, worker, auth["account"]["id"], Path(folder), change_budget=change_budget, paid=paid)
    finally:
        removed = worker.api("DELETE", "/v1/account", {"recovery": auth["recovery"]})
        require(removed["ok"], "Temporary account deletion failed")
    print("PASS · pause applied during progress, stale after a local budget change, both links revoked and account deleted"
          if paid else "PASS · one summary, commands blocked, link revoked and account deleted")


if __name__ == "__main__":
    try:
        main()
    except Failure as error:
        sys.exit(str(error))
    except Exception as error:
        sys.exit("Smoke test failed (" + type(error).__name__ + "). Check the local Worker and CLI.")
