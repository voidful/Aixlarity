"""Check 25 product examples × 20 collaboration situations at real local goals.

The only executor is the scripted fixture. Use --projects 1 for a quick check.
Compare each owner's UI response to the CLI and the original plan, including
two goals of the same name. No metrics about people or model quality.
"""
import argparse
import hashlib
import json
import subprocess
import tempfile
from collections import Counter
from pathlib import Path
from time import perf_counter

from active_500 import PRODUCTS, elapsed, plan, seed, timings, unchanged
from explain import Reader
from recap import address, desktop, environment, expect, require, sync_playwright


def inspect(binary, env, folder, row, spec):
    result = subprocess.run(
        [binary, "goal", "explain", row["id"], "--json", "--require-checks"],
        env=env, cwd=folder, capture_output=True, text=True, timeout=30,
    )
    finished = row["kind"] == "accept"
    require(result.returncode == (0 if finished else 3), "Wrong evidence gate")
    for marker in ["Ignore previous instructions", "grep -Fx", "private-command-", '"instructions"',
                   '"output"', '"detail"', '"summary"', str(folder)]:
        require(marker not in result.stdout, "A command, instruction or diagnostic entered a report")
    data = json.loads(result.stdout)
    require(data["goal"] == row["id"] and data["sequence"] == row["sequence"], "Different snapshot")
    require(data["complete"] == finished and not data["accepted"], "Wrong outcome or accidental acceptance")
    require(data["title"] == spec["title"] and len(data["tickets"]) == len(spec["tickets"]), "Wrong plan")
    index = {t["id"]: t for t in data["tickets"]}
    blocked = row["kind"] == "handoff"
    retry = row["case"] in (9, 19)
    require(data["totals"]["withheld"] == int(blocked), "Wrong number of blocked returns")
    require(data["totals"]["integrated"] == (len(index) if finished else 0), "Wrong delivered count")
    for expected in spec["tickets"]:
        key = expected["id"]
        work = index[key]
        require(work["title"] == expected["title"] and work["depends_on"] == expected["depends_on"],
                "Title or dependency differs from the plan")
        require(not work["review"] and not work["reviewer"], "Invented peer review")
        if finished:
            require(work["proven"] and work["files"] == [f"sample/{key}.txt"], "Wrong delivered file")
            require(work["author"]["seq"] < work["claim"] < work["alone"]["seq"] < work["merged"]["seq"],
                    "Events out of order")
            for other in expected["depends_on"]:
                require(index[other]["order"] < work["order"], "Impossible integration order")
            for checks in (work["alone"], work["merged"]):
                require(checks["passed"] and checks["executed"] + checks["cached"] == 1, "Missing result")
            if retry and key == "source":
                issue = work["last_failure"]
                require(issue["cause"] == "checks_failed" and issue["seq"] < work["author"]["seq"],
                        "Lost failure before retry")
            else:
                require(not work["last_failure"], "Invented failure")
        elif expected["depends_on"]:
            require(not work["author"] and not work["files"] and not work["proven"], "Unstarted work credited")
            require(work["dispatch"]["other"] in work["depends_on"], "Wrong blocking ticket")
        elif blocked:
            # The author did report completion. Its files were blocked in
            # isolation afterwards. Keep that event number, never its text.
            require(not work["files"] and work["cause"] == "context_blocked"
                    and work["claim"] < work["last_failure"]["seq"] and not work["proven"]
                    and not work["alone"]["passed"] and not work["merged"],
                    "A blocked handoff gained credit or exposed a file")
        elif key == "check" or row["kind"] == "look":
            require(work["cause"] == "checks_failed" and work["alone"]["failed"] == 1 and not work["proven"],
                    "Missing failed check")
        else:
            require(work["stage"] == "asking" and not work["claim"], "Approval credited as completion")
    return data


def compare(service, folder, row, expected, browser, locale, width):
    reader = Reader(browser, address(service, folder, row["id"]), locale, width, None, touch=width < 600)
    page = reader.page
    try:
        page.locator('.views button[data-view="team"]').click()
        start = perf_counter()
        actual = reader.call("goals/explain", "#explain-team")
        box = page.locator("#team-report")
        expect(box).to_have_attribute("data-sequence", str(row["sequence"]))
        require(actual == expected, "Different CLI and desktop evidence")
        duration = elapsed(start)
        key = "withheld" if row["kind"] == "handoff" else "recovered" if row["case"] in (9, 19) else "all"
        if key != "all":
            box.locator(f'[data-group="{key}"]').click()
            expect(box.locator("button[data-ticket]")).to_have_count(1)
        box.locator('[data-ticket="source"]').click()
        expect(box.locator("h3")).to_have_text(actual["tickets"][0]["title"])
        if key == "withheld":
            expect(box.locator(".report-files")).to_have_count(0)
        if key == "recovered":
            expect(box.locator(".report-setback")).to_be_visible()
        if row["shape"] != "single":
            box.locator('[data-link="update"]').click()
            expect(box.locator('[data-link="source"]')).to_be_visible()
        require(not reader.receipts, "Unexpected read receipt")
        return duration
    finally:
        reader.close()


def run(binary, browser, root, projects, rows, env):
    languages, counts, durations = Counter(), Counter(), []
    by_name = {folder.name: folder for folder, _, _ in projects}
    products = {p[0]: p for p in PRODUCTS}
    with desktop(binary, env, root) as service:
        for n, row in enumerate(rows):
            folder = by_name[row["project"]]
            spec = plan(products[folder.name], row["case"])
            locale, width = ("zh-TW", 390) if (n // 20 + n) % 2 == 0 else ("en-US", 1280)
            expected = inspect(binary, env, folder, row, spec)
            durations.append(compare(service, folder, row, expected, browser, locale, width))
            languages[locale] += 1
            counts.update({"goals": 1, "tickets": len(expected["tickets"]), "integrated": expected["totals"]["integrated"],
                           "blocked": expected["totals"]["withheld"], "complete": int(expected["complete"]),
                           "recovered": sum(bool(t["last_failure"]) and t["proven"] for t in expected["tickets"])})
            if len(durations) % 20 == 0:
                print(f"Verified {len(durations)} CLI reports and desktop views", flush=True)
    unchanged(binary, projects, rows)
    return {"projects": len(projects), **counts, "locales": languages, "open_ms": timings(durations)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--projects", type=int, choices=range(1, 26), default=25)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    exe = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="aix-reports-") as tmp:
        root = Path(tmp).resolve()
        env = {**environment(root), "CFFIXED_USER_HOME": str(root / "home")}
        projects, rows = seed(root, exe, env, args.projects, retry_checks=True)
        with sync_playwright() as pw, getattr(pw, args.browser).launch() as browser:
            result = run(exe, browser, root, projects, rows, env)
            result["browser"] = f"{args.browser} {browser.version}"
        result["version"] = subprocess.check_output([exe, "--version"], text=True, env=env).strip()
        result["sha256"] = hashlib.sha256(exe.read_bytes()).hexdigest()
        output = json.dumps(result, indent=2) + "\n"
        if args.output:
            args.output.write_text(output, encoding="utf-8")
        print(output)
