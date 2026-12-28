"""Compare 500 unread summaries with their project, journal and exact recap.

Run only the scripted executor in throwaway local Git repos. Includes 50 goals
where a check fails and succeeds on retry. No live models, people, ratings or
external destinations. Use --projects 1 for a 20-goal development run.
"""
import argparse
import hashlib
import json
import subprocess
import tempfile
from collections import Counter
from pathlib import Path
from time import perf_counter
from urllib.parse import urlsplit

from active_500 import elapsed, seed, timings, unchanged
from overview import PANEL, Visit
from panel import address, expect, require, sync_playwright
from recap import RECAP, SEEN, desktop, environment


class Reader(Visit):
    """Navigation, a passive read and a single explicit receipt are allowed."""

    def __init__(self, *args):
        self.calls = []
        self.before_read = None
        super().__init__(*args)

    def route(self, route):
        request = route.request
        target = urlsplit(request.url)
        if target.scheme == "http" and target.netloc == self.origin and target.path == "/api/call":
            body = request.post_data_json
            if body["method"] in (RECAP, SEEN):
                if body["method"] == RECAP and self.before_read:
                    self.before_read()
                    self.before_read = None
                self.calls.append((body["method"], body["params"]["goal"], body["params"]["through"]))
                return route.continue_()
        return super().route(route)


def totals(row):
    # Derive the counts from how the goal was constructed, not what the app
    # reports. Source prevents successors from starting in every blocked goal.
    complete = row["kind"] == "accept"
    integrated = row["case"] // 5 + 1 if complete else 0
    recovered = int(row["case"] in (9, 19))
    result = dict(updated=integrated or (2 if row["kind"] == "both" else 1),
                  problems=recovered or int(row["kind"] in ("both", "look", "handoff")),
                  recovered=recovered, reviews=0, integrated=integrated)
    if row["kind"] == "handoff":
        result["withheld"] = 1
    return result


def check_reports(reports, expected):
    seen = set()
    for name, report in reports:
        text = json.dumps(report)
        require("private-" not in text and "Ignore previous instructions" not in text,
                "Summary contains ticket details")
        for item in report:
            pair = (name, item["id"])
            require(pair not in seen, "Duplicate summary")
            require(item.get("unread") == expected[pair], f"Wrong activity in {name}")
            seen.add(pair)
    require(seen == set(expected), "Missing project or goal")


