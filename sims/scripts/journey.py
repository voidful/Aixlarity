"""Run an owner journey through the embedded app, using only disposable data.

The UI and the Git worktree, scheduler and checks are real. The only model is
a scripted Ollama fixture. Nothing from a real home folder is passed to the app.
"""

import argparse
import json
import subprocess
import sys
import threading
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.parse import quote, urlsplit

from playwright.sync_api import expect, sync_playwright

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "experiments/desktop"))
from automatic import App, Model, ThreadingHTTPServer, workspace  # noqa: E402

# Observe the transition, not just the final state after the next poll.
OBSERVER = """() => {
    window.mixed = false;
    new MutationObserver(() => {
        const label = document.querySelector('.drawer header .dim')?.textContent || '';
        if (/Integrated|已整合/.test(label) && document.querySelector('.drawer .changed .body > p.dim'))
            window.mixed = true;
    }).observe(document.body, {childList: true, subtree: true, characterData: true});
}"""


def check(page, app, model, folder, alias, review, output, baseline, early):
    def shot(name):
        page.screenshot(path=output / (name + ".png"))

    app.proc.stdin.write("link\n")
    app.proc.stdin.flush()
    url = json.loads(app.proc.stdout.readline())["link"]
    assert urlsplit(url).hostname == "127.0.0.1"
    # Stop the actual readiness response at the boundary. A short sleep can
    # miss fast machines and cannot tell whether an early shortcut was lost.
    held, requests = [], []

    def intercept(route):
        if not route.request.url.startswith(app.root + "/"):
            return route.abort()
        if route.request.url.endswith("/api/call"):
            method = route.request.post_data_json["method"]
            if method == "goals/plan":
                requests.append(method)
            if early and method == "goals/executors" and not held:
                held.append(route)
                return
        route.continue_()

    page.route("**/*", intercept)
    page.goto(url + "&project=" + quote(str(alias)))
    page.set_default_timeout(30000)
    page.locator(".wish [name=text]").fill(
        "在 guide.md 寫入一行 hello" if review else "Write one line, hello, in guide.md"
    )
    button = page.locator(".wish button.primary[type=submit]")
    if early:
        editor = page.locator(".wish [name=text]")
        if review:
            page.locator("input[name=review-first]").check()
        editor.focus()
        expect(button).to_be_disabled()
        draft = editor.input_value()
        page.keyboard.press("Control+Enter")
        expect(page.locator(".current-plan")).to_contain_text("檢查" if review else "Checking")
        assert len(held) == 1
        shot("checking")
        held[0].continue_()
        expect(button).to_be_enabled()
        expect(editor).to_have_value(draft)
        expect(editor).to_be_focused()
        shot("checked")
        assert not requests and not model.events
        note = page.locator(".draft [role=alert]")
        print(output.name, "early", len(requests), "requests", note.count(), "notices")
        expect(note).to_contain_text("尚未送出" if review else "Not sent", timeout=2000)
        # A later successful run cannot prove that the earlier shortcut was
        # held back. Record the state before trying again, without the draft.
        initial = dict(requests=len(requests), calls=len(model.events), notices=note.count(),
                       preserved=editor.input_value() == draft,
                       focused=editor.evaluate("el => el === document.activeElement"))
        (output / "early.json").write_text(json.dumps(initial, indent=2) + "\n")
    if review:
        page.locator("input[name=review-first]").check()
        shot("compose")
        page.locator(".wish button.primary[type=submit]").click()
        page.locator("button.clip").first.click()
        page.locator(".drawer .told").wait_for()
        assert model.events == ["plan"]
        shot("plan")
        page.evaluate(OBSERVER)
        page.locator(".buttons.last .primary").click()
    else:
        expect(button).to_be_enabled()
        page.keyboard.press("Control+Enter")
    page.locator(".decision.accept").wait_for(timeout=45000)
    assert len(requests) == 1
    assert model.events == ["plan", "work"]
    assert not (folder / "guide.md").exists()
    if review:
        expect(page.locator(".drawer .changed")).to_contain_text(
            "guide.md", timeout=15000
        )
        shot("verified")
        page.keyboard.press("Escape")
    expect(page.locator("[data-result=look]")).to_be_enabled()
    shot("ready")
    metrics = {
        "mixed": page.evaluate("!!window.mixed"),
        "dollars": "$" in page.locator("body").inner_text(),
    }
    look = page.locator("[data-result=look]")
    if review:
        look.click()
    else:
        page.keyboard.press("j")
        page.keyboard.press("Tab")
        expect(look).to_be_focused()
        page.keyboard.press("Enter")
    expect(page.locator(".result nav")).to_contain_text("guide.md")
    expect(page.locator(".result .diff")).to_contain_text("hello")
    shot("diff")
    if review:
        page.locator("[data-result=apply]").click()
        expect(page.locator(".decision.accept")).to_have_count(0)
        assert (folder / "guide.md").read_text().strip() == "hello"
        page.locator("aside.side > div > .buttons button").first.click()
        page.locator(".decision.accept").wait_for()
    page.keyboard.press("Escape")
    page.locator(".result").wait_for(state="detached")
    metrics["focus_on_preview"] = look.evaluate("e => e === document.activeElement")
    assert not (folder / "guide.md").exists()
    assert not subprocess.check_output(["git", "status", "--porcelain"], cwd=folder)
    assert (folder / "README.md").read_text() == "Sample project\n"

    # Wait for the regular summary poll, which deliberately does not run Git.
    def summary(response):
        return (
            response.url.endswith("/api/call")
            and response.request.post_data_json.get("method") == "goals/list"
            and response.request.post_data_json["params"].get("summary")
        )

    # The first poll can race the full load on navigation. Wait until
    # the goal is visible, then observe a subsequent foreground poll.
    page.locator("button.back").press("Enter")
    expect(page.locator(".rail .nav-row span")).to_have_text("1")
    pending = page.wait_for_event("response", predicate=summary, timeout=25000)
    metrics["poll_count"] = len(pending.json()["result"]["goals"])
    # Rendering may happen before *or* after the server poll. Observe
    # the stable state rather than racing a stale count in a screenshot.
    expect(page.locator(".rail .nav-row span")).to_have_text(str(metrics["poll_count"]))
    page.evaluate(
        "() => new Promise(r => requestAnimationFrame(()=>requestAnimationFrame(r)))"
    )
    rows = page.locator(".history .goals li button:first-child")
    metrics["history_rows"] = rows.count()
    metrics["focus_on_goal"] = page.evaluate(
        "!!document.activeElement.closest('.history .goals')"
    )
    metrics["recent"] = any(
        p["path"] == str(folder) for p in app.call("projects/list")["projects"]
    )
    metrics["persisted"] = len(app.call("goals/list", compact=True)["goals"])
    shot("return")
    print(output.name, json.dumps(metrics), flush=True)
    (output / "observed.json").write_text(json.dumps(metrics, indent=2) + "\n")
    if baseline:
        return
    assert metrics == dict(
        mixed=False,
        dollars=False,
        focus_on_preview=True,
        poll_count=1,
        history_rows=1,
        focus_on_goal=True,
        recent=True,
        persisted=1,
    ), metrics
    expect(rows).to_contain_text("Add guide")
    page.keyboard.press("Enter")
    page.locator(".decision.accept").wait_for()
    assert model.events == ["plan", "work"] and not (folder / "guide.md").exists()
    expect(page.locator(".needs-title h2")).to_contain_text(
        "待確認" if review else "Ready to review"
    )
    expect(page.locator(".desk .acts")).to_contain_text(
        "尚未套用到專案" if review else "Your project is unchanged"
    )
    expect(page.locator(".head .back")).to_have_text(
        "所有目標" if review else "All goals"
    )
    shot("reopen")
    # A cross-project switcher must skip the selected goal, even though
    # the canonical path in Recent differs from our symlink.
    page.keyboard.press("g")
    switcher = page.locator("dialog.overview-switcher")
    expect(switcher).to_be_visible()
    expect(switcher).not_to_contain_text("Add guide")
    page.keyboard.press("Escape")
    assert model.events == ["plan", "work"]


