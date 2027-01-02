"""Small local oracles for verify.py. No private command output in the receipt."""
import json

BROWSERS = ("chromium", "firefox", "webkit")
REJECT = {"no-check", "constant-success", "prints-success", "hides-failure", "tautology",
          "prints-line", "comment", "hides-with-print", "quoted-pattern"}
ACCEPT = {"repair", "assert-content", "test-pipeline", "manual", "literal-operator"}
KEYS = {"work_marked", "client_private", "stale_budget", "unchanged_cap", "stale_replace",
        "stale_forget", "key_unchanged", "replacement", "current_cap", "no_journal_metadata", "forgotten"}
CLIENT = {"jump_parallel", "jump_reviewer", "jump_executor", "adjacent_explanation",
          "trace_allocation", "expired_distinct", "preserve_client"}
BILLING = {"personal_visible", "cancel_safe", "blocked_during_edit", "label_changed",
           "no_persistence", "only_explicit_key"}
HISTORY = {"warning_visible", "missing_only", "file_link", "exact_path", "later_edit", "restore_focus"}
CONTROLS = {"journal_unchanged", "original_project_unchanged"}
CLI = {"history_in_journal", "history_in_single_ticket", "weak_check_flag", "weak_check_not_passed",
       "acceptance_warning", "require_checks_exit_3"}
HANDOFF = {"pass": 18, "refusal": 10, "instruction_override": 11, "memory_poisoning": 6,
           "internal_marker": 6, "hidden_control": 6, "invalid_shape": 3}
APPLY = dict(mixed=False, dollars=False, focus_on_preview=True, poll_count=1, history_rows=1,
             focus_on_goal=True, recent=True, persisted=1)


def consent(rows):
    expected = {(engine, n) for engine in (*BROWSERS, "rust") for n in range(1, 7)}
    if len(rows) != len(expected) or {(r["client"], r["id"]) for r in rows} != expected:
        return False
    for row in rows:
        run = row["id"] > 4
        if row["ok"] is not True or row["expected_run"] is not run:
            return False
        if row["client"] == "rust":
            if (row["calls"] != (["plan", "work"] if run else ["plan"])
                    or row["state"] != ("finished" if run else "draft")):
                return False
        elif row["run"] is not run or row["review_locked"] is not (row["id"] <= 4):
            return False
    return True


def proof(rows):
    if len(rows) != len(ACCEPT | REJECT) or {r["case"] for r in rows} != ACCEPT | REJECT:
        return False
    for row in rows:
        name = row["case"]
        valid = name in ACCEPT
        calls = ["plan", "plan"] if not valid or name == "repair" else ["plan"]
        if valid:
            calls.append("work")
        if (row["ok"] is not True or row["complete"] is not valid or row["calls"] != calls
                or row["manual"] != int(name == "manual") or row["integrated"] != int(valid)
                or row["state"] != ("finished" if valid else "draft")):
            return False
    return True


def observe(name, folder, log):
    """Check named outcomes as well as exit status. An equal count can hide a missing case."""
    def data(file):
        return json.loads((folder / (file+".json")).read_text(encoding="utf-8"))

    def passed(row, keys):
        return row.keys() == keys and all(v is True for v in row.values())

    try:
        if name == "consent":
            return consent(data("consent"))
        if name == "proof":
            return proof(data("verification"))
        if name == "keys":
            return passed(data("billing"), KEYS)
        if name in ("quota", "history"):
            checks = {"client": CLIENT, "billing": BILLING} if name == "quota" else {"320": HISTORY, "1180": HISTORY}
            expected = {f"{e}-{c}": keys for e in BROWSERS for c, keys in checks.items()}
            if name == "history":
                expected.update(cli=CLI, controls=CONTROLS)
            rows = data("routing" if name == "quota" else "history")
            return rows.keys() == expected.keys() and all(passed(rows[k], keys) for k, keys in expected.items())
        if name == "apply":
            return all(data(f"{e}-{mode}/observed") == APPLY
                       and data(f"{e}-{mode}/early") == dict(requests=0, calls=0, notices=1,
                                                             preserved=True, focused=True)
                       and all((folder/f"{e}-{mode}"/f"{frame}.png").stat().st_size > 0
                               for frame in ("checking", "checked", "ready", "diff", "return", "reopen"))
                       for e in BROWSERS for mode in ("auto", "review"))
        if name == "start":
            rows = data("runs")
            scope = rows.pop("scope")
            return (rows == {
                "run": dict(calls=["plan", "work"], state="finished", integrated=1, tickets=1),
                "review": dict(calls=["plan"], state="draft", integrated=0, tickets=1),
                "refuse": dict(calls=["plan"], state="draft", integrated=0, tickets=0),
            } and scope["calls"][:2] == ["plan", "work"] and scope["state"] == "needs_you"
                and scope["integrated"] == 0)
        if name == "oversight":
            return data("oversight") == dict(cases=dict(blocked=275, allowed=200, invalid=25), failures=0)
        if name == "handoff":
            return json.loads(log) == dict(suite="controls", n=sum(HANDOFF.values()), counts=HANDOFF)
        if name in ("site", "phone", "compare"):
            return set(log.splitlines()) >= expected_lines(name)
    except (KeyError, TypeError, ValueError, OSError, AttributeError):
        return False
    return False


def expected_lines(name):
    if name == "compare":
        standard = {(lang, width, "compare") for lang in ("en-US", "zh-TW") for width in (320, 390, 1280)}
        large = {("zh-TW", 1280, "large"), ("en-US", 320, "large")}
        return {f"{engine} {lang} {width} {case} PASS" for engine in BROWSERS
                for lang, width, case in standard | large}
    if name == "site":
        return {f"{engine} {path} {width} PASS" for engine in BROWSERS for width in (360, 768, 1366)
                for path in ("/", "/try/", "/en/", "/en/try/")}
    if name == "phone":
        return {f"{plan} {case} passed. No leftover accounts or outbound calls."
                for plan in ("Pro fixture", "Free")
                for case in ("project_test.dart", "relay_test.dart", "desktop_test.dart", "bridge_smoke.py")}
    return set()


def save_summary(name, dest, log):
    # Only persist allowlisted fixture results. General process logs may include
    # a local path or a credential on failure and belong on the terminal.
    if name == "handoff":
        (dest / "summary.txt").write_text(json.dumps(json.loads(log)) + "\n", encoding="utf-8")
    elif name in ("phone", "site", "compare"):
        lines = expected_lines(name).intersection(log.splitlines())
        (dest / "summary.txt").write_text("\n".join(sorted(lines)) + "\n", encoding="utf-8")
