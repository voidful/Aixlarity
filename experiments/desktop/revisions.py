"""Two owners revise the same paused job without silently overwriting a draft."""
import argparse
import json
import shutil
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

from panel import LIST_VIEW
from pending_requests import seed
from recap import DesktopTab, address, desktop, expect, require, sync_playwright


class Editor(DesktopTab):
    def __init__(self, *args, **kwargs):
        self.commands = []
        self.expected = None
        super().__init__(*args, **kwargs)

    def route(self, route):
        target = urlsplit(route.request.url)
        if target.scheme == "http" and target.netloc == self.origin and target.path == "/api/call":
            body = route.request.post_data_json
            if body["method"] == "goals/specs" and body["params"]["tickets"] == ["report-3"]:
                return route.continue_()
            if body["method"] == "goals/command":
                cmd = body["params"]["command"]
                self.commands.append(cmd)
                if (cmd["do"] == "selected" and cmd["action"] == self.expected
                        and [v["ticket"] for v in cmd["versions"]] == ["report-3"]):
                    self.expected = None
                    return route.continue_()
                if cmd["do"] == "revise" and len(cmd["changes"]) == 1:
                    spec = cmd["changes"][0]
                    if (spec["id"], spec["title"], cmd["restart"]) == self.expected:
                        self.expected = None
                        return route.continue_()
                self.errors.append("Unexpected change or restart")
                return route.abort()
        return super().route(route)


def exercise(root, binary, browser, locale, width, shots):
    env, folder, run, goal, view = seed(root, binary, locale, 2)
    run(binary, "goal", "pause", view["id"], "--json", allow_wait=True)

    def status():
        return json.loads(run(binary, "goal", "status", view["id"], "--json", allow_wait=True))

    zh = locale == "zh-TW"
    mine = "合併分店報表" if zh else "Combine branch reports"
    theirs = "核對退貨記錄" if zh else "Review returns"
    path = "reports/3"
    text = f"write {path} ok"

    def button(page, en, tw):
        return page.get_by_role("button", name=tw if zh else en, exact=True)

    with desktop(binary, env, root) as service:
        left = Editor(browser, address(service, folder, view["id"]), locale, width, goal, touch=width < 600)
        right = Editor(browser, address(service, folder, view["id"]), locale, 1180, goal)
        p, q = left.page, right.page
        try:
            for page in (p, q):
                page.locator(LIST_VIEW).click()
                page.locator('.line[data-index="2"] input').check()
                button(page.locator(".acts"), "Edit", "編輯").click()
                expect(page.locator(".form [name=title]")).to_be_focused()
            p.locator(".form [name=title]").fill(mine)
            p.locator(".form [name=instructions]").fill(text)
            q.locator(".form [name=title]").fill(theirs)
            q.locator(".form [name=minutes]").fill("3")
            right.expected = ("report-3", theirs, False)
            q.locator(".form button[name=save]").click()
            expect(q.locator(".form")).to_have_count(0)
            expect(q.locator('.line[data-index="2"] .what button')).to_have_text(theirs)
            q.locator('.line[data-index="2"] input').check()
            restart = q.locator(".acts .above > button").filter(has_text="重新開始" if zh else "Start over")
            restart.click()
            expect(q.locator(".acts .popover button.primary")).to_be_visible()
            checkpoint = status()["sequence"]
            left.expected = ("report-3", mine, True)
            p.locator(".form button[name=over]").click()
            expect(p.locator(".form [role=alert]")).to_be_visible()
            expect(p.locator(".form [name=title]")).to_have_value(mine)
            expect(p.locator(".form [name=instructions]")).to_have_value(text)
            button(p, "Compare versions", "比對版本").click()
            box = p.locator(".revision")
            expect(box.locator("h3")).to_be_focused()
            expect(box).to_contain_text(mine)
            expect(box).to_contain_text(theirs)
            expect(box.locator('[name="revision-minutes"][value="latest"]')).to_be_checked()
            update = button(p, "Update draft", "更新草稿")
            expect(update).to_be_disabled()
            require(box.evaluate("n => n.scrollWidth <= n.clientWidth + 1"), "Conflicts overflow")
            require(p.evaluate("document.documentElement.scrollWidth <= innerWidth"), "Page overflow")
            if shots:
                shots.mkdir(exist_ok=True, parents=True)
                p.screenshot(path=shots / f"{locale}-{width}-compare.png")
            button(p, "Back to draft", "回到草稿").click()
            expect(p.locator(".form [name=title]")).to_have_value(mine)
            button(p, "Compare versions", "比對版本").click()
            box.locator('input[name="revision-title"][value="draft"]').check()
            update.click()
            expect(p.locator(".form [name=title]")).to_have_value(mine)
            expect(p.locator(".form [name=instructions]")).to_have_value(text)
            expect(p.locator(".form [name=minutes]")).to_have_value("3")
            require(status()["sequence"] == checkpoint, "Stale save or comparison changed the goal")
            left.expected = ("report-3", mine, True)
            p.locator(".form button[name=over]").click()
            expect(p.locator(".form")).to_have_count(0)
            expect(q.locator('.line[data-index="2"] .what button')).to_have_text(mine)
            require(len(left.commands) == 2 and len(right.commands) == 1, "Unexpected number of edits")
            first, latest = left.commands
            require(first["versions"] == right.commands[0]["versions"] != latest["versions"], "No new revision")
            require(latest["changes"][0]["mandate"]["timeout_seconds"] == 180, "Lost remote limit")
            end = status()
            journal, = root.rglob("journal.jsonl")
            events = [row["event"]["type"] for line in journal.read_text().splitlines()
                      if (row := json.loads(line))["seq"] > checkpoint]
            # Opening the idle engine records its lease separately from the edit.
            require(end["state"] == "paused" and events == ["opened", "revised_and_restarted"],
                    f"Unexpected events {events}")
            expect(q.locator(".acts .popover [role=alert]")).to_be_visible()
            expect(q.locator(".acts .popover button.primary")).to_have_count(0)
            restart.click()
            restart.click()
            right.expected = "restart"
            q.locator(".acts .popover button.primary").click()
            expect(q.locator(".acts .popover")).to_have_count(0)
            expect(q.locator(".strip.bad")).to_have_count(0)
            require(right.expected is None, "Restart was not sent")
            current = status()
            require(current["state"] == "paused" and current["sequence"] > end["sequence"], "Toolbar restart failed")
            require(json.loads(journal.read_text().splitlines()[-1])["event"]["type"] == "retried",
                    "Toolbar restart did not reach the engine")
            require(not end["accepted"] and not run("git", "status", "--porcelain").strip(), "Worktree changed")
            require(not left.receipts and not right.receipts, "Editing marked activity read")
            print(locale, width, "two windows, stale restart, draft choices, atomic save and toolbar passed", flush=True)
        finally:
            left.close()
            right.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--browser", choices=["chromium", "firefox", "webkit"], default="chromium")
    parser.add_argument("--screenshots", type=Path)
    args = parser.parse_args()
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    exe = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    opts = {"executable_path": exe} if exe and args.browser == "chromium" else {}
    with sync_playwright() as pw, getattr(pw, args.browser).launch(**opts) as browser:
        for locale in ("zh-TW", "en-US"):
            for width in (1280, 320):
                with tempfile.TemporaryDirectory(prefix="aix-edit-") as directory:
                    exercise(Path(directory).resolve(), args.binary.resolve(strict=True), browser, locale, width, args.screenshots)
