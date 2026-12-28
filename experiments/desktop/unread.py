"""Check the real unread list in two windows, including a concurrent CLI read.

Use only disposable explicitly trusted repos and the built-in scripted executor.
The read-only navigation policy allows two additional methods for recaps.
"""
import argparse
import json
import tempfile
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from overview import PANEL, POLL_TIMEOUT, SWITCH, snapshot
from panel import address, expect, project, require, sync_playwright
from recap import RECAP, SEEN, desktop, environment
from unread_500 import Reader


def run(root, binary, browser, locale, width, screenshots):
    zh = locale == "zh-TW"
    env = {**environment(root), "AIXLARITY_LANG": locale}
    projects = [project(root, name, binary, env) for name in ("reports", "shop", "bookings")]
    for folder, cli, _ in projects:
        cli(binary, "trust", "set", "trusted", folder)
    current, _, seed = projects[0]
    first = seed(asking=True)
    shop, cli, _ = projects[1]
    trusted, = (root / "home").rglob("trusted-folders.txt")
    trusted.with_name("recent-projects.txt").write_text(
        "".join(f"{folder}\n" for folder, _, _ in projects), encoding="utf-8")

    def make(index, title, task, wait):
        plan = {"title": title, "executor": "fake", "limits": {"workers": 2, "tries": 2}, "tickets": [
            {"id": "refund", "title": task, "mandate": {"write": ["amount.txt"]},
             "instructions": "[1] write amount.txt 125\n[2] write amount.txt -125",
             "checks": [{"name": "amount", "run": "grep -q -- -125 amount.txt"}]},
            {"id": "report", "title": "更新總表" if zh else "Update report",
             "instructions": "write report.txt ready", "mandate": {"write": ["report.txt"]},
             "checks": [{"name": "ready", "run": "grep ready report.txt"}]},
        ]}
        if wait:
            plan["tickets"].append({"id": "gate", "title": "匯出對帳單" if zh else "Export statement",
                "instructions": "ask wc -l private-request\nwrite export.txt done",
                "mandate": {"write": ["export.txt"]}, "checks": [{"name": "export", "run": "test -s export.txt"}]})
        file = root / "plan.json"
        file.write_text(json.dumps(plan))
        result = json.loads(projects[index][1](binary, "goal", "run", file, "--yes", "--json", allow_wait=wait))
        require(result["counts"]["integrated"] == 2, "Expected a check retry and two integrations")
        require(result["counts"]["blocked"] == int(wait), "Missing permission")
        return result["id"], result["sequence"]

    title = "核對本月退款" if zh else "Reconcile this month’s refunds"
    other_title = "彙整訂房異動" if zh else "Summarize booking changes"
    task = "將退款列為負數" if zh else "Record refunds as negative amounts"
    goal, end = make(1, title, task, True)
    done, second_end = make(2, other_title, "扣除取消的訂金" if zh else "Deduct cancelled deposits", False)
    before = snapshot(binary, projects)

    def position():
        return json.loads(cli(binary, "goal", "recap", "--goal", goal, "--json"))["after"]

    def mark_from_cli():
        out = cli(binary, "goal", "recap", "--goal", goal, "--through", str(end), "--mark-read", "--json")
        require(json.loads(out) == {"after": end}, "Unexpected CLI acknowledgment")

    def capture(name, element):
        if not screenshots:
            return
        screenshots.mkdir(parents=True, exist_ok=True)
        element.screenshot(path=screenshots / f"{locale}-{width}-{name}.png")

    opts = dict(locale=locale, viewport={"width": width, "height": 820}, reduced_motion="reduce",
                color_scheme="light", service_workers="block")
    with desktop(binary, env, root) as service, browser.new_context(**opts) as owner, browser.new_context(**opts) as other:
        reader = Reader(owner, address(service, current, first), locale)
        second = Reader(other, address(service, current, first), locale)

        def start(tab):
            tab.page.locator(SWITCH).focus()
            tab.page.keyboard.press("g")
            panel = tab.page.locator(PANEL)
            groups = panel.locator(".overview-filters")
            expect(groups.locator("[data-group=attention] b")).to_have_text("1")
            expect(groups.locator("[data-group=review] b")).to_have_text("1")
            button = groups.locator("[data-group=unread]")
            expect(button.locator("b")).to_have_text("2")
            button.press("Enter")
            panel.locator("[data-changed]").select_option("recovered")
            tab.rows(panel, [title, other_title])
            picked = panel.locator(".activity-row").filter(has_text=title)
            expect(picked).to_contain_text("其中 1 張後來已整合" if zh else "Later integrated · 1")
            require("private-request" not in panel.inner_text(), "Command leaked into a summary")
            return panel, picked

        panel, picked = start(reader)
        _, late = start(second)
        capture("unread", panel)
        picked.press("Enter")
        p = reader.page
        box = p.locator("#recap")
        expect(box).to_have_attribute("data-through", str(end))
        expect(box.locator("[data-change=recovered]")).to_have_attribute("aria-pressed", "true")
        expect(box.locator("[data-recap-ticket]")).to_have_attribute("data-recap-ticket", "refund")
        expect(box.locator("li strong")).to_have_text(f"{task} refund")
        expect(box.locator("li .recap-id")).to_have_text("refund")
        expect(box.locator(".recap-action")).to_be_visible()
        reader.location(shop, goal)
        require(set(parse_qs(urlsplit(p.url).fragment)) == {"project", "goal"}, "Private hints in URL")
        require(position() == 0, "Opening silently advanced the cursor")
        require(reader.calls == [(RECAP, goal, end)], "Opening issued another command")
        require(box.evaluate("box => box.scrollWidth <= box.clientWidth + 1"), "Clipped recap")
        capture("recovered", box)

        # A sees the original batch. After B opens the same row but before
        # the server receives B's recap request, the CLI marks that batch.
        second.before_read = mark_from_cli
        late.click()
        stale = second.page.locator("#recap")
        expect(stale).to_have_attribute("data-after", str(end))
        expect(stale.locator("#recap-seen")).to_have_count(0)
        expect(stale.locator("[data-recap-ticket]")).to_have_count(0)
        stale.locator("#recap-others").click()
        expect(second.page.locator(PANEL + " [data-changed]")).to_have_value("recovered")
        require(second.calls == [(RECAP, goal, end)], "A stale click advanced the cursor")
        expect(box).to_have_attribute("data-after", "0")
        box.locator("#recap-seen").click()
        expect(panel.locator("[data-changed]")).to_have_value("recovered")
        reader.rows(panel, [other_title])
        require(position() == end, "Older window overwrote a receipt")
        require(reader.calls == [(RECAP, goal, end), (SEEN, goal, end)], "Extra receipt")
        panel.locator(".activity-row").click()
        expect(box).to_have_attribute("data-through", str(second_end))
        expect(box.locator("[data-change=recovered]")).to_have_attribute("aria-pressed", "true")
        p.keyboard.press("Escape")
        expect(box).to_have_count(0)
        expect(p.locator("#recap-open i")).to_have_count(1)
        booking = projects[2][1]
        booking(binary, "goal", "recap", "--goal", done, "--through", str(second_end), "--mark-read")
        expect(p.locator("#recap-open i")).to_have_count(0, timeout=POLL_TIMEOUT)
        p.locator(SWITCH).click()
        expect(panel.locator(".overview-filters [data-group=attention] b")).to_have_text("2")
        # The shop permission remains available, even though its history was read.
        expect(panel.locator(".activity-row").filter(has_text=title)).to_contain_text(
            "等你核准" if zh else "Permission needed")
        require(reader.calls[-1] == (RECAP, done, second_end), "Escape issued an acknowledgment")
        require(not reader.errors and not second.errors, str(reader.errors + second.errors))
    require(snapshot(binary, projects) == before, "Navigation or a receipt changed a goal")
    print(locale, width, "three projects, two windows, stale navigation and CLI read passed", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--all-sizes", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    cases = [("zh-TW", 390), ("en-US", 1280)]
    if args.all_sizes:
        cases += [("zh-TW", 1280), ("en-US", 390), ("zh-TW", 320), ("en-US", 320)]
    with sync_playwright() as pw, getattr(pw, args.browser).launch() as browser:
        for locale, width in cases:
            with tempfile.TemporaryDirectory(prefix="aix-read-") as tmp:
                run(Path(tmp).resolve(), binary, browser, locale, width, args.screenshots)