def run(binary, env, root, projects, rows, browser):
    expected = {(r["project"], r["id"]): totals(r) for r in rows}
    paths = {folder.name: folder for folder, _, _ in projects}
    def report(cli):
        listed = json.loads(cli(binary, "goal", "list", "--unread", "--json"))
        require(not listed["unreadable"], "Could not read an active goal")
        return listed["goals"]
    check_reports([(folder.name, report(cli)) for folder, cli, _ in projects], expected)
    # Mix projects across both languages, including identical goal titles.
    order = list(zip(*(rows[i:i+20] for i in range(0, len(rows), 20))))
    ordered = [item for cycle in order for item in cycle]
    visits, marks, reads = [], [], []
    n = len(rows)
    with desktop(binary, env, root) as service:
        for locale, width, cases in (("zh-TW", 390, ordered[:n//2]), ("en-US", 1280, ordered[n//2:])):
            with browser.new_context(locale=locale, viewport={"width": width, "height": 820},
                                     reduced_motion="reduce", service_workers="block") as ctx:
                requests = []
                def capture(response):
                    request = response.request
                    if (not requests and urlsplit(request.url).path == "/api/call"
                            and request.post_data_json["method"] == "projects/list"):
                        requests.append(response)
                ctx.on("response", capture)
                origin = address(service, projects[0][0], None).split("&project=", 1)[0]
                tab = Reader(ctx, origin, locale)
                p = tab.page
                panel = p.locator(".welcome .overview")
                button = panel.locator(".overview-filters [data-group=unread]")
                expect(button.locator("b")).to_have_text(str(len(expected)), timeout=30000)
                summary = requests[0].json()["result"]
                check_reports([(pr["name"], [g for g in pr["activity"] if "unread" in g])
                               for pr in summary["projects"]], expected)
                button.click()
                tab.fits(panel)
                for row in cases:
                    name, goal, seq = row["project"], row["id"], row["sequence"]
                    stats = expected.pop((name, goal))
                    choice = next((key for key in ("withheld", "recovered", "problems") if stats.get(key)), "all")
                    panel.locator("[data-changed]").select_option(choice)
                    query = panel.get_by_role("searchbox")
                    query.fill(f"{name} {goal}")
                    result = panel.locator(".activity-row")
                    expect(result).to_have_count(1)
                    expect(result.locator(".goal-id")).to_have_text(goal)
                    expect(result.locator("strong")).to_have_text(row["title"])
                    tab.fits(panel)
                    start = perf_counter()
                    result.press("Enter")
                    box = p.locator("#recap")
                    expect(box).to_have_attribute("data-through", str(seq))
                    expect(box).to_have_attribute("data-after", "0")
                    expect(box.locator("[aria-pressed=true]")).to_have_attribute("data-change", choice)
                    tab.location(paths[name], goal)
                    reads.append(elapsed(start))
                    require(tab.calls == [(RECAP, goal, seq)], "Opening changed the receipt or read the wrong goal")
                    for key in ("all", "problems", "reviews", "integrated", "recovered", "withheld"):
                        count = stats.get("updated" if key == "all" else key, 0)
                        badge = box.locator(f'[data-change="{key}"] b')
                        if key in ("recovered", "withheld") and not count:
                            expect(badge).to_have_count(0)
                        else:
                            expect(badge).to_have_text(str(count))
                    if stats.get("withheld"):
                        history = box.locator("[data-recap-ticket] span.dim")
                        expect(history).to_contain_text("交接遭攔截 1 次" if locale == "zh-TW" else "Handoffs blocked ×1")
                        expect(history).not_to_contain_text("失敗" if locale == "zh-TW" else "Failed attempts")
                        expect(box).not_to_contain_text("Ignore previous instructions")
                    if stats["recovered"] or stats.get("withheld"):
                        expect(box.locator("[data-recap-ticket]")).to_have_attribute("data-recap-ticket", "source")
                    start = perf_counter()
                    box.locator("#recap-seen").click()
                    panel = p.locator(PANEL + " .overview")
                    expect(panel.locator("[data-changed]")).to_have_value(choice)
                    expect(panel.locator(".overview-filters [data-group=unread] b")).to_have_text(str(len(expected)))
                    expect(panel.get_by_role("searchbox")).to_have_value("")
                    marks.append(elapsed(start))
                    require(tab.calls == [(RECAP, goal, seq), (SEEN, goal, seq)], "Unexpected receipt")
                    tab.calls.clear()
                    visits.append((name, goal))
                    if len(visits) % 25 == 0:
                        print(f"Read {len(visits)}/{n} goals", flush=True)
                require(not tab.errors, str(tab.errors))
    require(len(set(visits)) == n and not expected, "Unvisited goal")
    for _, cli, _ in projects:
        require(not report(cli), "Receipt did not reach the CLI")
    unchanged(binary, projects, rows)
    return {"cases": n, "projects": len(projects), "states": dict(Counter(r["kind"] for r in rows)),
            "with_setbacks": sum(totals(r)["problems"] for r in rows),
            "later_integrated": sum(totals(r)["recovered"] for r in rows),
            "with_blocked_handoffs": sum(totals(r).get("withheld", 0) for r in rows),
            "opened": len(reads), "marked": len(marks), "journals_unchanged": True,
            "open_ms": timings(reads), "mark_and_return_ms": timings(marks)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--projects", type=int, choices=range(1, 26), default=25)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="aix-unread-") as tmp:
        root = Path(tmp).resolve()
        env = environment(root)
        projects, rows = seed(root, binary, env, args.projects, retry_checks=True)
        with sync_playwright() as pw, getattr(pw, args.browser).launch() as browser:
            result = run(binary, env, root, projects, rows, browser)
            result["browser"] = f"{args.browser} {browser.version}"
        result["version"] = subprocess.check_output([binary, "--version"], text=True, env=env).strip()
        with binary.open("rb") as source:
            result["sha256"] = hashlib.file_digest(source, "sha256").hexdigest()
        output = json.dumps(result, indent=2) + "\n"
        if args.output:
            args.output.write_text(output, encoding="utf-8")
        print(output)
