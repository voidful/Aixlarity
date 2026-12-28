"""Time one real 3-minute activity gap across 100 local scripted agents.

Use a disposable trusted project, a separate unanswered request and an isolated
HOME. No model or external site is used. --baseline measures the previous release
with its original Team view. The same work starts in the same order in both.
"""

import argparse
import json
import subprocess
import tempfile
import time
from pathlib import Path
from urllib.parse import urlsplit

from overview import PANEL, SWITCH, Visit, snapshot
from panel import address, expect, project, require, sync_playwright
from recap import desktop, environment

SIZE = 100
GAP = "button.activity-gap"


def plan(zh):
    jobs = []
    for i in range(1, SIZE + 1):
        name = f"job{i:03}"
        # A title alone cannot tell the first and last tickets apart.
        if i in (1, SIZE):
            title = "核對退款明細" if zh else "Check refund totals"
        else:
            title = f"更新地區報表 {i:02}" if zh else f"Update regional report {i:02}"
        path = f"reports/{name}.txt"
        steps = ["read data/refunds.csv"]
        if i != SIZE:
            steps += ["sleep 66000", "read data/sales.csv"]
        # No journal entries between the initial read and this update. The
        # view and the summary cache must both notice the new activity.
        steps += ["sleep 225000", "read data/receipts.csv", "sleep 180000", f"write {path} done"]
        jobs.append(dict(id=name, title=title, instructions="\n".join(steps), mandate={"write": [path]},
                         checks=[dict(name="report", run=f"grep -Fx done {path}")]))
    return dict(title="每月營運報表" if zh else "Monthly reporting", executor="fake",
                limits=dict(workers=SIZE, exactly=True, tries=1), tickets=jobs)


class Observer(Visit):
    def __init__(self, *args):
        self.opened = []
        super().__init__(*args)

    def route(self, route):
        request = route.request
        target = urlsplit(request.url)
        if target.scheme == "http" and target.netloc == self.origin and target.path == "/api/call":
            body = request.post_data_json
            if body["method"] in ("goals/dossier", "goals/ticket_diff"):
                self.opened.append(body["params"]["ticket"])
                return route.continue_()
        return super().route(route)


