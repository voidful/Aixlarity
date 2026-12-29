"""Review an individual request in a large batch without expanding approval.

Use a disposable local repository with scripted agents. Every command from
the desktop must match the exact previously observed call or failure record.
"""
import argparse
import json
import shutil
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

from recap import DesktopTab, address, desktop, environment, expect, project, require, sync_playwright


class RequestTab(DesktopTab):
    def __init__(self, *args, **kwargs):
        self.allowed = []
        self.commands = []
        super().__init__(*args, **kwargs)

    def route(self, route):
        target = urlsplit(route.request.url)
        if target.scheme == "http" and target.netloc == self.origin and target.path == "/api/call":
            body = route.request.post_data_json
            if body["method"] == "goals/command":
                action = body["params"]["command"]
                self.commands.append(action)
                if not self.allowed or self.allowed.pop(0) != action:
                    self.errors.append("Unrequested command or different selection")
                    return route.abort()
                return route.continue_()
        return super().route(route)


def backlog(zh, count):
    rows = []
    # The last approval holds up work. Two requests on a different card
    # share a failed test. Rechecking produces the same failure a second time.
    for i in range(1, count + 4):
        path = f"reports/{i}"
        if i <= count:
            instructions = f"ask wc -l summary-{i}\nwrite {path} ok"
        else:
            instructions = f"write {path} " + ("wrong" if i <= count + 2 else "ok")
        rows.append({
            "id": f"report-{i}", "title": f"核對第 {i} 份報表" if zh else f"Review report {i}",
            "depends_on": [f"report-{count}"] if i == count + 3 else [],
            "mandate": {"write": [path]}, "instructions": instructions,
            "checks": [{"name": "report", "run": f"grep ok {path}"}],
        })
    return {"title": "核對分店營收" if zh else "Review store sales", "executor": "fake",
            "limits": {"workers": 4, "tries": 1}, "tickets": rows}


def seed(root, binary, locale, count):
    env = {**environment(root), "AIXLARITY_LANG": locale, "CFFIXED_USER_HOME": str(root / "home")}
    folder, run, _ = project(root, "reports", binary, env)
    run(binary, "trust", "set", "trusted", folder)
    goal = backlog(locale == "zh-TW", count)
    spec = root / "goal.json"
    spec.write_text(json.dumps(goal, ensure_ascii=False), encoding="utf-8")
    initial = json.loads(run(binary, "goal", "run", spec, "--yes", "--json", allow_wait=True))
    require(initial["counts"]["blocked"] == count + 2, "Expected pending requests")
    require(len(initial["needs"]) == 2, "Expected one approval and one failed-check group")
    return env, folder, run, goal, initial


def entry(view, key):
    return next(item for need in view["needs"] for item in need["items"] if item["ticket"] == key)


