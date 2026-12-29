"""Run the website's fake exercises with a packaged CLI and record only public states."""

import argparse
import hashlib
import json
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
VERSION = "0.24.0"
PACKAGE = HERE.parents[1] / "dist" / f"app-v{VERSION}" / "Aixlarity.app/Contents/Helpers/aixlarity"
OUTPUT = HERE / "runs.json"
CASES = {"shop", "transit", "notes", "audio", "archive", "access"}
GRAPH = {
    "source": [],
    "permission": [],
    "check": ["source"],
    "join": ["permission"],
    "finish": ["check", "join"],
}
PATHS = (("allow", "retry"), ("deny", "retry"), ("retry", "allow"), ("retry", "deny"))


def require(condition, problem):
    # These checks also protect the machine running the exercise, even under python -O.
    if not condition:
        raise ValueError(problem)


def unique(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "Duplicate JSON field")
    return result


def fields(obj, names):
    require(type(obj) is dict and set(obj) == set(names.split()), "Unexpected or missing field")


def label(text):
    require(type(text) is str and 0 < len(text) <= 512, "Invalid text")
    require(text.isprintable() and ">" not in text, "Only plain, single-line text is allowed")


def file_for(case, ticket):
    return f"demo/{case}/{ticket}.txt"


# The price examples contain NT$120. No other dollar sign, leading
# option, ASCII quote, escape sequence or line break is needed here.
def record_text(text):
    label(text)
    plain = re.sub(r"NT\$(?=[0-9])", "NT", text)
    require(
        re.fullmatch(
            r"[A-Za-z0-9\u4e00-\u9fff][A-Za-z0-9\u4e00-\u9fff !(),.:=·×–“”→、。「」！（），／-]*", plain
        ),
        "Unexpected character in example text",
    )


def validate(case):
    """The fake writes real files and checks run real commands. Accept a small language."""
    fields(case, "id lang label brief permission issue goal")
    name = case["id"]
    require(name in CASES and case["lang"] in ("zh-Hant", "en"), "Unknown exercise")
    for field in ("label", "brief", "permission", "issue"):
        label(case[field])
    goal = case["goal"]
    fields(goal, "title executor limits tickets")
    label(goal["title"])
    require(goal["executor"] == "fake", "Only fake is allowed")
    limits = goal["limits"]
    fields(limits, "workers tries")
    require(
        all(type(n) is int for n in limits.values()) and limits == {"workers": 3, "tries": 1},
        "Unexpected limits",
    )
    tickets = goal["tickets"]
    require(type(tickets) is list and len(tickets) == len(GRAPH), "Expected five tickets")
    for ticket, (key, dependencies) in zip(tickets, GRAPH.items()):
        fields(ticket, "id title instructions depends_on mandate checks")
        require(ticket["id"] == key and ticket["depends_on"] == dependencies, "Unexpected graph")
        label(ticket["title"])
        path = file_for(name, key)
        require(ticket["mandate"] == {"write": [path]}, "Unexpected file access")
        checks = ticket["checks"]
        require(type(checks) is list and len(checks) == 1, "Expected one check per ticket")
        fields(checks[0], "name run")
        target = checks[0]["name"]
        record_text(target)
        require(checks[0]["run"] == f"grep -Fx '{target}' {path}", "Unexpected check command")
        lines = ticket["instructions"].split("\n")
        steps = ["read " + file_for(name, dep) for dep in dependencies]
        require(len(steps) + 2 <= len(lines) <= len(steps) + 3, "Unexpected number of instructions")
        delay = lines[len(steps)]
        require(re.fullmatch(r"sleep [1-9][0-9]{0,2}", delay), "Expected a bounded delay")
        steps.append(delay)
        retry = ""
        if key == "check":
            draft = lines[len(steps)].removeprefix(f"write {path} ")
            record_text(draft)
            require(draft != target, "First draft must fail")
            steps.append(f"write {path} {draft}")
            retry = "[again] "
        steps.append(f"{retry}write {path} {target}")
        if key == "permission":
            steps.append(f"ask wc -l {path}")
        require(lines == steps, "Unexpected fake instructions")


