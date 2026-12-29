"""Read one real journal from two desktop tabs and the CLI. No external calls.

Use the shop exercise with two human decisions, a failed check, a repair
and a final integration. Both tabs talk to a local Rust runtime. Agent
execution is scripted and fixture commands are validated before use.
"""
import argparse
import json
import shutil
import subprocess
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

from recap import DesktopTab, address, desktop, environment, expect, fixtures, project, require, sync_playwright


class Reader(DesktopTab):
    def route(self, route):
        target = urlsplit(route.request.url)
        if target.scheme == "http" and target.netloc == self.origin and target.path == "/api/call":
            method = route.request.post_data_json["method"]
            if method == "goals/explain":
                return route.continue_()
            if method in {"goals/command", "goals/recap_seen", "goals/accept"}:
                self.errors.append("A read-only report tried to change the goal")
                return route.abort()
        return super().route(route)


def exercise(root, binary, browser, goal, locale, width, shots):
    env = {**environment(root), "AIXLARITY_LANG": locale, "CFFIXED_USER_HOME": str(root / "home")}
    folder, run, _ = project(root, "Practice", binary, env)
    run(binary, "trust", "set", "trusted", folder)
    spec = root / "goal.json"
    spec.write_text(json.dumps(goal, ensure_ascii=False), encoding="utf-8")
    initial = json.loads(run(binary, "goal", "run", spec, "--yes", "--json", allow_wait=True))
    require(initial["counts"]["integrated"] == 1 and len(initial["needs"]) == 2, "Wrong exercise state")
    goal_id = initial["id"]
    zh = locale == "zh-TW"
    journal, = root.rglob("journal.jsonl")

    def report(expected, *extra):
        before = journal.read_bytes()
        status = subprocess.run([binary, "goal", "explain", goal_id, "--require-checks", "--json", *extra],
                                env=env, cwd=folder, timeout=30, text=True, capture_output=True)
        require(status.returncode == expected, f"Expected exit {expected}, got {status.returncode}")
        require(journal.read_bytes() == before, "Reading the report changed the journal")
        parsed = json.loads(status.stdout)
        require(parsed["sequence"] == initial["sequence"] or expected == 0, "Wrong journal version")
        require(parsed["complete"] == (expected == 0), "Evidence gate disagrees with exit status")
        for marker in ("grep -Fx", "wc -l", "sleep 600", "instructions", "output", "workspace", str(root)):
            require(marker not in status.stdout, "Raw input or output leaked into the explanation")
        return parsed

    before = report(3)
    one = report(0, "--ticket", "source")
    require(one["totals"]["tickets"] == 1 and one["tickets"][0]["files"] == ["demo/shop/source.txt"],
            "Source evidence missing")
    require(before["totals"]["integrated"] == 1 and not before["accepted"], "Overstated progress")
    text = run(binary, "goal", "explain", goal_id)
    require(("協作說明" if zh else "Team report") in text, "Wrong terminal locale")
    require("demo/shop/source.txt" in text, "No file link")

    with desktop(binary, env, root) as service:
        second = DesktopTab(browser, address(service, folder, goal_id), locale, 1170, goal)
        reader = Reader(browser, address(service, folder, goal_id), locale, width, goal, touch=width < 600)
        p = reader.page
        box = p.locator("#team-report")

        def capture(label):
            require(not reader.errors and not second.errors, f"Browser failure in {label}")
            require(box.evaluate("""node => {
              const visible = [node, ...node.querySelectorAll('.report-list,.report-detail,.report-overview,.report-grid')];
              return visible.every(el => !el.clientWidth || el.scrollWidth <= el.clientWidth + 1) &&
                node.getBoundingClientRect().bottom <= innerHeight + 1 && node.getBoundingClientRect().left >= -1;
            }"""), "Clipped report")
            if shots:
                shots.mkdir(exist_ok=True, parents=True)
                p.screenshot(path=shots / f"{locale}-{width}-{label}.png")

        def select(ticket):
            box.locator(f'button[data-ticket="{ticket}"]').click()
            expect(box.locator("h3")).to_be_focused()

        try:
            second.progress(1)
            p.locator('.views button[data-view="team"]').click()
            shown = reader.call("goals/explain", "#explain-team")
            require(shown == before, "Desktop and CLI disagree")
            expect(box).to_have_attribute("data-sequence", str(before["sequence"]))
            capture("index")
            field = box.get_by_role("searchbox")
            field.fill("ＤＥＭＯ／ＳＨＯＰ／ＳＯＵＲＣＥ．ＴＸＴ")
            field.press("Enter")
            expect(box.locator('[data-ticket="source"]')).to_be_focused()
            p.keyboard.press("Enter")
            expect(box.locator("h3")).to_have_text(goal["tickets"][0]["title"])
            expect(box.locator(".report-files button")).to_have_text("demo/shop/source.txt")
            capture("file")
            box.locator('[data-link="check"]').click()
            expect(box.locator("h3")).to_have_text(goal["tickets"][2]["title"])
            capture("issue")
            box.locator(".report-nav button").last.click()
            expect(box.locator("h3")).to_have_text(goal["tickets"][0]["title"])
            box.locator(".report-files button").click()
            expect(field).to_have_value("demo/shop/source.txt")
            expect(field).to_have_accessible_name("完整檔案路徑" if locale == "zh-TW" else "Exact file path")
            field.focus()
            field.press("Escape")
            expect(field).to_have_value("")
            expect(box).to_be_visible()
            select("permission")
            second.advance("retry", 2)
            expect(box.locator("footer button")).to_be_visible()
            expect(box).to_have_attribute("data-sequence", str(before["sequence"]))
            second.advance("deny", 5)
            end = report(0)
            require(end["totals"]["integrated"] == 5 and not end["accepted"], "Integration is not acceptance")
            require(end["totals"]["executed"] + end["totals"]["cached"] == 10, "Checks counted more than once")
            repaired = next(t for t in end["tickets"] if t["id"] == "check")
            issue = repaired["last_failure"]
            require(repaired["history"]["failures"] == 1 and issue["checkpoint"] == "isolation"
                    and issue["cause"] == "checks_failed" and issue["seq"] < repaired["author"]["seq"],
                    "Lost earlier failure or counted it as current")
            updated = reader.call("goals/explain", "#team-report footer button")
            require(updated == end, "Updated evidence disagrees")
            expect(box.locator("h3")).to_have_text(goal["tickets"][1]["title"])
            if width <= 740:
                box.locator(".report-return").click()
            box.locator('[data-group="recovered"]').click()
            expect(box.locator("button[data-ticket]")).to_have_count(1)
            select("check")
            expect(box.locator(".report-setback")).to_contain_text(f'#{issue["seq"]}')
            expect(box.locator(".decision-needed")).to_have_count(0)
            capture("repair")
            box.locator(".report-ticket").click()
            expect(box).to_have_count(0)
            expect(p.locator(".drawer h2")).to_have_text(goal["tickets"][2]["title"])
            reader.call("goals/explain", "#explain-ticket")
            expect(box.locator("h3")).to_have_text(goal["tickets"][2]["title"])
            p.keyboard.press("Escape")
            expect(p.locator("#explain-ticket")).to_be_focused()
            require(not reader.receipts, "Reading the report acknowledged unseen activity")
            require(not run("git", "status", "--porcelain").strip(), "Report modified the original project")
            print(locale, width, "CLI gate, file search, dependency, recovery, refresh, drawer passed", flush=True)
            if shots:
                (shots / f"{locale}-{width}-report.txt").write_text(text)
                (shots / f"{locale}-{width}-report.json").write_text(json.dumps(end, ensure_ascii=False, indent=2))
        finally:
            reader.close()
            second.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/aixlarity"))
    parser.add_argument("--browser", choices=["chromium", "firefox", "webkit"], default="chromium")
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--all-sizes", action="store_true")
    args = parser.parse_args()
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    exe = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    opts = {"executable_path": exe} if exe and args.browser == "chromium" else {}
    cases = fixtures()
    with sync_playwright() as pw, getattr(pw, args.browser).launch(**opts) as browser:
        for locale, key in [("zh-TW", "zh-Hant"), ("en-US", "en")]:
            for width in ([1280, 320, 390, 768] if args.all_sizes else [1280, 320]):
                with tempfile.TemporaryDirectory(prefix="aix-explain-") as directory:
                    exercise(Path(directory).resolve(), args.binary.resolve(strict=True), browser,
                             cases["shop", key], locale, width, args.screenshots)