def exercise(root, binary, browser, locale, width, count, shots):
    env, folder, run, goal, view = seed(root, binary, locale, count)
    approved, failed = f"report-{count}", f"report-{count + 1}"
    approve = dict(do="answer", ticket=approved, call=entry(view, approved)["call"], allowed=True, note=None)
    recheck = dict(do="resolve_failures", failures=[dict(ticket=failed, seq=entry(view, failed)["failure_seq"])],
                   resolution=dict(action="recheck"))
    zh = locale == "zh-TW"

    def checked(page, group):
        return page.locator(f".decision.{group} .which:has(input:checked)").evaluate_all(
            "nodes => nodes.map(n => n.dataset.ticket)")

    def check_page(label):
        require(not owner.errors and not other.errors, f"Request failure in {label}")
        require(not owner.receipts and not other.receipts, "Looking at requests marked progress as read")
        require(p.evaluate("document.documentElement.scrollWidth <= innerWidth"), "Horizontal page overflow")
        if shots:
            shots.mkdir(exist_ok=True, parents=True)
            p.screenshot(path=shots / f"{locale}-{width}-{count}-{label}.png")

    with desktop(binary, env, root) as service:
        owner = RequestTab(browser, address(service, folder, view["id"]), locale, width, goal, touch=width < 600)
        other = RequestTab(browser, address(service, folder, view["id"]), locale, 1100, goal)
        p, q = owner.page, other.page
        try:
            for page in (p, q):
                expect(page.locator("#find-requests")).to_be_visible()
            expect(p.locator(".legend button:has(.asking) b")).to_have_text(f"{count + 2:,}")
            expect(p.locator(".needs-title h2 .number")).to_have_text("2 件" if zh else "2 decisions")
            selected = checked(p, "approve")
            require(len(selected) == 6 and approved not in selected, "Expected a folded target")
            p.locator("#find-requests").click()
            field = p.locator("#requests input")
            expect(field).to_be_focused()
            expect(p.locator("#requests li button").first).to_contain_text(approved)
            check_page("requests")
            field.fill("not-a-real-request")
            field.press("Enter")
            expect(p.locator("#requests li")).to_have_count(0)
            expect(field).to_be_focused()
            field.press("Escape")
            expect(field).to_have_value("")
            fullwidth = "".join(chr(ord(ch) + 0xFEE0) for ch in approved.upper())
            field.fill(fullwidth)
            field.press("Enter")
            expect(p.locator("#requests li button:focus")).to_have_count(1)
            p.keyboard.press("Enter")
            row = p.locator("[data-located]")
            expect(row).to_be_focused()
            expect(row.locator(".which")).to_have_attribute("data-ticket", approved)
            expect(p.locator(".decision.approve .which")).to_have_count(7)
            expect(row).to_contain_text(f"wc -l summary-{count}")
            require(checked(p, "approve") == selected, "Navigation changed approval scope")
            expect(p.locator(".approve [data-key=y]")).to_be_disabled()
            expect(p.locator(".approve [data-key=n]")).to_be_disabled()
            p.keyboard.press("y")
            p.keyboard.press("n")
            check_page("located")
            row.locator(".located-actions .link").click()
            expect(p.locator("#requests li button:focus")).to_have_count(1)
            expect(field).to_have_value(fullwidth)
            p.keyboard.press("Enter")
            p.locator(".approve .group-notice button").click()
            expect(p.locator(".approve [data-summary]")).to_be_focused()
            expect(p.locator(".approve [data-key=y]")).to_be_enabled()
            require(checked(p, "approve") == selected and not owner.commands, "Returning to group changed it")
            p.locator("input.filter").fill(approved)
            p.locator(".views .find-request").click()
            expect(row.locator(".which")).to_have_attribute("data-ticket", approved)
            only = row.locator(".located-actions button").first
            only.click()
            expect(row.locator(".view-selection")).to_be_focused()
            require(checked(p, "approve") == [approved], "Could not isolate the approval")
            require(len(checked(p, "look")) == 2, "An unrelated group changed")
            row.locator(".view-selection").click()
            summary = p.locator(".approve [data-summary]")
            expect(summary).to_be_focused()
            expect(summary).to_contain_text(approved)
            p.keyboard.press("y")
            require(not owner.commands and not other.commands, "Navigation issued a command")
            check_page("selected")

            owner.allowed.append(approve)
            p.locator(".decision.approve [data-key=y]").click()
            owner.progress(2)
            other.progress(2)
            require(owner.commands == [approve], "Approval did not match the intended request")
            # Leave the second window on the old request. It must become
            # unavailable even if the new failure has identical wording.
            q.locator("#find-requests").click()
            q.locator("#requests input").fill(failed)
            old = q.locator("#requests li button")
            expect(old).to_have_count(1)
            expect(old).to_be_enabled()
            p.locator("input.filter").fill(failed)
            p.locator(".views .find-request").click()
            expect(row.locator(".which")).to_have_attribute("data-ticket", failed)
            expect(p.locator(".look form button:enabled")).to_have_count(0)
            row.locator(".located-actions button").first.click()
            expect(row.locator(".view-selection")).to_be_focused()
            require(checked(p, "look") == [failed], "Wrong failure selected")
            owner.allowed.append(recheck)
            p.locator(".look form").get_by_role("button", name="重新檢查" if zh else "Check again", exact=True).click()
            expect(old).to_be_disabled(timeout=20000)
            # The second window may have observed the check in progress,
            # before the matching failure returned. Do not refresh mid-check.
            expect(q.locator(".decision.look .which")).to_have_count(2, timeout=30000)
            expect(p.locator(".decision.look .which")).to_have_count(2, timeout=30000)
            expect(p.locator(".decision.look .which input:checked")).to_have_count(0)
            require(owner.commands == [approve, recheck] and not other.commands, "Unexpected operation")
            q.locator("#requests .recap-body p[role=status] button").click()
            expect(old).to_be_enabled()
            old.click()
            expect(q.locator("[data-located]")).to_be_focused()
            require(not other.commands, "Refreshing a changed request ran a command")
            latest = json.loads(run(binary, "goal", "status", view["id"], "--json", allow_wait=True))
            require(entry(latest, failed)["failure_seq"] != entry(view, failed)["failure_seq"],
                    "A newer failure reused an earlier identity")
            require(latest["counts"]["integrated"] == 2 and not latest["accepted"], "Unexpected integration")
            require(not run("git", "status", "--porcelain").strip(), "Original worktree changed")
            check_page("changed")
            print(locale, width, count + 2, "requests, exact approval, isolated recheck, stale window passed", flush=True)
        finally:
            owner.close()
            other.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--browser", choices=["chromium", "firefox", "webkit"], default="chromium")
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--all-sizes", action="store_true")
    parser.add_argument("--large", action="store_true")
    args = parser.parse_args()
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    exe = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    opts = {"executable_path": exe} if exe and args.browser == "chromium" else {}
    with sync_playwright() as pw, getattr(pw, args.browser).launch(**opts) as browser:
        cases = [("zh-TW", 1280, 18), ("en-US", 320, 18)]
        if args.all_sizes:
            cases.extend([("en-US", 1280, 18), ("zh-TW", 320, 18), ("en-US", 390, 18), ("zh-TW", 390, 18)])
        if args.large:
            cases.append(("zh-TW", 1280, 98))
        for language, width, count in cases:
            with tempfile.TemporaryDirectory(prefix="aix-requests-") as directory:
                exercise(Path(directory).resolve(), args.binary.resolve(strict=True), browser, language, width, count, args.screenshots)