def read_cases(stream):
    raw = stream.read(1_048_577)
    require(len(raw) <= 1_048_576, "Input too large")
    cases = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    require(type(cases) is list and len(cases) == 2 * len(CASES), "Expected 12 exercises")
    for case in cases:
        validate(case)
    require(len({(c["id"], c["lang"]) for c in cases}) == len(cases), "Duplicate exercise")
    return cases


def environment(root):
    # Neither Git nor the CLI should see the caller's settings, agent sockets,
    # login session, cloud credentials or environment-based Git overrides.
    for name in ("home", "tmp", "project"):
        (root / name).mkdir()
    return {
        "HOME": str(root / "home"),
        "TMPDIR": str(root / "tmp"),
        "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
        "LC_ALL": "C",
        "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_TERMINAL_PROMPT": "0",
        "GIT_AUTHOR_NAME": "Exercise",
        "GIT_AUTHOR_EMAIL": "exercise@example.invalid",
        "GIT_COMMITTER_NAME": "Exercise",
        "GIT_COMMITTER_EMAIL": "exercise@example.invalid",
    }


def journal_state(events, case, actions):
    """Reconstruct the decisions and merges in their actual order, independent of the UI."""
    stages = dict.fromkeys(GRAPH, "waiting")
    passed = set()
    decisions = []
    failed = False
    call = None
    for event in events:
        kind = event["type"]
        ticket = event.get("step", {}).get("ticket")
        outcome = event.get("outcome", {})
        if kind in ("opened", "created", "mode"):
            continue
        if kind == "turn_started":
            require(stages[ticket] == "waiting", "Ticket started twice or before a decision")
            require(all(stages[dep] == "integrated" for dep in GRAPH[ticket]), "Dependency bypassed")
            stages[ticket] = "working"
        elif kind == "turn_ended":
            require(stages[ticket] == "working" and event["session_usd"] == 0, "Invalid fake turn")
            if outcome["is"] == "asked":
                require(ticket == "permission" and call is None, "Unexpected permission request")
                call = outcome["ask"]["call"]
                stages[ticket] = "asking"
            else:
                require(outcome["is"] == "claimed", "Agent did not return work")
                stages[ticket] = "claimed"
        elif kind == "answered":
            require(
                event["ticket"] == "permission"
                and stages["permission"] == "asking"
                and type(event["allowed"]) is bool
                and call
                and event["call"] == call,
                "Decision does not match its question",
            )
            decisions.append("allow" if event["allowed"] else "deny")
            stages["permission"] = "waiting"
        elif kind == "retried":
            require(event["tickets"] == ["check"] and stages["check"] == "parked", "Unexpected retry")
            decisions.append("retry")
            stages["check"] = "waiting"
        elif kind == "checked":
            evidence = event["evidence"]
            require(
                stages[ticket] == "claimed" and evidence["files"] == [file_for(case, ticket)],
                "Checked a different file",
            )
            good = outcome["is"] == "passed"
            require(
                len(evidence["checks"]) == 1 and evidence["checks"][0]["passed"] is good,
                "Check evidence disagrees",
            )
            if good:
                passed.add(ticket)
            else:
                failure = outcome["failure"]
                require(
                    ticket == "check"
                    and not failed
                    and failure["cause"] == "checks_failed"
                    and failure["gave_up"],
                    "Unexpected failure",
                )
                failed = True
                stages[ticket] = "parked"
        elif kind == "merged":
            require(
                stages[ticket] == "claimed" and ticket in passed and outcome["is"] == "integrated",
                "Integrated without passing a check",
            )
            stages[ticket] = "integrated"
        else:
            raise ValueError("Unexpected journal event")
    require(call and failed and decisions == list(actions), "Missing failure or incorrect decision path")
    return stages


