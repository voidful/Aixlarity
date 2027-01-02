"""Follow and switch between real local goals without changing their state.

    python3 -B experiments/desktop/overview.py --binary target/debug/aixlarity

Requires Playwright with Chromium, Firefox or WebKit. Only the built-in fake runs, in two explicitly
trusted disposable Git repos. We drop overview reads to simulate a brief outage.
The helper, project history, event streams and recovered data are real.
"""

import argparse
import json
import shutil
import tempfile
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from panel import address, expect, project, require, sync_playwright, workspace_panel
from recap import desktop, environment, fixtures

SWITCH = "button.other-goals"
PANEL = ".overview-switcher"
POLL_TIMEOUT = 16000


def snapshot(binary, projects):
    """Read the journal positions, not just what this browser thinks changed."""
    result = {}
    for folder, cli, _ in projects:
        require(not cli("git", "status", "--porcelain"), "The checkout was modified")
        for goal in json.loads(cli(binary, "goal", "list", "--json")):
            require(goal["executor"] == "fake", "Unexpected goal executor")
            result[(str(folder), goal["id"])] = {
                key: goal[key] for key in ("sequence", "state", "mode", "counts", "needs", "accepted")
            }
    return result


class Visit:
    def __init__(self, ctx, link, locale):
        origin = urlsplit(link)
        require(origin.scheme == "http" and origin.hostname == "127.0.0.1", "Expected loopback")
        self.origin = origin.netloc
        self.errors = []
        self.disconnect = False
        self.dropped = 0
        self.zh = locale == "zh-TW"
        ctx.route("**/*", self.route)
        self.page = ctx.new_page()
        self.page.set_default_timeout(10000)
        self.page.on("pageerror", lambda error: self.errors.append(str(error)[:150]))
        self.page.goto(link)
        expect(self.page.locator("html")).to_have_attribute("lang", "zh-Hant" if self.zh else "en")

    def route(self, route):
        request = route.request
        target = urlsplit(request.url)
        if target.scheme != "http" or target.netloc != self.origin:
            self.errors.append("Unexpected nonlocal request")
            return route.abort()
        if target.path != "/api/call":
            return route.continue_()
        body = request.post_data_json
        method = body["method"]
        if self.disconnect and method in ("projects/list", "goals/list"):
            self.dropped += 1
            return route.abort()
        if method == "goals/executors":
            return route.fulfill(json={"result": {"executors": [{"id": "fake", "models": []}]}})
        if method in {
            "projects/list",
            "goals/list",
            "goals/files",
            "goals/sizes",
            "goals/view",
            "goals/agents",
            "goals/folders",
            "share/state",
        }:
            return route.continue_()
        # In particular, navigating away must never answer a question or mark a recap seen.
        self.errors.append(f"Unexpected RPC {method}")
        return route.abort()

    def location(self, folder, goal=None):
        args = parse_qs(urlsplit(self.page.url).fragment)
        require(args.get("project") == [str(folder)], "Wrong project after navigation")
        require(args.get("goal") == ([goal] if goal else None), "Wrong goal after navigation")

    def rows(self, box, names):
        cards = box.locator(".activity-row")
        expect(cards).to_have_count(len(names), timeout=POLL_TIMEOUT)
        for name in names:
            expect(cards.filter(has_text=name)).to_have_count(1)
        self.fits(box)

    def fits(self, box):
        overflow = box.evaluate("""box => {
          const selectors = '.overview-filters button,.goal-search,.attention-options select,.activity-row,.activity-state,.activity-goal,.activity-goal span';
          return [box, ...box.querySelectorAll(selectors)].filter(node => {
            const rect = node.getBoundingClientRect();
            return rect.width < 1 || rect.left < -1 || rect.right > innerWidth + 1 ||
              node.scrollWidth > node.clientWidth + 1;
          }).map(node => node.className || node.tagName);
        }""")
        require(not overflow, f"Clipped overview elements: {overflow}")

    def filters(self, box, names):
        group = box.locator(".overview-filters")
        expect(group).to_have_accessible_name("篩選目標" if self.zh else "Filter goals")
        expect(group.locator('[data-group="running"]')).to_be_disabled()
        for label, suffix in [("attention", "question"), ("review", "complete")]:
            tab = group.locator(f'[data-group="{label}"]')
            tab.press("Enter")
            expect(tab).to_have_attribute("aria-pressed", "true")
            self.rows(box, [name for name in names if name.endswith(suffix)])
            if label == "attention":
                priority = box.locator("[data-priority]")
                reason = box.locator("[data-reason]")
                first = box.locator(".activity-row").first
                expect(priority).to_have_value("impact")
                expect(first).to_contain_text("reports question")
                expect(first).to_contain_text("最久已等候" if self.zh else "Longest wait")
                priority.select_option("oldest")
                expect(first).to_contain_text("notebook question")
                reason.select_option("look")
                self.rows(box, ["reports question"])
                expect(priority).to_have_value("oldest")
                reason.select_option("")
                expect(first).to_contain_text("notebook question")
        group.locator('[data-group="review"]').press("Space")
        self.rows(box, names)

    def recover(self, box, names):
        notice = box.locator("p.bad[role=status]")
        indicator = self.page.locator(SWITCH + " .number")
        self.disconnect = True
        try:
            expect(notice).to_be_visible(timeout=POLL_TIMEOUT)
            require(self.dropped > 0, "The simulated read failure never occurred")
            expect(indicator).to_have_text("!")
            self.rows(box, names)
        finally:
            self.disconnect = False
        expect(notice).to_have_count(0, timeout=POLL_TIMEOUT)
        expect(indicator).to_have_text("2")
        self.rows(box, names)

    def find(self, box, names, target, goals, outage):
        search = box.get_by_role("searchbox")
        expect(search).to_be_focused()
        expect(search).to_have_accessible_name(
            "搜尋專案、目標或 ID" if self.zh else "Find a project, goal or ID"
        )
        search.fill("ＱＵＥＳＴＩＯＮ")
        questions = [n for n in names if n.endswith("question")]
        self.rows(box, questions)
        if outage:
            self.recover(box, questions)
            expect(search).to_have_value("ＱＵＥＳＴＩＯＮ")
            expect(search).to_be_focused()
        search.fill("no results here")
        self.rows(box, [])
        expect(box.get_by_text("找不到" if self.zh else "None found", exact=True)).to_be_visible()
        box.get_by_role("button", name="清除搜尋" if self.zh else "Clear search").click()
        expect(search).to_be_focused()
        self.rows(box, names)
        search.fill(goals[target][1])
        self.rows(box, [target])
        expect(box.locator(".goal-id")).to_have_text(goals[target][1])
        search.press("ArrowDown")
        expect(box.locator(".activity-row")).to_be_focused()

    def open_switcher(self, names, shortcut=False):
        p = self.page
        button = p.locator(SWITCH)
        expect(button).to_be_enabled(timeout=POLL_TIMEOUT)
        urgent = sum(name.endswith("question") for name in names)
        expect(button.locator(".number")).to_have_text(str(urgent), timeout=POLL_TIMEOUT)
        expect(button).to_have_attribute("aria-haspopup", "dialog")
        if shortcut:
            p.keyboard.press("g")
        else:
            button.press("Enter")
        box = p.locator(PANEL + " .overview")
        expect(box).to_be_visible(timeout=POLL_TIMEOUT)
        self.rows(box, names)
        return box

    def protect_draft(self, names):
        editor = self.page.locator(".desk textarea")
        editor.fill("Keep this draft")
        editor.press("g")
        expect(editor).to_have_value("Keep this draftg")
        expect(self.page.locator(PANEL)).not_to_be_visible()
        box = self.open_switcher(names)
        expect(box.locator(".activity-row:enabled")).to_have_count(0)
        search = box.get_by_role("searchbox")
        search.fill("question")
        search.press("Enter")
        expect(search).to_be_focused()
        expect(box.locator(".activity-row:enabled")).to_have_count(0)
        self.page.locator(PANEL + " button.close").click()
        expect(self.page.locator(PANEL)).to_have_count(0)
        expect(editor).to_have_value("Keep this draftg")
        editor.fill("")

    def go(self, box, name, goals):
        box.locator(".activity-row").filter(has_text=name).press("Enter")
        expect(self.page.locator(".head h1")).to_have_text(name, timeout=POLL_TIMEOUT)
        expect(self.page.locator(PANEL)).not_to_be_visible()
        self.location(*goals[name])

    def back(self, folder, goals):
        self.page.locator("button.back").click()
        workspace_panel(self.page, "history")
        box = self.page.locator(".setup .overview")
        expect(box).to_be_visible(timeout=POLL_TIMEOUT)
        self.location(folder)
        self.rows(box, [name for name, (path, _) in goals.items() if folder == path])
        return box

    def visit(self, goals, outage):
        p = self.page
        home = p.locator(".welcome .overview")
        self.rows(home, goals)
        self.filters(home, goals)
        current = "reports complete"
        target = "notebook question"
        home.locator('.overview-filters [data-group="attention"]').click()
        home.locator('[data-reason]').select_option("look")
        self.go(home, "reports question", goals)
        failure = p.locator(".decision.look")
        expect(failure).to_be_focused()
        expect(failure.locator('.which[data-ticket="check"]')).to_be_visible()
        p.locator("button.back").click()
        workspace_panel(p, "history")
        local = p.locator(".setup .overview")
        self.rows(local, ["reports question", current])
        local.locator('.overview-filters [data-group="attention"]').click()
        local.locator('[data-reason]').select_option("approve")
        self.go(local, "reports question", goals)
        expect(p.locator(".decision.approve")).to_be_focused()
        local = self.back(goals[current][0], goals)
        self.go(local, current, goals)
        local = self.back(goals[current][0], goals)
        self.go(local, current, goals)
        others = [name for name in goals if name != current]
        self.protect_draft(others)
        box = self.open_switcher(others)
        self.filters(box, others)
        p.keyboard.press("Escape")
        expect(p.locator(PANEL)).to_have_count(0)
        expect(p.locator(SWITCH)).to_be_focused()
        self.location(*goals[current])
        box = self.open_switcher(others, shortcut=True)
        self.find(box, others, target, goals, outage)
        self.go(box, target, goals)
        # Open directly from an approval that would normally accept Y or N.
        question = p.locator(".decision.approve:not([data-moved])")
        expect(question).to_be_visible()
        expect(question).to_be_focused()
        self.open_switcher([name for name in goals if name != target], shortcut=True)
        expect(p.locator(PANEL + " :focus")).to_have_count(1)
        p.keyboard.press("y")
        p.keyboard.press("n")
        p.keyboard.press("Escape")
        expect(p.locator(PANEL)).to_have_count(0)
        expect(question.locator("[data-key=y]")).to_be_enabled()
        expect(question.locator("form")).to_have_count(0)
        self.back(goals[target][0], goals)
        require(not self.errors, str(self.errors))