def watch(args, browser, server, work, goal, reference, binary, started):
    folder, cli, _ = work
    zh = args.locale == "zh-TW"
    home = browser.new_context(locale=args.locale, viewport={"width": 1360, "height": 800}, reduced_motion="reduce")
    user = Observer(home, address(server, folder, goal), args.locale)
    page = user.page
    page.locator("button[data-view=team]").wait_for()

    def capture(tab, label):
        if args.screenshots:
            args.screenshots.mkdir(parents=True, exist_ok=True)
            tab.screenshot(path=args.screenshots / f"activity-{'zh' if zh else 'en'}-{label}.png")

    target = f"job{SIZE:03}"
    if args.baseline:
        # Enter Team only once, after the threshold. Wait for each render
        # before counting the next expansion, even on a high-latency machine.
        page.wait_for_timeout(max(1, 185000 - int((time.monotonic() - started) * 1000)))
        page.locator("button[data-view=team]").click()
        cards = page.locator(".handoff")
        expect(cards).to_have_count(24)
        for n in range(4):
            expect(page.locator(f'.handoff[data-index="{SIZE - 1}"]')).to_have_count(0)
            page.locator("button.team-more").click()
            expect(cards).to_have_count(min((n + 2) * 24, SIZE))
        expect(cards.last).to_have_attribute("data-index", str(SIZE - 1))
        require(not user.errors, str(user.errors[:3]))
        print(f"Baseline: Team + 4 expansions to list ticket {SIZE}")
        return

    def gaps():
        data = json.loads(cli(binary, "goal", "list", "--quiet-agents", "--json"))
        require(not data["unreadable"], "Unexpected unreadable goals")
        return data["goals"]

    def slots():
        return json.loads(cli(binary, "goal", "status", goal, "--activity", "--json"))["active"]

    require(not gaps() and len(slots()) == SIZE, "Bad initial state")
    remote = browser.new_context(locale=args.locale, viewport={"width": args.width, "height": 812},
                                 has_touch=True, color_scheme="dark", reduced_motion="reduce")
    remote.add_init_script("const wall = Date.now; Date.now = () => wall() + 12*60*1000")
    phone = Observer(remote, address(server, folder, goal), args.locale)
    narrow = phone.page
    narrow.locator("button[data-view=team]").wait_for()
    expect(narrow.locator(GAP)).to_have_count(0)
    narrow.goto(address(server, folder, reference))
    narrow.locator(SWITCH).tap()
    panel = narrow.locator(PANEL)
    panel.locator(".activity-row").first.wait_for()
    expect(panel.locator("[data-group=quiet]")).to_have_count(0)
    expect(page.locator(GAP)).to_have_count(0)

    print(f"{args.browser} {args.locale} · {SIZE} running, waiting for a real activity gap", flush=True)
    expect(page.locator(GAP)).to_be_visible(timeout=205000)
    rows, active = gaps(), slots()
    require(len(rows) == 1 and rows[0]["quiet"]["working"] == 1 and rows[0]["quiet"]["reviewing"] == 0,
            "Summary counts disagree")
    require(active[0]["ticket"] == target and sum(slot["quiet"] for slot in active) == 1, "Wrong slot")
    require(180000 < active[0]["gap_ms"] < 225000 and "data/" not in json.dumps([rows, active]),
            "Wrong observed time or raw log leaked")
    require("job100" not in json.dumps(rows) and "job100" in cli(binary, "goal", "status", goal, "--activity"),
            "Ticket identity belongs only in single-goal status")
    capture(page, "timeline")
    page.locator(GAP).click()
    first = page.locator(".handoff").first
    expect(first.locator("code.slot-id")).to_have_text(target)
    expect(first.locator(".turn-limit")).to_be_visible()
    expect(first.locator(".inspect")).to_be_in_viewport(ratio=1)
    capture(page, "team")
    expect(page.locator("[data-sort=gap]")).to_be_focused()
    page.keyboard.press("ArrowDown")
    expect(first.locator(".inspect")).to_be_focused()
    require(not user.opened, "Focus alone opened a ticket")
    page.keyboard.press("Enter")
    expect(page.locator(".drawer")).to_be_visible()
    require(user.opened and set(user.opened) == {target}, "Opened the other ticket with the same title")

    panel.locator("button[data-group=quiet]").tap(timeout=15000)
    phone.fits(panel)
    capture(narrow, "switch")
    panel.locator(".activity-row").tap()
    card = narrow.locator(".handoff").first
    expect(card.locator("code.slot-id")).to_have_text(target)
    expect(card.locator(".inspect")).to_be_in_viewport(ratio=1)
    phone.location(folder, goal)
    require(not phone.opened, "Switching goals selected a ticket")
    capture(narrow, "mobile")
    # Leave keyboard focus on the fast-changing first row past the pointer
    # cooldown. The next read must not send this row to an unrendered page.
    card.locator(".inspect").focus()
    print(f"{args.width}px · 1 shortcut · {target} first · correct duplicate opened · approval untouched", flush=True)

    expect(page.locator(GAP)).to_have_count(0, timeout=55000)
    expect(narrow.locator(GAP)).to_have_count(0)
    require(not gaps() and not any(slot["quiet"] for slot in slots()), "Did not recover")
    expect(card.locator(".inspect")).to_be_focused()
    expect(card.locator("code.slot-id")).to_have_text(target)
    expect(card).to_contain_text("data/receipts.csv")
    narrow.locator("[data-sort=gap]").focus()
    expect(card.locator("code.slot-id")).not_to_have_text(target)
    narrow.goto(address(server, folder, reference))
    narrow.locator(SWITCH).tap()
    panel.locator(".activity-row").first.wait_for()
    expect(panel.locator("button[data-group=quiet]")).to_have_count(0)
    require(not user.errors and not phone.errors, str((user.errors + phone.errors)[:3]))
    print("Recovered on the next activity, with no journal change", flush=True)


def run(args):
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="activity-") as tmp:
        root = Path(tmp).resolve()
        env = environment(root)
        work = project(root, "reports", binary, env)
        folder, cli, seed = work
        cli(binary, "trust", "set", "trusted", folder)
        reference = seed(True)
        path = root / "reports.json"
        path.write_text(json.dumps(plan(args.locale == "zh-TW")), encoding="utf-8")
        started = time.monotonic()
        proc = subprocess.Popen([binary, "goal", "run", str(path), "--yes", "--json"], cwd=folder, env=env,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        goal = None
        try:
            while True:
                require(proc.poll() is None, "Offline run ended before observation")
                views = json.loads(cli(binary, "goal", "list", "--json"))
                view = next((v for v in views if v["id"] != reference), None)
                if view:
                    goal = view["id"]
                    if view["counts"]["working"] == SIZE:
                        break
                require(time.monotonic() - started < 60, "Could not start 100 agents")
                time.sleep(.2)
            before = snapshot(binary, [work])
            with desktop(binary, env, root) as server, sync_playwright() as pw, getattr(pw, args.browser).launch() as browser:
                watch(args, browser, server, work, goal, reference, binary, started)
            require(snapshot(binary, [work]) == before, "Observation changed the goal or checkout")
        finally:
            if proc.poll() is None and goal:
                cli(binary, "goal", "stop", goal, allow_wait=True)
            try:
                proc.communicate(timeout=15)
            except subprocess.TimeoutExpired:
                proc.terminate()
                proc.communicate(timeout=15)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--locale", choices=("zh-TW", "en-US"), default="zh-TW")
    parser.add_argument("--width", type=int, default=375)
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--baseline", action="store_true")
    run(parser.parse_args())