def snapshot(view, root, case, actions, run, initial):
    journals = list((root / "home").glob(".aixlarity/workspaces/*/goals/*/journal.jsonl"))
    require(len(journals) == 1 and journals[0].parent.name == view["id"], "Expected one local goal")
    events = [json.loads(line)["event"] for line in journals[0].read_bytes().splitlines()]
    stages = journal_state(events, case["id"], actions)
    approved_or_denied = "allow" in actions or "deny" in actions
    retried = "retry" in actions
    expected = {
        "source": "integrated",
        "permission": "integrated" if approved_or_denied else "asking",
        "check": "integrated" if retried else "parked",
        "join": "integrated" if approved_or_denied else "waiting",
        "finish": "integrated" if approved_or_denied and retried else "waiting",
    }
    require(stages == expected, "Wrong ticket states for these decisions")

    # Cross-check the event stream against the public goal view and actual Git trees.
    completed = {file_for(case["id"], key) for key, stage in stages.items() if stage == "integrated"}
    needs = {
        item["ticket"]: need["kind"]
        for need in view["needs"]
        for item in need.get("items", [])
        if need["kind"] in ("look", "approve")
    }
    kinds = {"asking": "approve", "parked": "look"}
    require(needs == {k: kinds[v] for k, v in stages.items() if v in kinds}, "Wrong decision cards")
    counts = view["counts"]
    require(
        counts["total"] == 5
        and counts["integrated"] == len(completed)
        and counts["blocked"] == len(needs)
        and counts["waiting"] == list(stages.values()).count("waiting"),
        "Goal counts disagree with its journal",
    )
    require(view["state"] == ("needs_you" if needs else "finished"), "Wrong goal state")
    require(not view["accepted"] and view["spent_usd"] == 0, "Unexpected acceptance or charge")

    hub = "--git-dir=" + str(journals[0].parent / "hub.git")
    files = run("git", hub, "ls-tree", "-r", "--name-only", "integration").splitlines()
    require(set(files) == completed | {"README.md"}, "Unexpected files in integrated result")
    require(run("git", hub, "show", "integration:README.md") == "Original\n", "Changed project seed")
    for ticket in case["goal"]["tickets"]:
        path = file_for(case["id"], ticket["id"])
        if path in completed:
            target = ticket["checks"][0]["name"]
            require(target + "\n" == run("git", hub, "show", "integration:" + path), "Wrong file content")
    require(
        run("git", "rev-parse", "HEAD") == initial
        and not run("git", "status", "--porcelain", "--ignored", "--untracked-files=all"),
        "Original project changed",
    )
    return stages, [event for event in events if event["type"] == "merged"]


def review_result(binary, run, case, view, stages, earlier, initial):
    # Each exercise ticket writes one new line to its own file. In a real
    # project many tickets may edit (or restore) the same file, so the UI
    # there must use the actual diff and cannot subtract ticket lists.
    files = {
        file_for(case["id"], ticket["id"]): ticket["checks"][0]["name"]
        for ticket in case["goal"]["tickets"] if stages[ticket["id"]] == "integrated"
    }
    goal, revision = view["id"], view["result_revision"]
    require(revision and revision not in earlier, "Expected a new result")
    counts = []
    for since, seen in [(None, {}), *earlier.items(), (revision, files)]:
        args = ["--since", since] if since else []
        result = json.loads(run(binary, "goal", "diff", goal, *args, "--json"))
        delta = {name: line for name, line in files.items() if name not in seen}
        require(result["goal"] == goal and result["revision"] == revision
                and result["since"] == since and result["integrated"] == len(delta),
                "Compared the wrong results")
        patch = result["diff"]
        additions = re.findall(r"^\+\+\+ b/(.+)\n@@ -0,0 \+1 @@\n\+(.+)$", patch, re.M)
        require(len(additions) == len(delta) == patch.count("diff --git ")
                and dict(additions) == delta and (delta or patch == ""),
                "Diff disagrees with the files in the exercise")
        if since == revision:
            continue
        counts.append(len(delta))
        if since:
            refused = json.loads(run(binary, "goal", "accept", goal, "--partial",
                                     "--revision", since, "--json", expected=1))
            require("result changed" in refused["error"], "Expected stale result rejection")
    current = json.loads(run(binary, "goal", "status", goal, "--json"))
    require(all(current[k] == view[k] for k in ("sequence", "result_revision", "accepted", "needs"))
            and run("git", "rev-parse", "HEAD") == initial
            and not run("git", "status", "--porcelain", "--ignored", "--untracked-files=all"),
            "Review or stale acceptance changed the original project or goal")
    earlier[revision] = files
    return counts


