"""Compare, reset, and merge concurrent quota edits through two owner windows.

    python3 -B experiments/desktop/allocation.py --binary target/debug/aixlarity

The isolated, local fixture has three named tools. Neither window is allowed to
start or approve work. The real scheduler answers all previews.
"""

import argparse
import json
import shutil
import tempfile
from functools import partial
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from dispatch import Dispatch
from panel import AGENTS, address, expect, project, require, sync_playwright
from recap import desktop, environment

EDITOR = ".quota-editor"
PREVIEW = EDITOR + " .quota-preview"
APPLY = EDITOR + " button[type=submit]"


def field(page, name):
    return page.locator(f"{EDITOR} input[name={name}-{AGENTS[2]}]")


def capture(page, folder, label):
    panel = page.locator(EDITOR)
    clipping = panel.evaluate("""root => {
      const elements = [root, ...root.querySelectorAll('.quota-preview, .quota-pair, li, button, .quota-fields')];
      return elements.filter(node => node.scrollWidth > node.clientWidth + 1)
                     .map(node => node.className || node.tagName);
    }""")
    require(not clipping, f"clipped fields: {clipping}")
    if folder:
        folder.mkdir(parents=True, exist_ok=True)
        page.locator(PREVIEW).screenshot(path=folder / f"{label}.png")


def compare(first, second, cli, folder, label, root):
    p, other = first.page, second.page
    zh = first.zh
    before = json.loads(cli("status", "--json"))
    for page in (p, other):
        page.locator(EDITOR + " summary").first.press("Enter")
        expect(field(page, "usd")).to_have_value("4")
        expect(page.locator(APPLY)).to_be_disabled()

    # A blank field must not be read as an explicit zero.
    field(p, "usd").fill("")
    expect(p.locator(PREVIEW)).to_contain_text("1 至 100" if zh else "1 to 100")
    expect(p.locator(APPLY)).to_be_disabled()
    # Several edits land before a paint. Only the latest proposal should win.
    for value in ("1", "3", "0"):
        field(p, "usd").fill(value)
    expect(p.locator(APPLY)).to_be_enabled()
    expect(p.locator(PREVIEW)).to_contain_text("2 → 1")
    expect(p.locator(PREVIEW)).to_contain_text("改為等候" if zh else "Now waiting")
    expect(p.locator(PREVIEW)).to_contain_text("receipt")
    expect(p.locator(PREVIEW)).to_contain_text("額度不足" if zh else "Low quota")
    wait = p.locator(PREVIEW + " .quota-waits .quota-pair").filter(has_text="額度不足" if zh else "Low quota")
    expect(wait).to_contain_text("0 → 1")
    capture(p, folder, label + "-preview")
    p.locator(PREVIEW + " .quota-changes button.link").first.press("Enter")
    expect(p.locator(".drawer h2")).to_have_text(first.goal["tickets"][2]["title"])
    p.keyboard.press("Escape")
    expect(field(p, "usd")).to_have_value("0")
    p.locator(EDITOR + " summary").first.press("Enter")
    p.locator(".buttons.last button.primary").press("Enter")
    notice = p.locator(EDITOR + " [role=alert]")
    expect(notice).to_contain_text("套用新額度" if zh else "Apply the new limits")
    expect(notice).to_be_focused()
    p.keyboard.press("Enter")
    expect(p.locator(APPLY)).to_be_enabled()
    expect(field(p, "usd")).to_have_value("0")
    p.locator(".quota-actions button[type=button]").press("Enter")
    expect(field(p, "usd")).to_have_value("4")
    expect(p.locator(PREVIEW)).to_have_count(0)
    field(p, "usd").fill("0")
    expect(p.locator(APPLY)).to_be_enabled()
    field(other, "agents").fill("1")
    expect(other.locator(PREVIEW)).to_contain_text("下一批派工不變" if zh else "next batch is unchanged")
    require(not first.commands and not second.commands, "a preview issued a command")
    unchanged = json.loads(cli("status", "--json"))
    require(unchanged["sequence"] == before["sequence"] and unchanged["quotas"] == before["quotas"],
            "local preview changed the journal")

    # The second editor changes only the number of slots in the same row.
    other.locator(APPLY).press("Enter")
    expect(p.locator(PREVIEW)).to_contain_text("其他視窗" if zh else "changed elsewhere")
    expect(p.locator(APPLY)).to_be_disabled()
    expect(field(p, "usd")).to_have_value("0")
    capture(p, folder, label + "-conflict")
    p.locator(PREVIEW + " button").press("Enter")
    expect(field(p, "agents")).to_have_value("1")
    expect(field(p, "usd")).to_have_value("0")
    expect(p.locator(PREVIEW)).to_contain_text("2 → 1")
    expect(p.locator(APPLY)).to_be_enabled()
    p.locator(APPLY).press("Enter")
    expect(p.locator(PREVIEW)).to_have_count(0)
    expect(field(other, "usd")).to_have_value("0")
    for tab in (first, second):
        require([cmd["do"] for cmd in tab.commands] == ["adjust_quotas"], "unexpected command")
    status = json.loads(cli("status", "--json"))
    last = {q["executor"]: q for q in status["quotas"]}[AGENTS[2]]
    require((last["usd"], last["workers"]) == (0, 1), "another editor's settings were lost")
    require(not status["running"] and status["mode"] == "draft", "a real agent was started")
    journal, = (root / "home/.aixlarity/workspaces").glob("*/goals/*/journal.jsonl")
    events = [json.loads(line)["event"]["type"] for line in journal.read_text().splitlines()]
    # An idle draft opens an engine to consume each command. Opening it
    # records its own event, separately from the actual limit change.
    require(events[before["sequence"]:] == ["opened", "quotas"] * 2 and status["sequence"] == len(events),
            f"unexpected journal events {events}")


def run(browser, binary, locale, width, screenshots):
    with tempfile.TemporaryDirectory(prefix="aix-allocation-") as temporary:
        root = Path(temporary).resolve()
        env = environment(root)
        folder, command, _ = project(root, "Checkout", binary, env)
        command(binary, "trust", "set", "trusted", folder)
        cli = partial(command, binary, "goal")
        with desktop(binary, env, root) as service:
            def owner(goal=None):
                return Dispatch(browser, address(service, folder, goal), locale, width, False, cli, None)

            first = owner()
            try:
                first.create()
                goal_id = parse_qs(urlsplit(first.page.url).fragment)["goal"][0]
                second = owner(goal_id)
                try:
                    compare(first, second, cli, screenshots, f"{locale}-{width}", root)
                    require(not command("git", "status", "--porcelain", "--untracked-files=all"),
                            "the comparison changed project files")
                finally:
                    second.close()
            finally:
                first.close()
    print(f"OK {locale} · {width}px · preview and concurrent edits", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/aixlarity"))
    parser.add_argument("--screenshots", type=Path)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    executable = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    with sync_playwright() as pw, pw.chromium.launch(executable_path=executable) as browser:
        for locale in ("zh-TW", "en-US"):
            for width in (320, 1280):
                run(browser, binary, locale, width, args.screenshots)


if __name__ == "__main__":
    main()
