"""Exercise the report from a real file and compare its CLI and browser evidence.

A disposable Git project, deterministic executors and real checks. A second
ticket overwrites the first ticket's output. A third imports a legacy check
that exits successfully without inspecting anything. Never apply the result.
"""
import argparse
import json
import subprocess
import sys
import time
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.parse import quote, urlsplit

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "experiments/desktop"))
from automatic import App, workspace  # noqa: E402


def ticket(name, title, path, change, check, *prior):
    return dict(
        id=name, title=title, instructions=f"write {path} {change}",
        mandate={"write": [path]}, depends_on=list(prior),
        checks=[{"name": "Inspect outcome", "run": check}],
    )


def prepare(app, path):
    spec = dict(title="食譜列印版", executor="fake", tickets=[
        ticket("intro", "加入列印說明", path, "print", f"grep -qx print {path}"),
        ticket("layout", "補上雙面列印選項", path, "duplex", f"grep -qx duplex {path}", "intro"),
        ticket("audit", f"檢查 {path} 的範例", "example.md", "sample", "true", "layout"),
    ])
    goal = app.call("goals/create", json=json.dumps(spec))["goal"]
    goal_id = goal["id"]
    app.call("goals/command", goal=goal_id, command={"do": "mode", "mode": "running"})
    until = time.monotonic() + 75
    while time.monotonic() < until:
        goal = app.call("goals/view", goal=goal_id)["goal"]
        if goal["counts"]["integrated"] == 3 and not goal["running"]:
            assert not goal["accepted"]
            return goal
        time.sleep(.15)
    raise AssertionError(f"fixture did not integrate {goal['counts']}")


def read_checks(app, binary, env, goal, path):
    def explain(*flags):
        status = subprocess.run([binary, "goal", "explain", goal["id"], "--json", "--require-checks", *flags],
                                cwd=app.folder, env=env, capture_output=True, timeout=30, text=True)
        assert status.returncode in (0, 3), status.returncode
        assert all(hidden not in status.stdout for hidden in
                   (app.folder, "NEVER_SHARE_MARKER", "grep -qx", "write example.md"))
        return status.returncode, json.loads(status.stdout)

    code, report = explain()
    partial_code, partial = explain("--ticket", "intro")
    assert report["result_revision"] == goal["result_revision"] and not report["accepted"]
    assert partial_code == 0 and partial["complete"] and len(partial["tickets"]) == 1
    tickets = {row["id"]: row for row in report["tickets"]}
    assert tickets["intro"]["proven"] and tickets["layout"]["proven"]
    assert tickets["intro"]["merged"]["commit"] != tickets["layout"]["merged"]["commit"]
    latest = [{"file": path, "ticket": "layout", "order": 2}]
    weak = tickets["audit"]
    return {
        "history_in_journal": tickets["intro"].get("changed_again") == latest,
        "history_in_single_ticket": partial["tickets"][0].get("changed_again") == latest,
        "weak_check_flag": weak.get("check_gap") == "constant" and not weak["proven"],
        "weak_check_not_passed": all(not weak[stage]["passed"] and weak[stage]["failed"] == 0
                                     for stage in ["alone", "merged"]),
        "acceptance_warning": bool(goal.get("weak_checks")),
        "require_checks_exit_3": code == 3 and not report["complete"] and report["totals"]["missing"] == 1,
    }


