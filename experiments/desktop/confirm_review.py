"""Optional browser leg of cargo test --test supervised_goal.

The Rust test provides a disposable, trusted, PAUSED goal and verifies the
result on disk after this browser exits. No command may start a real agent.
"""
import os
from pathlib import Path
import shutil
import sys
from urllib.parse import urlsplit

from panel import address, expect, require, sync_playwright
from recap import desktop


def main(binary, goal, commit, review, browser):
    folder = Path.cwd()
    require(folder.name == "Orders" and Path(os.environ["HOME"]).parent == folder.parent,
            "Expected the test's private project")
    require(browser in {"chromium", "firefox", "webkit"}, "Unknown browser")
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    executable = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    opts = {"executable_path": executable} if browser == "chromium" else {}
    errors, actions = [], []
    with desktop(binary, os.environ.copy(), folder.parent) as server, sync_playwright() as pw, \
            getattr(pw, browser).launch(**opts) as engine:

        def route(r):
            url = urlsplit(r.request.url)
            if url.scheme != "http" or url.netloc != origin.netloc:
                errors.append("Tried to leave the local server")
                return r.abort()
            if url.path != "/api/call":
                return r.continue_()
            body = r.request.post_data_json
            method, params = body["method"], body["params"]
            if method == "goals/executors":
                return r.fulfill(json={"result": {"executors": [
                    {"id": item, "models": []} for item in ("claude", "codex")
                ]}})
            if method in {"goals/list", "goals/view", "goals/agents", "goals/dossier", "goals/ticket_diff",
                          "goals/recap", "goals/files", "goals/sizes", "projects/list", "share/state"}:
                return r.continue_()
            if method == "goals/command" and params.get("goal") == goal and params["command"] == {
                    "do": "confirm_review", "ticket": "orders", "commit": commit, "review": int(review)}:
                actions.append(method)
                return r.continue_()
            errors.append("Unexpected request " + method)
            return r.abort()

        for language, width in [("en-US", 1280), ("zh-TW", 375)]:
            # Each browser context needs its own single-use owner link.
            link = address(server, folder, goal)
            origin = urlsplit(link)
            require(origin.hostname == "127.0.0.1", "Expected a local server")
            zh = language == "zh-TW"
            ctx = engine.new_context(locale=language, viewport={"width": width, "height": 875},
                                     reduced_motion="reduce", has_touch=zh)
            ctx.route("**/*", route)
            page = ctx.new_page()
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.set_default_timeout(6000)
            try:
                page.goto(link)
                action = page.get_by_role("button", name="查看風險並決定是否整合" if zh else "Inspect risks and decide")
                action.click()
                proof = page.locator(".drawer .proof")
                expect(proof).to_contain_text("The export is readable.")
                expect(proof).to_contain_text(commit)
                expect(proof).to_contain_text("claude-example")
                expect(proof).to_contain_text("gpt-example")
                expect(proof).to_contain_text("data/orders.csv")
                expect(page.locator(".drawer")).to_contain_text("102,15")
                button = proof.locator(".decision-proof button")
                button.click()
                require(not actions, "Submitted before checking the box")
                require(page.evaluate("document.documentElement.scrollWidth <= innerWidth + 1"), "Page overflow")
                if zh:
                    proof.locator("input[name=inspected]").check()
                    button.click()
                    expect(action).to_have_count(0)
                    require(len(actions) == 1, "Exactly one approval should be sent")
                require(not errors, str(errors))
                print(browser, language, "review binding OK")
            except Exception:
                print("Errors:", errors, "Approvals:", len(actions))
                print(page.locator("body").inner_text()[:650])
                raise
            finally:
                ctx.close()


if __name__ == "__main__":
    main(*sys.argv[1:])
