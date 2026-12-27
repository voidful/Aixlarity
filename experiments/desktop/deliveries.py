"""Check an instruction across two real desktop windows and the CLI.

The only executor is the deterministic exercise. No service besides the local
desktop helper is contacted. The observer never submits an agent decision.
"""
import argparse
import json
from pathlib import Path
import shutil
import tempfile
from urllib.parse import urlsplit

from recap import DesktopTab, address, desktop, environment, expect, fixtures, project, require, sync_playwright


class Tracker(DesktopTab):
    def route(self, route):
        target = urlsplit(route.request.url)
        if target.scheme == "http" and target.netloc == self.origin and target.path == "/api/call":
            body = route.request.post_data_json
            if body["method"] == "goals/deliveries":
                return route.continue_()
            if body["method"] == "goals/command" and body["params"]["command"]["do"] in {"say", "unsay"}:
                return route.continue_()
        return super().route(route)


def exercise(browser, binary, goal, locale, width, pictures):
    with tempfile.TemporaryDirectory(prefix="aix-deliver-") as temp:
        root = Path(temp).resolve()
        env = environment(root)
        folder, command, _ = project(root, "Practice", binary, env)
        command(binary, "trust", "set", "trusted", folder)
        with desktop(binary, env, root) as service:
            zh = locale == "zh-TW"
            sender = Tracker(browser, address(service, folder, None), locale, width, goal, touch=width < 600)
            goal_id = sender.start()
            other = Tracker(browser, address(service, folder, goal_id), locale, 1100, goal)
            try:
                other.progress(1)
                p = sender.page
                message = "保留原始資料，請逐筆核對。" if zh else "Keep the source data and verify each row."
                p.locator(".desk .speak .group button").last.click()
                send = p.locator(".desk form.box").get_by_role(
                    "button", name="告訴所有代理" if zh else "Tell everyone", exact=True)
                expect(send).to_be_visible()
                p.locator(".desk form.box textarea").fill(message)
                send.click()
                expect(p.locator("#deliveries-open")).to_be_visible()
                p.locator("#deliveries-open").click()
                other.page.locator("#deliveries-open").click()
                for tab in [sender, other]:
                    expect(tab.page.locator("#deliveries .delivery-note")).to_have_text(message)
                    expect(tab.page.locator("#deliveries [data-delivery-ticket]")).to_have_count(4)
                report = json.loads(command(binary, "goal", "deliveries", "--goal", goal_id, "--json"))
                require(report["text"] == message and len(report["recipients"]) == 4, "CLI and desktop disagree")
                require(report["messages"][0]["everyone"], "Missing scope")
                require(len([r for r in report["recipients"] if r["needs_user"]]) == 2, "Missing blockers")
                box = p.locator("#deliveries")
                require(box.evaluate("e => e.scrollWidth <= e.clientWidth+1 && e.querySelector('.recap-body').scrollWidth <= e.clientWidth + 1"),
                        "Instruction panel overflowed")
                if pictures:
                    pictures.mkdir(parents=True, exist_ok=True)
                    p.screenshot(path=pictures / f"{locale}-{width}-deliveries.png")
                box.locator("[data-delivery-filter=needs]").click()
                expect(box.locator("[data-delivery-ticket]")).to_have_count(2)
                search = box.locator("input[type=search]")
                search.fill("permission")
                expect(box.locator("[data-delivery-ticket]")).to_have_count(1)
                other_box = other.page.locator("#deliveries")
                other_box.get_by_role("button", name="收回" if zh else "Take back", exact=True).click()
                button = other_box.get_by_role("button", name="確認收回" if zh else "Confirm withdrawal", exact=True)
                button.click()
                for tab in [sender, other]:
                    expect(tab.page.locator("#deliveries .delivery-note")).to_have_count(0)
                    expect(tab.page.locator("#deliveries [data-delivery-ticket]")).to_have_count(0)
                after = json.loads(command(binary, "goal", "deliveries", "--goal", goal_id, "--note", str(report["selected"]), "--json"))
                require(not after["messages"] and not after["selected"], "Stale receipt")
                box.locator(".close").click()
                expect(p.locator("#deliveries")).to_have_count(0)
                expect(p.locator(".decision.approve")).to_be_visible()
                require(not sender.receipts and not other.receipts, "Inspection incorrectly marked the recap as read")
                print("Passed", locale, width, "initial scope, waiting, CLI, search, withdrawal across two windows")
            finally:
                sender.close()
                other.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--browser", choices=["chromium", "firefox", "webkit"], default="chromium")
    parser.add_argument("--screenshots", type=Path)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    cases = fixtures()
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    executable = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    opts = {"executable_path": executable} if args.browser == "chromium" else {}
    with sync_playwright() as pw, getattr(pw, args.browser).launch(**opts) as browser:
        exercise(browser, binary, cases["shop", "zh-Hant"], "zh-TW", 390, args.screenshots)
        exercise(browser, binary, cases["notes", "en"], "en-US", 1280, args.screenshots)
