"""Test-only bridge between an isolated mobile install, Worker and CLI.

The account, subscription and model are local fixtures. Check the displayed
owner and absolute project path before granting this single desktop session.
"""

import json
import os
import re
import selectors
import signal
import subprocess as sp
import sys
import threading
from contextlib import contextmanager
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "experiments" / "desktop"))
from automatic import Model, ThreadingHTTPServer, workspace

API = "http://127.0.0.1:61979"
# Stage and verify the same files a developer will install. In this mode
# the relay launcher, CLI, zip and APK all come from the preview folder.
STAGED = (
    ROOT / "target/local-preview"
    if os.environ.get("AIXLARITY_TEST_PACKAGED") == "1"
    else None
)
BINARY = (
    STAGED / "Aixlarity Local.app/Contents/Helpers/aixlarity"
    if STAGED
    else ROOT / "target/debug/aixlarity"
)


@contextmanager
def fixture():
    proc = sp.Popen(
        [STAGED / "啟動本機測試.command", "--stop-on-eof"]
        if STAGED
        else [
            "node",
            "tests/mobile.mjs",
            "--simulator",
            "61979",
            "--pro-fixture",
            "--stop-on-eof",
        ],
        cwd=ROOT / "cloud",
        stdin=sp.PIPE,
        stdout=sp.PIPE,
        text=True,
    )
    try:
        # The local launcher also shows two short instructions.
        assert any("loopback Worker" in proc.stdout.readline() for _ in range(3))
        assert "Pro fixture " + API in proc.stdout.readline()
        yield
    finally:
        proc.stdin.close()
        try:
            rc = proc.wait(timeout=15)
        except sp.TimeoutExpired:
            proc.terminate()
            proc.wait(timeout=5)
            raise
        assert rc == 0, "isolated Worker failed or detected an outbound call"


@contextmanager
def link(root, pairing):
    account, code = pairing.read_text().splitlines()
    pairing.unlink()
    assert re.fullmatch(r"#[a-fA-F0-9-]{36}", account)
    assert re.fullmatch(r"[A-Z2-9]{10}\.[\w-]{22}", code, re.ASCII)
    with ThreadingHTTPServer(("127.0.0.1", 0), Model) as host:
        host.events, host.mode = [], "run"
        threading.Thread(target=host.serve_forever, daemon=True).start()
        folder, env = workspace(root, BINARY, host.server_port)
        # Use the same private process pipes as the Mac window. Check
        # exactly which account, project and tools the confirmation names.
        env["AIXLARITY_PHONE_PREVIEW_PORT"] = API.rsplit(":", 1)[1]
        proc = sp.Popen(
            [BINARY, "app", "--shell"],
            cwd=folder,
            env=env,
            stdin=sp.PIPE,
            stderr=sp.DEVNULL,
            stdout=sp.PIPE,
        )

        def exchange(expected, **message):
            proc.stdin.write(json.dumps(message).encode() + b"\n")
            proc.stdin.flush()
            with selectors.DefaultSelector() as selector:
                selector.register(proc.stdout, selectors.EVENT_READ)
                reply = b""
                while len(reply) < 16384 and selector.select(20):
                    chunk = os.read(proc.stdout.fileno(), 4096)
                    if not chunk:
                        break
                    reply += chunk
                    while b"\n" in reply:
                        line, reply = reply.split(b"\n", 1)
                        item = json.loads(line)
                        if "phone" not in item:
                            continue
                        if item["phone"] != expected:
                            raise RuntimeError("Unexpected desktop pairing state")
                        return item
            raise RuntimeError("No desktop confirmation")

        try:
            proof = exchange("confirm", phone="begin", project=str(folder), code=code)
            if (
                proof["account"] != account
                or proof["project"] != str(folder)
                or proof["tools"] != ["ollama"]
                or not re.fullmatch(r"[A-F0-9]{6}", proof["reference"])
                or code.split(".")[1] in json.dumps(proof)
                or host.events
            ):
                raise RuntimeError("Unexpected test credentials or project")
            exchange("linked", phone="allow", confirmation=proof["confirmation"])
            del proof, account, code
            print("Matched the disposable account and project.", flush=True)
            try:
                yield
            finally:
                print("Test model calls:", host.events, flush=True)
            exchange("ended", phone="end")
            assert host.events == ["plan", "work", "plan"], host.events
            assert not (folder / "guide.md").exists()
            assert not sp.check_output(["git", "diff", "HEAD"], cwd=folder, env=env)
            print(
                "One run, one review draft, unchanged original repository.", flush=True
            )
        finally:
            if proc.poll() is None:
                proc.send_signal(signal.SIGINT)
                proc.wait(timeout=18)
            host.shutdown()
