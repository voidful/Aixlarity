"""Open an older collaboration goal, carry one read receipt both ways and resume.

Use trusted, already downloaded executables. Every run gets a temporary Git
project, an isolated home and a scripted executor. No model login is needed.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import tempfile

from guard_recap import BLOCKS, SAMPLE, plan
from panel import address, expect, project, require, sync_playwright
from recap import desktop, environment
from unread_500 import Reader


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def version(run, binary):
    match = re.fullmatch(r"aixlarity (\d+\.\d+\.\d+)", run(binary, "--version").strip())
    require(match, "Expected an Aixlarity release")
    return tuple(map(int, match[1].split(".")))


def approvals(view):
    # Match the pending operation, not just the number of questions. Later
    # versions also show derived information like the number of successors.
    return {item["ticket"]: item["detail"] for need in view["needs"] if need["kind"] == "approve"
            for item in need["items"]}


def round_trip(root, browser, previous, current, locale):
    zh = locale == "zh-TW"
    env = {**environment(root), "CFFIXED_USER_HOME": str(root / "home"), "AIXLARITY_LANG": locale}
    folder, run, _ = project(root, "upgrade", previous, env)
    initial_head = run("git", "rev-parse", "HEAD")

    def untouched():
        # A clean status alone would also pass after an unintended commit.
        return run("git", "rev-parse", "HEAD") == initial_head and not run("git", "status", "--porcelain")

    before, after = version(run, previous), version(run, current)
    require((0, 12, 1) <= before < after and after >= (0, 22, 1),
            "Use a previous version from 0.12.1 onward and a newer version from 0.22.1 onward")
    run(previous, "trust", "set", "trusted", folder)
    spec = plan(zh)
    # Older versions cannot produce a blocked-handoff event. Give them
    # normal work instead of asking them to recognize a later safeguard.
    blocked = BLOCKS if before >= (0, 14, 0) else set()
    for ticket in spec["tickets"]:
        if not blocked:
            ticket["instructions"] = ticket["instructions"].replace(SAMPLE, "checked")
        if ticket["id"] == "mail":
            ticket["instructions"] = "ask wc -l support.csv\n" + ticket["instructions"]
    require(spec["executor"] == "fake" and not any(t.get("executor") for t in spec["tickets"]),
            "Only use the scripted executor")
    path = root / "plan.json"
    path.write_text(json.dumps(spec, ensure_ascii=False), encoding="utf-8")
    first = json.loads(run(previous, "goal", "run", path, "--yes", "--json", allow_wait=True))
    goal = first["id"]
    run(previous, "goal", "budget", "19.75", "--goal", goal)

    def status(binary):
        return json.loads(run(binary, "goal", "status", goal, "--json"))

    def journals():
        # These small synthetic journals should grow only by appending. A
        # matching count would hide a rewrite of a past decision.
        return {p: p.read_bytes() for p in (root / "home").rglob("journal.jsonl")}

    def recap():
        raw = run(current, "goal", "recap", "--goal", goal, "--json")
        require(all(text not in raw for text in (SAMPLE, "report.csv", "support.csv")), "Private text in recap")
        return json.loads(raw)

    def explain(view):
        if after < (0, 24, 0):
            return
        raw = run(current, "goal", "explain", goal, "--json")
        require(all(text not in raw for text in (SAMPLE, "report.csv", "support.csv", '"output"', '"instructions"')),
                "An old command or handoff entered a report")
        data = json.loads(raw)
        require(data["sequence"] == view["sequence"] and not data["accepted"] and not data["complete"],
                "Wrong review point for an unfinished goal")
        require(data["totals"]["integrated"] == view["counts"]["integrated"], "Wrong integration history")
        require({t["id"] for t in data["tickets"] if t["stage"] == "asking"} == set(approvals(view)),
                "Wrong pending requests after upgrade")
        require({t["id"] for t in data["tickets"] if t["cause"] == "context_blocked"} == blocked,
                "Lost a blocked handoff during upgrade")
        for ticket in data["tickets"]:
            if ticket["id"] in blocked:
                require(not ticket["files"] and not ticket["proven"], "A blocked proposal gained credit")
            if ticket["proven"]:
                require(ticket["order"] and ticket["alone"]["passed"] and ticket["merged"]["passed"],
                        "An old commit has no corresponding check records")

    original = status(previous)
    end = original["sequence"]
    pending = approvals(original)
    require(set(pending) == {"mail", "export"} and not original["accepted"], "Expected two pending requests")
    require(original["workers"] == 3 and original["budget_usd"] == 19.75, "Missing original limits")
    require(original["counts"]["integrated"] == len(spec["tickets"]) - len(pending) - len(blocked),
            "Unexpected integration count")
    saved = journals()
    require(saved, "Missing goal journal")
    explain(original)

    def unchanged(binary):
        view = status(binary)
        for field in ("id", "title", "counts", "state", "mode", "workers", "budget_usd", "spent_usd", "sequence", "accepted"):
            require(view[field] == original[field], f"Reading changed {field}")
        require(approvals(view) == pending, "Reading changed a pending request")
        require(journals() == saved and untouched(), "Reading changed the goal or project")

    def inspect(binary, seen, mark):
        opts = dict(locale=locale, viewport={"width": 390 if zh else 1280, "height": 850}, service_workers="block")
        with desktop(binary, env, root) as service, browser.new_context(**opts) as ctx:
            reader = Reader(ctx, address(service, folder, goal), locale)
            page = reader.page
            page.locator("#recap-open").click()
            box = page.locator("#recap")
            expect(box).to_have_attribute("data-after", str(seen))
            expect(box).to_have_attribute("data-through", str(end))
            for text in (SAMPLE, "report.csv", "support.csv"):
                expect(box).not_to_contain_text(text)
            if binary == current and seen == 0:
                if blocked:
                    box.locator("[data-change=withheld]").click()
                    expect(box.locator("[data-recap-ticket]")).to_have_count(len(blocked))
                box.get_by_role("searchbox").fill("terms")
                expect(box.locator("[data-recap-ticket]")).to_have_count(1)
                expect(box.locator("[data-recap-ticket]")).to_have_attribute("data-recap-ticket", "terms")
            button = box.locator("#recap-seen")
            if mark:
                button.click()
                expect(box).to_have_count(0)
            else:
                expect(button).to_have_count(int(seen < end))
            require(not reader.errors, f"Unexpected browser actions: {reader.errors}")
        unchanged(binary)

    unchanged(current)
    report = recap()
    require(report["after"] == 0 and report["through"] == end and len(report["tickets"]) == 15, "Incomplete recap")
    require({t["id"] for t in report["tickets"] if t.get("withheld")} == blocked, "Lost handoff history")
    # One deliberate read per project. Alternate who sends the receipt.
    inspect(previous, 0, zh)
    inspect(current, end if zh else 0, not zh)
    inspect(previous, end, False)
    require(recap()["after"] == end, "Read position went backwards")
    unchanged(current)

    # The first intentional change comes after every read-only check. The
    # fake executor records the answer without executing the requested text.
    run(current, "goal", "approve", "export", "--goal", goal)
    run(current, "goal", "resume", goal, "--yes", "--json", allow_wait=True)
    result = status(current)
    explain(result)
    require(approvals(result) == {"mail": pending["mail"]}, "The second request must still be pending")
    require(result["counts"]["integrated"] == original["counts"]["integrated"] + 1, "Wrong integration count")
    require({item["ticket"] for need in result["needs"] for item in need.get("items", [])
             if item.get("context_blocked")} == blocked, "A blocked handoff was released")
    require(result["workers"] == 3 and result["budget_usd"] == 19.75, "Resuming changed the limits")
    changes = recap()
    require(changes["after"] == end and [(t["id"], t.get("integrated")) for t in changes["tickets"]] == [("export", True)],
            "The next recap must show only the approved ticket")
    require(not result["accepted"] and untouched(), "The result must await acceptance")
    require(all(path.read_bytes().startswith(content) for path, content in saved.items()),
            "Resuming rewrote the old journal")
    return dict(previous=".".join(map(str, before)), current=".".join(map(str, after)), locale=locale, tickets=15,
                blocked=len(blocked), read_by="previous" if zh else "current", journal_unchanged_on_read=True,
                journal_prefix_preserved=True, project_unchanged=True, workers=3, budget_usd=19.75,
                resumed="export", still_pending="mail", accepted=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--previous", type=Path, nargs="+", required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    current = args.binary.resolve(strict=True)
    checks = []
    with sync_playwright() as pw, getattr(pw, args.browser).launch() as browser:
        for path in args.previous:
            previous = path.resolve(strict=True)
            for locale in ("zh-TW", "en-US"):
                with tempfile.TemporaryDirectory(prefix="aix-upgrade-") as folder:
                    result = round_trip(Path(folder).resolve(), browser, previous, current, locale)
                result["previous_sha256"] = digest(previous)
                checks.append(result)
                print(locale, result["previous"], "→", result["current"], "read, return and resume passed", flush=True)
        report = dict(browser=f"{args.browser} {browser.version}", current_sha256=digest(current), checks=checks)
    if args.output:
        args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