def team_report(binary, run, view, stages, case, earlier, merges):
    """Expose only integration order and fresh checks, never command output."""
    count = list(stages.values()).count("integrated")
    done = count == len(GRAPH)
    data = json.loads(run(binary, "goal", "explain", view["id"], "--require-checks", "--json",
                          expected=0 if done else 3))
    require(data["goal"] == view["id"] and data["sequence"] == view["sequence"]
            and data["result_revision"] == view["result_revision"]
            and data["complete"] is done and not data["accepted"], "Wrong report checkpoint")
    rows = {row["id"]: row for row in data["tickets"]}
    require(len(data["tickets"]) == len(rows) and rows.keys() == stages.keys(), "Wrong report tickets")
    order, reran = [None] * count, []
    for key, row in rows.items():
        stage = stages[key]
        integrated = stage == "integrated"
        checked = integrated or stage == "parked"
        author = row["author"]
        require(row["stage"] == stage and row["proven"] is integrated and row["depends_on"] == GRAPH[key]
                and not row["review"] and not row["reviewer"], "Wrong evidence or unexpected review")
        if stage == "waiting":
            require(not author, "Unstarted ticket credited")
        else:
            require(author and author["by"]["executor"] == "fake", "Unexpected ticket author")
        require(bool(row["claim"]) == checked, "Unexpected claim")
        require(row["history"]["failures"] == int(key == "check") and
                row["history"]["asked"] == int(key == "permission"), "Missing ticket history")
        require(row["files"] == ([file_for(case, key)] if checked else []), "Wrong report path")
        alone, merged = row["alone"], row["merged"]
        if checked:
            require(alone["expected"] == alone["executed"] == 1 and not alone["cached"]
                    and alone["passed"] is integrated and alone["failed"] == int(not integrated),
                    "Unexpected isolated check")
        else:
            require(not alone, "Unstarted check shown as finished")
        if not integrated:
            require(not row["order"] and not merged, "Unfinished ticket shown as integrated")
            continue
        position = row["order"]
        require(1 <= position <= count and order[position - 1] is None
                and all(rows[dep]["order"] < position for dep in GRAPH[key]), "Unexpected integration order")
        order[position - 1] = key
        require(merged["passed"] and not merged["failed"] and merged["expected"] == 1
                and merged["executed"] + merged["cached"] == 1, "Missing integration check")
        if merged["executed"]:
            reran.append(key)
    require(order == [event["step"]["ticket"] for event in merges], "Order disagrees with journal")
    for event in merges:
        checks = event["checks"]
        require(len(checks) == 1 and checks[0]["passed"]
                and checks[0].get("known", False) == (event["step"]["ticket"] not in reran),
                "Reused check disagrees with journal")
    # Each branch only appends integrations. Keep one compact record and
    # prove each earlier screen is its exact prefix before publishing it.
    if earlier:
        prefix = earlier["order"]
        require(order[:len(prefix)] == prefix and [k for k in reran if k in prefix] == earlier["reran"],
                "Report rewrote an earlier check")
    return {"order": order, "reran": reran}


