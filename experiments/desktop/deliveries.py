"""Check an instruction across two real desktop windows and the CLI.

The only executor is the deterministic exercise. No service besides the local
desktop helper is contacted. The second owner retries a failed ticket and
denies the exercise's optional permission separately from the checks.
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
            if body["method"] in {"goals/deliveries", "goals/check_instruction", "goals/instruction_issues", "goals/diff"}:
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
                # Recover a failed ticket while the owner is inspecting a different one.
                # Its successful checks should yield an inspectable change, no verdict.
                other_box.locator(".close").click()
                other.advance("retry", 2)
                search.fill("")
                box.locator("[data-delivery-filter=unchecked]").click()
                expect(box.locator("[data-inspect-ticket=check]")).to_have_count(1)
                other.page.locator("#deliveries-open").click()
                note = str(report["selected"])
                cli = (binary, "goal", "deliveries", "--goal", goal_id, "--note", note, "--json")
                def snapshot():
                    result = json.loads(command(*cli, "--patch", "check"))
                    row = next(r for r in result["recipients"] if r["ticket"] == "check")
                    return result, row["work"]
                baseline, work = snapshot()
                require(work["checks"] == work["passed"] == 1 and work["assessment"] is None,
                        "Passing tests must not set a verdict")
                require(baseline["ticket"] == "check" and baseline["diff"].startswith("diff --git"), "Missing patch")
                for panel in [box, other_box]:
                    panel.locator("[data-inspect-ticket=check]").click()
                    expect(panel.locator(".instruction-diff")).to_be_visible()
                    require(panel.locator(".instruction-diff").text_content() == baseline["diff"], "Patch disagrees with CLI")
                    expect(panel.locator(".instruction-comparison code").first).to_have_text(work["commit"])
                    require(panel.evaluate("e => e.scrollWidth <= e.clientWidth+1 && e.querySelector('.recap-body').scrollWidth <= e.clientWidth+1"),
                            "Comparison overflowed")
                if pictures:
                    p.screenshot(path=pictures / f"{locale}-{width}-compare.png")
                box.locator("[data-verdict=needs_changes]").click()
                expect(box.locator("[data-delivery-filter=needs_changes] b")).to_have_text("1")
                # The second window opened the same change with revision zero.
                if other_box.locator("[data-verdict=matches]").count():
                    other_box.locator("[data-verdict=matches]").click()
                expect(other_box.locator("[role=alert]")).to_be_visible()
                now, checked = snapshot()
                require(checked["assessment"]["verdict"] == "needs_changes" and checked["assessment"]["revision"] == 1,
                        "Old window replaced a newer check")
                require(now["sequence"] == baseline["sequence"], "Personal assessment issued an engine command")
                refresh = "更新狀態" if zh else "Refresh status"
                other_box.get_by_role("button", name=refresh, exact=True).click()
                expect(other_box.locator("[data-delivery-filter=needs_changes] b")).to_have_text("1")
                # Reopen the same project from the CLI, then clear from the desktop.
                saved = json.loads(command(binary, "goal", "check-instruction", "check", "matches",
                                           "--goal", goal_id, "--note", note, "--commit", work["commit"],
                                           "--previous", "1", "--json"))
                require(saved["revision"] == 2 and saved["verdict"] == "matches", "CLI did not update the right revision")
                box.get_by_role("button", name=refresh, exact=True).click()
                expect(box.locator("[data-delivery-filter=matches] b")).to_have_text("1")
                box.locator("[data-delivery-filter=matches]").click()
                box.locator("[data-inspect-ticket=check]").click()
                box.locator("[data-verdict=clear]").click()
                expect(box.locator("[data-delivery-filter=unchecked] b")).to_have_text("1")
                require(snapshot()[1]["assessment"]["revision"] == 3, "Clear lost its revision")
                expect(p.locator(".decision.approve")).to_be_visible()
                box.locator("[data-delivery-filter=unchecked]").click()
                box.locator("[data-inspect-ticket=check]").click()
                box.locator("[data-verdict=needs_changes]").click()
                expect(box.locator("[data-delivery-filter=needs_changes] b")).to_have_text("1")
                other_box.locator(".close").click()
                other.advance("deny", 5)
                expect(other.page.locator(".decision.accept .instruction-issues")).to_be_visible()
                other.page.locator(".decision.accept .buttons button.primary").first.click()
                other.page.locator(".result .instruction-issues").click()
                expect(other_box.locator("[data-delivery-filter=needs_changes]")).to_have_attribute("aria-pressed", "true")
                expect(other_box.locator("[data-delivery-ticket]")).to_have_count(1)
                expect(other_box.locator("[data-inspect-ticket=check]")).to_be_visible()
                if pictures:
                    other.page.screenshot(path=pictures / f"{locale}-flagged.png")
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
                expect(p.locator(".decision.accept")).to_be_visible()
                expect(other.page.locator(".instruction-issues")).to_have_count(0)
                require(not sender.receipts and not other.receipts, "Inspection incorrectly marked the recap as read")
                print("Passed", locale, width, "scope, delivery, exact patch, conflict, CLI update, clear, reminder and withdrawal")
            finally:
                sender.close()
                other.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--browser", choices=["chromium", "firefox", "webkit"], default="chromium")
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--all-sizes", action="store_true", help="also exercise the other widths in each language")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    cases = fixtures()
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    executable = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    opts = {"executable_path": executable} if args.browser == "chromium" else {}
    with sync_playwright() as pw, getattr(pw, args.browser).launch(**opts) as browser:
        exercise(browser, binary, cases["shop", "zh-Hant"], "zh-TW", 390, args.screenshots)
        exercise(browser, binary, cases["notes", "en"], "en-US", 1280, args.screenshots)
        if args.all_sizes:
            exercise(browser, binary, cases["shop", "zh-Hant"], "zh-TW", 1280, args.screenshots)
            exercise(browser, binary, cases["notes", "en"], "en-US", 390, args.screenshots)
            exercise(browser, binary, cases["shop", "zh-Hant"], "zh-TW", 320, args.screenshots)
            exercise(browser, binary, cases["notes", "en"], "en-US", 320, args.screenshots)
