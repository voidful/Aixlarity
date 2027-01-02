"""Exercise the visible action and the independent dispatch guard.

This test never supplies real credentials. The browser is confined to a
loopback lab and the packaged desktop helper has a fresh HOME and a scripted
model. Deliberately send run=true even for a plan request: the Rust side must
still wait for a person, including when an older client missed a phrase.
"""

import argparse
import json
import sys
import threading
import time
from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory
from uuid import uuid4

from lab import Lab
from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "experiments/desktop"))
from automatic import App, Model, ThreadingHTTPServer, workspace  # noqa: E402

SAMPLES = [
    ("zh-TW", "讓食譜搜尋支援篩選，測試也一起補。\n請整理打算怎麼做，等我說可以再動手。", False),
    ("en-US", "Check the app. Don't make any changes yet.", False),
    ("zh-TW", "先不用動手，只需要評估。", False),
    ("en-US", "Wait until I say go before making changes.", False),
    ("zh-TW", "新增同意按鈕與計畫預覽頁", True),
    ("en-US", "Implement an approval workflow for the release plan", True),
]


@contextmanager
def server(handler):
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as host:
        thread = threading.Thread(target=host.serve_forever, daemon=True)
        thread.start()
        try:
            yield host
        finally:
            host.shutdown()
            thread.join()


def browser_cases(browser, lab, out):
    base = f"http://127.0.0.1:{lab.server_port}/"
    for n, (lang, text, run) in enumerate(SAMPLES):
        # Real, independent contexts: a sticky plan choice in the previous
        # case should not accidentally make the next one pass.
        narrow = n % 3 == 2
        page = browser.new_page(locale=lang,
            viewport={"width": 320 if narrow else 960, "height": 600},
            color_scheme="light" if narrow else "dark")
        try:
            page.route("**/*", lambda r: r.continue_() if r.request.url.startswith(base) else r.abort())
            page.goto(base + "#project=/work/Recipe")
            edit = page.locator(".wish [name=text]")
            edit.fill(text)
            submit = page.locator(".wish button.primary[type=submit]")
            expect(submit).to_be_enabled()
            expect(page.locator(".route-preview")).to_contain_text("Codex")
            check = page.locator("[name=review-first]")
            if n == 0 and browser.browser_type.name == "chromium":
                page.screenshot(path=out / "intent.png")
            locked = check.is_checked() and check.is_disabled()
            with page.expect_request(lambda r: r.url == base + "api/call"
                                     and r.post_data_json["method"] == "goals/plan") as sent:
                edit.press("Control+Enter")
            data = sent.value.post_data_json["params"]
            assert data["text"] == text and data["funding"] == "client"
            yield {"id": n+1, "client": browser.browser_type.name, "expected_run": run,
                   "run": data["run"], "review_locked": locked,
                   "ok": data["run"] == run and locked != run}
        finally:
            page.close()


def backend_case(host, binary, i, text, run):
    with TemporaryDirectory() as tmp:
        host.mode, host.events = "run", []
        folder, env = workspace(Path(tmp).resolve(), binary, host.server_port)
        app = App(binary, folder, env)
        try:
            params = dict(text=text, executor="ollama", funding="client",
                          workers=1, budget_usd=3, run=True, submission=str(uuid4()),
                          quotas={"ollama": {"usd": 3, "workers": 1}})
            goal = app.call("goals/plan", **params)["goal"]
            until = time.monotonic() + 60
            while time.monotonic() < until:
                time.sleep(0.15)
                goal = app.call("goals/view", goal=goal["id"])["goal"]
                if not goal["running"] and host.events:
                    break
            assert not goal["running"] and goal["counts"]["total"] == 1
            assert not (folder / "guide.md").exists()
            assert (folder / "README.md").read_text() == "Sample project\n"
            calls = list(host.events)
            return {"id": i+1, "client": "rust", "expected_run": run,
                    "calls": calls, "state": goal["state"],
                    "ok": calls == (["plan","work"] if run else ["plan"])
                    and (goal["state"] == "finished" if run else goal["mode"] == "draft")}
        finally:
            app.close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--ui", type=Path, default=ROOT / "crates/aixlarity-cli/ui")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--engines", nargs="+", default=["chromium","firefox","webkit"])
    args = parser.parse_args()
    assert __debug__ and args.binary.is_file()
    args.out.mkdir(exist_ok=True, parents=True)
    rows = []
    with server(Model) as host:
        for i, (_, text, run) in enumerate(SAMPLES):
            rows.append(backend_case(host, args.binary.resolve(), i, text, run))
            print(rows[-1], flush=True)
    with server(Lab) as lab, sync_playwright() as pw:
        lab.ui = args.ui.resolve()
        lab.recovered = False
        for name in args.engines:
            browser = getattr(pw, name).launch()
            try:
                rows.extend(browser_cases(browser, lab, args.out))
            finally:
                browser.close()
    (args.out / "consent.json").write_text(json.dumps(rows, indent=2) + "\n")
    print(sum(r["ok"] for r in rows), "of", len(rows), "matched")
    return 0 if all(r["ok"] for r in rows) else 1


if __name__ == "__main__":
    raise SystemExit(main())