def wait_paths(binary, run, view, stages):
    # A priority list alone cannot distinguish two waiters from two paths
    # to the same waiter. Check the exact detail from the packaged CLI.
    expected = {}
    if stages["permission"] == "asking":
        expected["permission"] = {"join": "permission", "finish": "join"}
    if stages["check"] == "parked":
        expected["check"] = {"finish": "check"}
    args = (binary, "goal", "waits", view["id"], "--json")
    totals = json.loads(run(*args))
    require(totals["sequence"] == view["sequence"] and totals["state"] == view["state"],
            "The wait report belongs to a different snapshot")
    require(totals["source_count"] == len(expected) == len(totals["sources"])
            and not totals["unresolved"] and not totals["overlaps"], "Unexpected wait sources")
    require(totals["waiting"] == list(stages.values()).count("waiting")
            and totals["shared"] == int(len(expected) == 2), "Unexpected shared wait count")
    paths = {}
    for source in totals["sources"]:
        name = source["ticket"]
        require(name in expected and name not in paths, "Unknown or repeated source")
        detail = json.loads(run(*args, "--source", name))
        require(detail["sequence"] == view["sequence"] and len(detail["sources"]) == 1,
                "Detail no longer belongs to the same snapshot")
        selected = detail["sources"][0]
        affected = selected.pop("affected")
        require(source == selected and source["waiting"] == len(affected) == len(expected[name])
                and source["direct"] == 1 and source["shared"] == totals["shared"],
                "Wrong direct or shared total")
        require(all(w["reason"] == "prerequisite"
                    and w["shared"] == (len(expected) == 2 and w["ticket"] == "finish")
                    for w in affected), "A ticket has the wrong wait reason")
        # Only IDs from the checked sample graph can enter a public recording.
        paths[name] = {w["ticket"]: w["via"] for w in affected}
    require(paths == expected, "Wrong wait path in the recorded exercise")
    return paths


def unread_report(binary, run, view, stages):
    # Record only fixed counters. Keep goal IDs, timestamps, commands and
    # the owner's machine out of the browser bundle. The goal is still local.
    goal = view["id"]
    before = json.loads(run(binary, "goal", "list", "--unread", "--json"))
    require(before["unreadable"] == [] and len(before["goals"]) == 1, "Unread goal missing")
    item = before["goals"][0]
    require(item["id"] == goal, "Unrelated goal in unread list")
    report = json.loads(run(binary, "goal", "recap", "--goal", goal, "--json"))
    require(report["after"] == 0 and report["through"] == view["sequence"], "Recap window mismatch")
    changes = {t["id"]: t for t in report["tickets"]}
    expected = {ticket for ticket, state in stages.items() if state != "waiting"}
    require(len(changes) == len(report["tickets"]) and set(changes) == expected, "Wrong recap tickets")
    for ticket, change in changes.items():
        require(change["integrated"] == (stages[ticket] == "integrated")
                and change["asked"] == int(ticket == "permission")
                and change["failures"] == int(ticket == "check") and change["interrupted"] == 0,
                "Unexpected ticket history")
    totals = item["unread"]
    require(totals == {"updated": len(changes), "problems": 1, "reviews": 0,
                       "recovered": int(changes["check"]["integrated"]),
                       "integrated": sum(int(t["integrated"]) for t in changes.values())},
            "Unread totals disagree with the ticket history")
    # Replay acknowledgment in the throwaway project and compare the original
    # sequence and *all* pending requests, including the permission call.
    ack = json.loads(run(binary, "goal", "recap", "--goal", goal, "--through",
                         str(view["sequence"]), "--mark-read", "--json"))
    require(ack == {"after": view["sequence"]}, "Acknowledged the wrong record")
    require(json.loads(run(binary, "goal", "list", "--unread", "--json")) ==
            {"goals": [], "unreadable": []}, "Already-read recap remained unread")
    current = json.loads(run(binary, "goal", "status", goal, "--json"))
    require(all(current[k] == view[k] for k in ("sequence", "state", "counts", "accepted", "needs")),
            "Marking as read changed a decision")
    return totals


# One completed project, one retry with a permission still pending and one
# project where an earlier permission decision did not fix a failed check.
RECAP_STEPS = {"shop": (("allow", "retry"), 2), "transit": (("retry", "allow"), 1),
               "notes": (("deny", "retry"), 1)}