def trial(browser, args, engine, review):
    output = args.out / (engine + ("-review" if review else "-auto"))
    output.mkdir(exist_ok=True, parents=True)
    with (
        TemporaryDirectory() as tmp,
        ThreadingHTTPServer(("127.0.0.1", 0), Model) as host,
    ):
        host.events, host.mode = [], "run"
        threading.Thread(target=host.serve_forever, daemon=True).start()
        folder, env = workspace(
            Path(tmp).resolve(), args.binary.resolve(), host.server_port
        )
        alias = folder.parent / "link"
        alias.symlink_to(folder, target_is_directory=True)
        env.update(CFFIXED_USER_HOME=env["HOME"], GIT_CONFIG_NOSYSTEM="1")
        app = App(args.binary.resolve(), folder, env)
        page = browser.new_page(
            locale="zh-TW" if review else "en-US",
            viewport=dict(width=args.width or (1050 if review else 1260), height=740),
        )
        errors = []
        page.on("pageerror", lambda err: errors.append(str(err)))
        try:
            check(page, app, host, folder, alias, review, output, args.baseline, args.early)
            assert not errors, errors
        except Exception:
            page.screenshot(path=output / "failure.png")
            print(errors)
            raise
        finally:
            page.close()
            app.close()
            host.shutdown()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument(
        "--engines", nargs="+", default=["chromium", "webkit", "firefox"]
    )
    parser.add_argument("--baseline", action="store_true")
    parser.add_argument("--early", action="store_true", help="Hold discovery and press the shortcut before the planner appears")
    parser.add_argument("--width", type=int)
    args = parser.parse_args()
    expect.set_options(timeout=20000)
    with sync_playwright() as pw:
        for engine in args.engines:
            opts = (
                dict(firefox_user_prefs={"accessibility.tabfocus": 7})
                if engine == "firefox"
                else {}
            )
            browser = getattr(pw, engine).launch(**opts)
            try:
                for review in (True, False):
                    trial(browser, args, engine, review)
            finally:
                browser.close()