def visit(browser, app, goal, path, out, locale, width):
    engine = browser.browser_type.name
    app.proc.stdin.write("link\n")
    app.proc.stdin.flush()
    # Native state notifications can arrive ahead of the requested link.
    while line := app.proc.stdout.readline():
        url = json.loads(line).get("link")
        if url:
            break
    else:
        raise AssertionError("desktop closed before providing a link")
    assert urlsplit(url).hostname == "127.0.0.1"
    page = browser.new_page(locale=locale, viewport={"width": width, "height": 760},
                            is_mobile=False, color_scheme="dark" if width > 600 else "light")
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))

    def guard(route):
        if not route.request.url.startswith(app.root + "/"):
            errors.append("external request")
            return route.abort()
        if route.request.url.endswith("/api/call"):
            method = route.request.post_data_json["method"]
            if method in {"goals/command", "goals/plan", "goals/accept", "goals/publish", "goals/recap_seen"}:
                errors.append(method)
                return route.abort()
        return route.continue_()

    page.route("**/*", guard)
    page.set_default_timeout(15_000)
    page.goto(url + "&project=" + quote(app.folder) + "&goal=" + goal["id"])
    result = page.locator("[data-result=look]")
    expect(result).to_be_visible()
    alert = page.locator(".decision.accept [data-weak-checks] button")
    dialog = page.locator("#team-report")
    proved = {"warning_visible": alert.is_visible(), "missing_only": False,
              "file_link": False, "exact_path": False, "later_edit": False, "restore_focus": False}
    if proved["warning_visible"]:
        alert.click()
        expect(dialog.locator("[data-group=missing]")).to_have_attribute("aria-pressed", "true")
        expect(dialog.locator(".report-list li")).to_have_count(1)
        expect(dialog.locator(".report-list li")).to_contain_text("audit")
        proved["missing_only"] = True
        page.keyboard.press("Escape")
        expect(dialog).to_have_count(0)
    result.click()
    page.locator(".result nav button").filter(has_text=path).first.click()
    expect(page.locator(".result-file")).to_have_text(path)
    expect(page.locator(".file-body")).to_contain_text("duplex")
    button = page.locator("[data-result=evidence]")
    if engine == "chromium":
        page.screenshot(path=out / f"result-{width}.png")
    if button.is_visible():
        proved["file_link"] = True
        button.focus()
        button.press("Enter")
        expect(dialog.locator(".report-list li")).to_have_count(2)
        expect(dialog.locator(".report-list li").first).to_contain_text("intro")
        expect(dialog.locator(".report-list li").last).to_contain_text("layout")
        proved["exact_path"] = True
        jump = dialog.locator("[data-later=layout]")
        expect(jump).to_contain_text(path)
        if engine == "chromium":
            page.screenshot(path=out / f"report-{width}.png")
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth + 1")
        assert dialog.evaluate("el => el.scrollWidth <= el.clientWidth + 1")
        jump.click()
        expect(dialog.locator(".report-detail h3")).to_have_text("補上雙面列印選項")
        expect(dialog.locator(".report-later")).to_have_count(0)
        proved["later_edit"] = True
        page.keyboard.press("Escape")
        expect(dialog).to_have_count(0)
        expect(button).to_be_focused()
        proved["restore_focus"] = True
    assert not errors, errors
    page.close()
    return proved


def test(root, args, out):
    binary = args.binary.resolve()
    folder, env = workspace(root, binary, 1)
    app = App(binary, folder, env)
    path = "print.md"
    try:
        goal = prepare(app, path)
        journal, = root.rglob("journal.jsonl")
        before = journal.read_bytes()
        seen = {"cli": read_checks(app, binary, env, goal, path)}
        print(seen, flush=True)
        with sync_playwright() as pw:
            for engine in args.engines:
                browser = getattr(pw, engine).launch()
                try:
                    for locale, width in [("zh-TW", 1180), ("en-US", 320)]:
                        name = f"{engine}-{width}"
                        seen[name] = visit(browser, app, goal, path, out, locale, width)
                        print(name, seen[name], flush=True)
                finally:
                    browser.close()
        assert journal.read_bytes() == before, "reading the report wrote to the journal"
        assert (folder / "README.md").read_text() == "Sample project\n"
        assert not any((folder / change).exists() for change in [path, "example.md"])
        seen["controls"] = {"journal_unchanged": True, "original_project_unchanged": True}
        return seen
    finally:
        app.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--engines", nargs="+", default=["chromium", "webkit", "firefox"])
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory() as folder:
        checks = test(Path(folder).resolve(), args, args.out)
    (args.out / "history.json").write_text(json.dumps(checks, indent=2) + "\n")
    raise SystemExit(0 if all(all(row.values()) for row in checks.values()) else 1)
