"""Trace live waits from a final deliverable while a second tab resolves two blockers.

Only the built-in fake executor runs, in a temporary trusted Git repo. All tab
requests are limited to the local helper, no real project or AI service is used.
"""
import argparse
import json
import shutil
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
                env["AIXLARITY_LANG"] = "en" if zh else "zh-TW"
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
                    (screenshots / f"terminal-{locale}-{count}.txt").write_text(status_text + rendered)

            try:
                goal_id = reader.start()
                p.click(TEAM)
                p.click('button[data-dispatch=prerequisite]')
                opener = p.locator(CARD + " .wait-open")
                opener.press("Enter")
                dialog = p.locator("dialog.waits")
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
                try:
                    other.advance("retry", 2)
                    expect(dialog.locator(".wait-cause")).to_have_count(1)
                    expect(dialog.locator(".wait-path code")).to_have_text(["finish", "join", "permission"])
                    check_terminal(1)
                    other.advance("deny", 5)
                    expect(dialog.locator(".wait-cause")).to_have_count(0)
                    check_terminal(0)
                    expect(dialog.locator(".wait-target")).to_contain_text(
                        "不必等待其他工單" if zh else "no longer waiting")
                    p.keyboard.press("Escape")
                    expect(p.locator(".drawer h2")).to_have_text(goal["tickets"][4]["title"])
                    expect(p.locator(".decision.accept")).to_be_visible()
                    require(not command("git", "status", "--porcelain"), "Changes leaked into the project")
                finally:
                    other.close()
                print(locale, width, "live causes · keyboard · filtered link · retry · denial · integration OK", flush=True)
            finally:
                reader.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/aixlarity"))
    parser.add_argument("--screenshots", type=Path)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    cases = fixtures()
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    executable = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    with sync_playwright() as pw, pw.chromium.launch(executable_path=executable) as browser:
        for locale, case in [("zh-TW", cases["shop", "zh-Hant"]), ("en-US", cases["notes", "en"])]:
            for width in (1280, 320):
                exercise(browser, binary, case, locale, width, args.screenshots)


if __name__ == "__main__":
    main()