def run(binary, root, browser):
    env = environment(root)
    projects = [project(root, name, binary, env) for name in ("reports", "notebook")]
    for folder, command, _ in projects:
        command(binary, "trust", "set", "trusted", folder)
    # Only the disposable home knows these paths. The service reads them through
    # its normal recent-projects API, so the switcher can find the second repo.
    trusted, = (root / "home").rglob("trusted-folders.txt")
    trusted.with_name("recent-projects.txt").write_text(
        "".join(f"{folder}\n" for folder, _, _ in projects), encoding="utf-8"
    )
    reports, command, seed_reports = projects[0]
    notes, _, seed_notes = projects[1]
    goals = {
        "reports complete": (reports, seed_reports(False)),
        "notebook question": (notes, seed_notes(True)),
    }
    before = snapshot(binary, projects)
    with desktop(binary, env, root) as service:
        for locale in ("zh-TW", "en-US"):
            for width in (1280, 390, 320):
                with browser.new_context(
                    locale=locale,
                    viewport={"width": width, "height": 800},
                    color_scheme="dark" if width < 600 else "light",
                    reduced_motion="reduce",
                    service_workers="block",
                ) as ctx:
                    link = address(service, reports, None).split("&project=", 1)[0]
                    tab = Visit(ctx, link, locale)
                    if len(goals) == 2:
                        # Simulate other people finishing work while the owner is
                        # already on the dashboard. Do not reload the browser.
                        tab.rows(tab.page.locator(".welcome .overview"), goals)
                        # Newer than the notebook, with a larger impact, a
                        # permission and a failed check in the same goal.
                        mixed = fixtures()["shop", "en"]
                        mixed["title"] = "reports question"
                        file = root / "practice.json"
                        file.write_text(json.dumps(mixed))
                        made = json.loads(command(binary, "goal", "run", file, "--yes", "--json", allow_wait=True))
                        require(made["counts"]["blocked"] == 2, "Missing approval or failure")
                        goals["reports question"] = (reports, made["id"])
                        goals["notebook complete"] = (notes, seed_notes(False))
                        after = snapshot(binary, projects)
                        require(all(after[k] == v for k, v in before.items()), "Opening the dashboard changed a goal")
                        require(set(after) == {(str(path), key) for path, key in goals.values()}, "Wrong fixture set")
                        before = after
                    tab.visit(goals, outage=locale == "zh-TW" and width == 390)
                require(snapshot(binary, projects) == before, "Navigation changed a goal or its journal")
                print(f"{locale} {width}px: two projects, four goals, filters, Escape and navigation passed", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/aixlarity"))
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    executable = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    options = {"executable_path": executable} if args.browser == "chromium" else {}
    with sync_playwright() as pw, getattr(pw, args.browser).launch(**options) as browser:
        with tempfile.TemporaryDirectory(prefix="aix-overview-") as temp:
            run(binary, Path(temp).resolve(), browser)


if __name__ == "__main__":
    main()