def exercise(binary, case, actions):
    # The allowed goal types contain only strings, lists, objects and small integers.
    # Preserve insertion order to match JSON.stringify(goal) in docs/practice.mjs.
    payload = json.dumps(case["goal"], ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    with tempfile.TemporaryDirectory(prefix="aixlarity-try-") as tmp:
        root = Path(tmp).resolve()
        env = environment(root)
        project = root / "project"

        def run(*args, expected=0):
            result = subprocess.run(
                args,
                cwd=project,
                env=env,
                timeout=60,
                stdin=subprocess.DEVNULL,
                capture_output=True,
                check=False,
                encoding="utf-8",
            )
            # Do not copy raw CLI output, project paths or session IDs into a public report.
            require(
                result.returncode == expected,
                f"{'git' if args[0] == 'git' else args[1]} returned {result.returncode}, expected {expected}",
            )
            return result.stdout

        require(run(binary, "--version").strip() == f"aixlarity {VERSION}", "Unexpected helper version")
        run("git", "init", "-q")
        (project / "README.md").write_text("Original\n", encoding="utf-8")
        run("git", "add", "README.md")
        run("git", "commit", "-qm", "Original")
        initial = run("git", "rev-parse", "HEAD")
        run(binary, "trust", "set", "trusted", project)
        fixture = root / "goal.json"
        fixture.write_bytes(payload)
        states, waits, extras = [], [], {}
        earlier, results, report = {}, [], None
        for step in range(3):
            if step == 0:
                command = ("run", fixture)
            else:
                action = actions[step - 1]
                if action == "retry":
                    run(binary, "goal", "retry", "check")
                else:
                    run(binary, "goal", "approve" if action == "allow" else "deny", "permission")
                command = ("resume",)
            raw = run(binary, "goal", *command, "--yes", "--json", expected=0 if step == 2 else 3)
            view = json.loads(raw)
            stage, merges = snapshot(view, root, case, actions[:step], run, initial)
            states.append(stage)
            report = team_report(binary, run, view, stage, case["id"], report, merges)
            results.append(review_result(binary, run, case, view, states[-1], earlier, initial))
            waits.append(wait_paths(binary, run, view, states[-1]))
            if RECAP_STEPS.get(case["id"]) == (actions, step):
                extras["recap"] = {"step": step, "counts": unread_report(binary, run, view, states[-1])}
    return {
        **extras,
        "id": case["id"],
        "lang": case["lang"],
        "sha256": hashlib.sha256(payload).hexdigest(),
        "actions": list(actions),
        "states": states,
        "resultCounts": results,
        "teamReport": report,
        "waits": waits,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=PACKAGE, help="Trusted packaged CLI")
    parser.add_argument("--check", action="store_true", help="Repeat all paths and compare without writing")
    args = parser.parse_args()
    cases = read_cases(sys.stdin.buffer)
    binary = args.binary.resolve(strict=True)
    with ThreadPoolExecutor(max_workers=4) as workers:
        jobs = [workers.submit(exercise, binary, case, actions) for case in cases for actions in PATHS]
        runs = [job.result() for job in jobs]
    require(sum("recap" in r for r in runs) == 2 * len(RECAP_STEPS), "Missing bilingual recaps")
    evidence = {"version": VERSION, "runs": runs}
    if args.check:
        require(json.loads(OUTPUT.read_bytes()) == evidence, "Result differs from runs.json")
    else:
        # Replace the previous complete run only after every branch has passed.
        with tempfile.TemporaryDirectory(dir=HERE) as staging:
            report = Path(staging) / "runs.json"
            report.write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf-8")
            report.replace(OUTPUT)
    print(
        f"Aixlarity {VERSION}: {len(runs)} paths, {sum(len(r['states']) for r in runs)} snapshots, "
        f"{sum(len(row) - 1 for r in runs for row in r['resultCounts'])} earlier results "
        f"compared and rejected for application, {2 * len(RECAP_STEPS)} unread recaps verified, "
        f"{sum(len(r['states']) for r in runs)} team reports verified"
    )


if __name__ == "__main__":
    try:
        main()
    except (ValueError, TypeError, KeyError, AttributeError, OSError, subprocess.TimeoutExpired) as error:
        raise SystemExit(str(error) if type(error) is ValueError else type(error).__name__) from None
