"""Trace live waits from a final deliverable while a second tab resolves two blockers.

Only the built-in fake executor runs, in a temporary trusted Git repo. All tab
requests are limited to the local helper, no real project or AI service is used.
"""
import argparse
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

from panel import address, expect, project, require, sync_playwright
from recap import DesktopTab, desktop, environment, fixtures

TEAM = '.views button[data-view="team"]'
CARD = '.handoff[data-index="4"]'
ASK = '.wait-cause[data-root="permission"]'


def exercise(browser, binary, goal, locale, width, screenshots):
    zh = locale == "zh-TW"
    with tempfile.TemporaryDirectory(prefix="aix-waits-") as temp:
        root = Path(temp).resolve()
        env = environment(root)
        folder, command, _ = project(root, "Trace", binary, env)
        command(binary, "trust", "set", "trusted", folder)
        with desktop(binary, env, root) as service:
            reader = DesktopTab(browser, address(service, folder, None), locale, width, goal)
            p = reader.page
            status = lambda: json.loads(command(binary, "goal", "status", "--json"))
            def check_terminal(count):
                args = (binary, "goal", "ticket", "finish", "--goal", goal_id)
                env["AIXLARITY_LANG"] = locale
                rendered = command(*args)
                status_text = command(binary, "goal", "status")
                machine = json.loads(command(*args, "--json"))
                all_waits = (binary, "goal", "waits", goal_id)
                overview = command(*all_waits)
                report = json.loads(command(*all_waits, "--json"))
                require(("等待總覽" if zh else "Wait overview") in overview, "Untranslated wait overview")
                require((report["waiting"], report["shared"], report["source_count"]) ==
                        (2 if count else 0, int(count == 2), count), "Incorrect whole-goal counts")
                require(not report["unresolved"] and not report["overlaps"], "Unexpected wait type")
                if count:
                    detail = (*all_waits, "--source", "permission")
                    overview += command(*detail)
                    require("finish → join" in overview and "join → permission" in overview, "Missing via")
                    source = json.loads(command(*detail, "--jsonl"))["sources"][0]
                    require((source["ticket"], source["waiting"], source["direct"], source["shared"]) ==
                            ("permission", 2, 1, int(count == 2)), "Wrong source totals")
                    require([(t["ticket"], t["via"], t["shared"]) for t in source["affected"]] ==
                            [("join", "permission", False), ("finish", "join", count == 2)], "Wrong concrete paths")
                else:
                    require(not report["sources"], "The terminal retained a stale source")
                    stale = subprocess.run([*all_waits, "--source", "permission"], env=env, cwd=folder,
                                           capture_output=True, timeout=15, text=True)
                    require(stale.returncode != 0 and "goal waits" in stale.stderr + stale.stdout,
                            "A stale query should suggest refreshing the list")
                env["AIXLARITY_LANG"] = "en" if zh else "zh-TW"
                require(json.loads(command(*all_waits, "--json")) == report, "Overview changed across locales")
                require(json.loads(command(*args, "--json")) == machine,
                        "A display setting changed the ticket JSON")
                trace = (machine.get("dispatch") or {}).get("trace") or {}
                steps = trace.get("steps", [])
                roots = trace.get("roots", [])
                require(len(roots) == count and not trace.get("incomplete"), "Different CLI wait count")
                if count:
                    require(("追查等待原因" if zh else "Wait paths") in rendered, "Wrong language")
                    require("finish → join → permission" in rendered, "Missing terminal route")
                    require("wc -l" in status_text, "Hidden approval command")
                    require(("等你核准" if zh else "waits for your answer") in rendered, "Wrong status")
                    require(any(steps[i]["ticket"] == "permission" for i in roots), "Missing decision")
                else:
                    require("finish → join → permission" not in rendered, "Stale CLI route")
                if screenshots:
                    screenshots.mkdir(exist_ok=True, parents=True)
                    (screenshots / f"terminal-{locale}-{count}.txt").write_text(status_text + rendered + overview)

            try:
                goal_id = reader.start()
                p.click(TEAM)
                p.click('button[data-dispatch=prerequisite]')
                before = status()["sequence"]
                open_all = p.locator(".wait-overview")
                expect(open_all).to_contain_text("等待總覽" if zh else "Wait overview")
                open_all.press("Enter")
                dialog = p.locator("dialog.waits")
                expect(dialog.locator("h2")).to_have_text("等待總覽" if zh else "Wait overview")
                expect(dialog.locator(".wait-cause")).to_have_count(2)
                expect(dialog.locator(".wait-target")).to_contain_text(
                    "其中 1 項同時在等多個來源" if zh else "Waiting on multiple sources · 1")
                if screenshots:
                    screenshots.mkdir(exist_ok=True, parents=True)
                    p.screenshot(path=screenshots / f"overview-{locale}-{width}.png")
                    if width == 320:
                        previous = p.viewport_size
                        p.set_viewport_size({"width": 390, "height": 1280})
                        require(dialog.locator(".wait-body").evaluate(
                            "body => body.scrollHeight <= body.clientHeight + 1"),
                            "An overview example cannot crop a second source")
                        dialog.screenshot(path=screenshots / f"overview-{locale}-compact.png")
                        p.set_viewport_size(previous)
                p.click(ASK + " .wait-expand")
                expect(dialog.locator(".wait-child")).to_have_count(2)
                finish = dialog.locator('[data-waiter="finish"]')
                expect(finish).to_contain_text("也在等其他來源" if zh else "Also waiting on other sources")
                finish.locator(".wait-route").press("Enter")
                expect(dialog.locator(".wait-path code")).to_have_text(["finish", "join", "permission"])
                require(dialog.evaluate("el => el.scrollWidth <= el.clientWidth + 1 && "
                                        "el.querySelector('.wait-body').scrollWidth <= el.clientWidth + 1"),
                        "The wait overview needs horizontal scrolling")
                if screenshots:
                    p.screenshot(path=screenshots / f"overview-path-{locale}-{width}.png")
                for key in ("y", "n", "g", "ArrowDown"):
                    p.keyboard.press(key)
                expect(dialog).to_be_visible()
                require(status()["sequence"] == before and not reader.receipts, "Reading changed the goal")
                p.keyboard.press("Escape")
                expect(dialog).to_have_count(0)
                expect(open_all).to_be_focused()
                opener = p.locator(CARD + " .wait-open")
                opener.press("Enter")
                expect(dialog).to_be_visible()
                expect(dialog.locator("h2")).to_have_text("追查等待原因" if zh else "Trace wait")
                expect(dialog.locator(".wait-cause")).to_have_count(2)
                expect(dialog.locator(".wait-target")).to_contain_text(goal["tickets"][4]["title"])
                p.click(ASK + " .wait-route")
                expect(dialog.locator(".wait-path code")).to_have_text(["finish", "join", "permission"])
                require(dialog.evaluate("el => el.scrollWidth <= el.clientWidth + 1 && "
                                        "el.querySelector('.wait-body').scrollWidth <= el.clientWidth + 1"),
                        "The wait trace needs horizontal scrolling")
                require(dialog.evaluate("""dialog => {
                    const body = dialog.querySelector('.wait-body').getBoundingClientRect();
                    const button = dialog.querySelector('[aria-expanded=true]').getBoundingClientRect();
                    const path = dialog.querySelector('.wait-path').getBoundingClientRect();
                    return button.top >= body.top - 1 && path.bottom <= body.bottom + 1;
                }"""), "Expanded wait path or its toggle still outside the visible panel")
                if screenshots:
                    screenshots.mkdir(exist_ok=True, parents=True)
                    p.screenshot(path=screenshots / f"trace-{locale}-{width}.png")
                    if width == 320:
                        # Capture the whole dialog for the phone layout on the
                        # website. Restore the small viewport for keyboard tests.
                        previous = p.viewport_size
                        p.set_viewport_size({"width": 390, "height": 1280})
                        require(dialog.locator(".wait-body").evaluate(
                            "body => body.scrollHeight <= body.clientHeight + 1"),
                            "The gallery image would omit part of the path")
                        p.evaluate("() => document.fonts.ready.then(() => true)")
                        dialog.screenshot(path=screenshots / f"trace-{locale}-compact.png")
                        p.set_viewport_size(previous)
                before = status()["sequence"]
                check_terminal(2)
                for key in ("y", "n", "g", "ArrowDown"):
                    p.keyboard.press(key)
                expect(dialog).to_be_visible()
                require(status()["sequence"] == before, "Reading the wait changed the project")
                p.keyboard.press("Escape")
                expect(dialog).to_have_count(0)
                expect(opener).to_be_focused()
                # Reading a root clears a conflicting filter but never answers it.
                opener.click()
                p.click(ASK + " .wait-ticket")
                expect(p.locator(".drawer h2")).to_have_text(goal["tickets"][1]["title"])
                expect(p.locator(".handoff.selected")).to_have_attribute("data-index", "1")
                expect(p.locator(".decision.approve")).to_contain_text("wc -l")
                require(status()["sequence"] == before, "Selecting a root approved a request")
                p.click(".drawer header button")
                p.click(CARD + " .inspect")
                p.click(".drawer .wait-open")
                p.click(ASK + " .wait-route")
                other = DesktopTab(browser, address(service, folder, goal_id), locale, 1280, goal)
                watch = DesktopTab(browser, address(service, folder, goal_id), locale, width, goal)
                try:
                    watch.page.click(TEAM)
                    watch.page.click(".wait-overview")
                    watch.page.click(ASK + " .wait-expand")
                    all_waits = watch.page.locator("dialog.waits")
                    waiting = all_waits.locator('[data-waiter="finish"]')
                    waiting.locator(".wait-route").press("Enter")
                    expect(all_waits.locator(".wait-cause")).to_have_count(2)
                    other.advance("retry", 2)
                    expect(all_waits.locator(".wait-cause")).to_have_count(1)
                    expect(all_waits.locator(".wait-child")).to_have_count(2)
                    expect(waiting).not_to_contain_text("也在等其他來源" if zh else "Also waiting on other sources")
                    expect(all_waits.locator(".wait-path code")).to_have_text(["finish", "join", "permission"])
                    expect(waiting.locator(".wait-route")).to_be_focused()
                    expect(dialog.locator(".wait-cause")).to_have_count(1)
                    expect(dialog.locator(".wait-path code")).to_have_text(["finish", "join", "permission"])
                    check_terminal(1)
                    other.advance("deny", 5)
                    expect(all_waits.locator(".wait-cause")).to_have_count(0)
                    expect(all_waits.locator(".wait-target")).to_contain_text(
                        "目前沒有任務在等其他任務" if zh else "No tickets are waiting")
                    watch.page.keyboard.press("Escape")
                    expect(watch.page.locator(".wait-overview")).to_have_count(0)
                    expect(watch.page.locator(".team-heading button").first).to_be_focused()
                    require(not watch.receipts, "The overview marked a goal as read")
                    expect(dialog.locator(".wait-cause")).to_have_count(0)
                    check_terminal(0)
                    expect(dialog.locator(".wait-target")).to_contain_text(
                        "不必等待其他任務" if zh else "no longer waiting")
                    p.keyboard.press("Escape")
                    expect(p.locator(".drawer h2")).to_have_text(goal["tickets"][4]["title"])
                    expect(p.locator(".decision.accept")).to_be_visible()
                    require(not command("git", "status", "--porcelain"), "Changes leaked into the project")
                finally:
                    watch.close()
                    other.close()
                print(locale, width, "overview · shared source · live causes · keyboard · filtered link · retry · denial · integration OK", flush=True)
            finally:
                reader.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/aixlarity"))
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    cases = fixtures()
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    executable = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    options = {"executable_path": executable} if args.browser == "chromium" else {}
    with sync_playwright() as pw, getattr(pw, args.browser).launch(**options) as browser:
        for locale, case in [("zh-TW", cases["shop", "zh-Hant"]), ("en-US", cases["shop", "en"])]:
            for width in (1280, 320):
                exercise(browser, binary, case, locale, width, args.screenshots)
        # Keep a different product in the coverage as well as the matched
        # bilingual shop screenshots. No published fixture depends on these IDs.
        exercise(browser, binary, cases["notes", "en"], "en-US", 1280, None)


if __name__ == "__main__":
    main()
