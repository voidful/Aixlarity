"""Read a result while another local window lets the next agent finish.

Only scripted agents and a disposable Git repository are involved. The
comparison must handle a later edit to an existing file, a new file and a
file restored to its starting state. The user's files stay untouched.
"""
import argparse
import json
import shutil
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

from recap import DesktopTab, address, desktop, environment, expect, project, require, sync_playwright


def plan(zh):
    def ticket(key, name, script, files, check, depends=()):
        return dict(id=key, title=name, instructions=script, depends_on=list(depends),
                    mandate={"write": files}, checks=[{"name": "invoice", "run": check}])

    return dict(title="核對發票金額" if zh else "Check invoice totals", executor="fake", limits={"workers": 3},
                tickets=[
                    ticket("subtotal", "計算小計" if zh else "Calculate subtotal",
                           "write invoice/rules.txt Subtotal\nappend README.md Temporary",
                           ["invoice/rules.txt", "README.md"], "grep -Fx Subtotal invoice/rules.txt"),
                    ticket("customer", "核對買受人" if zh else "Verify the buyer",
                           "write invoice/customer.txt Buyer", ["invoice/customer.txt"],
                           "grep -Fx Buyer invoice/customer.txt"),
                    ticket("tax", "加計營業稅" if zh else "Include tax",
                           "ask wc -l invoice/rules.txt\nappend invoice/rules.txt Tax\n"
                           "write invoice/audit.txt Recorded\nwrite README.md Local sample",
                           ["invoice/rules.txt", "invoice/audit.txt", "README.md"],
                           "grep -Fx Tax invoice/rules.txt", ("subtotal",)),
                ])


class ReviewTab(DesktopTab):
    def __init__(self, *args, **kwargs):
        self.effects = []
        self.drop_diff = False
        super().__init__(*args, **kwargs)

    def route(self, route):
        target = urlsplit(route.request.url)
        if target.scheme == "http" and target.netloc == self.origin and target.path == "/api/call":
            body = route.request.post_data_json
            method = body["method"]
            if method == "goals/diff" and self.drop_diff:
                self.drop_diff = False
                return route.abort()
            if method in {"goals/accept", "goals/undo"}:
                self.effects.append((method, body["params"]))
                return route.continue_()
            if method in {"goals/diff", "goals/changed_text", "goals/instruction_issues"}:
                return route.continue_()
        return super().route(route)

    def key_to(self, selector):
        # The new comparison is above the file. Work back from Full file
        # without wrapping through the browser's own address bar. Then check
        # forward traversal too, before using the newly announced action.
        page = self.page
        for _ in range(12):
            page.keyboard.press("Shift+Tab")
            if page.locator(selector).evaluate("node => node === document.activeElement"):
                page.keyboard.press("Shift+Tab")
                page.keyboard.press("Tab")
                expect(page.locator(selector)).to_be_focused()
                page.keyboard.press("Enter")
                return
        raise AssertionError("The comparison was not reachable from the file")


def exercise(browser, binary, root, locale, width, shots):
    zh = locale == "zh-TW"
    env = {**environment(root), "AIXLARITY_LANG": locale, "CFFIXED_USER_HOME": str(root / "home")}
    folder, run, _ = project(root, "invoices", binary, env)
    run("git", "init", "-q", "--bare", str(root / "preview.git"))
    run("git", "remote", "add", "origin", "../preview.git")
    run(binary, "trust", "set", "trusted", folder)
    goal = plan(zh)
    spec = root / "plan.json"
    spec.write_text(json.dumps(goal, ensure_ascii=False), encoding="utf-8")
    initial = json.loads(run(binary, "goal", "run", spec, "--yes", "--json", allow_wait=True))
    goal_id = initial["id"]
    require(initial["counts"]["integrated"] == 2 and not initial["accepted"], "Expected a pending decision")

    def checked(stage):
        require(not review.receipts and not partner.receipts, "Preview acknowledged unrelated progress")
        require(not run("git", "status", "--porcelain"), "Preview changed the project")
        require(not run("git", "--git-dir=../preview.git", "for-each-ref"), "Preview published a branch")
        require(not review.effects and not partner.effects, "Unexpected mutation")
        require(p.evaluate("document.documentElement.scrollWidth <= innerWidth"), "Horizontal page overflow")
        if shots:
            shots.mkdir(exist_ok=True, parents=True)
            p.screenshot(path=shots / f"{locale}-{width}-{stage}.png")

    with desktop(binary, env, root) as service:
        review = ReviewTab(browser, address(service, folder, goal_id), locale, width, goal, touch=width < 600)
        partner = ReviewTab(browser, address(service, folder, goal_id), locale, 1100, goal)
        p = review.page
        try:
            review.progress(2)
            first = review.call("goals/diff", "[data-result=preview]")
            require(first["revision"] == initial["result_revision"], "Wrong preview")
            # A link to file checks shares the author row. Count real ticket
            # names and verify the link's revision boundary independently.
            authors = p.locator(".result .authors button:not([data-result])")
            history = p.locator(".result [data-result=evidence]")
            selected = p.locator(".result nav button").filter(has_text="invoice/rules.txt")
            p.locator(".result nav input").fill("rules")
            selected.click()
            expect(selected).to_have_attribute("aria-current", "true")
            expect(p.locator(".result-file")).to_have_text("invoice/rules.txt")
            expect(authors).to_have_text([goal["tickets"][0]["title"]])
            expect(history).to_be_visible()
            full_file = p.locator(".source-tabs button").last
            if width == 1280:
                p.locator(".source-tabs button").first.focus()
                p.keyboard.press("Tab")
                expect(full_file).to_be_focused()
                p.keyboard.press("Enter")
            else:
                full_file.click()
            expect(p.locator(".source")).to_contain_text("Subtotal")
            partner.page.locator(".decision.approve [data-key=y]").click()
            partner.progress(3)
            review.progress(3)
            if width == 1280:
                p.bring_to_front()
                expect(full_file).to_be_focused()
                expect(full_file).to_have_attribute("aria-disabled", "true")
            apply = p.locator("[data-result=apply]")
            send = p.locator("[data-result=send]")
            expect(apply).to_be_disabled()
            expect(send).to_be_disabled()
            expect(p.locator(".result nav input")).to_have_value("rules")
            expect(p.locator(".source")).not_to_contain_text("Tax")
            expect(p.locator(".source .at button")).to_have_count(0)
            expect(p.locator("[data-result=compare]")).to_be_visible()
            expect(history).to_have_count(0)
            checked("changed")
            latest = review.call("goals/diff", "[data-result=compare]", keyboard=width == 1280)
            if width == 1280:
                expect(p.locator(".result header h2")).to_be_focused()
            require(latest["revision"] != first["revision"], "Old preview returned")
            require(latest["recent"]["since"] == first["revision"], "Wrong starting point")
            require(latest["recent"]["authors"]["invoice/rules.txt"] == [2], "Wrong later author")
            require(latest["authors"]["invoice/rules.txt"] == [0, 2], "Missing author")
            expect(apply).to_be_disabled()
            expect(send).to_be_disabled()
            expect(p.locator("[data-result=recent]")).to_have_attribute("aria-pressed", "true")
            expect(p.locator(".result nav")).not_to_contain_text("customer.txt")
            p.locator(".result nav button").filter(has_text="README.md").click()
            expect(p.locator(".result-file")).to_have_text("README.md")
            expect(p.locator(".result .diff")).to_contain_text("Temporary")
            p.locator(".source-tabs button").last.click()
            expect(p.locator(".source")).to_contain_text("Local sample")
            selected.click()
            expect(authors).to_have_text([goal["tickets"][2]["title"]])
            expect(history).to_have_count(0)
            expect(p.locator(".result .diff")).to_contain_text("Tax")
            checked("recent")
            p.locator("[data-result=all]").click()
            expect(p.locator(".result nav")).not_to_contain_text("README.md")
            expect(p.locator(".result nav")).to_contain_text("customer.txt")
            selected.click()
            expect(authors).to_have_text([goal["tickets"][i]["title"] for i in (0, 2)])
            expect(history).to_be_visible()
            expect(apply).to_be_enabled()
            expect(send).to_be_enabled()
            checked("all")
            # Drop a response. It must never appear as a valid, empty result.
            p.locator(".result header > button").last.click()
            review.drop_diff = True
            p.locator(".decision.accept .buttons button.primary").first.click()
            expect(p.locator(".result-update[role=alert]")).to_be_visible()
            expect(apply).to_be_disabled()
            expect(send).to_be_disabled()
            expect(p.locator(".result .diff")).to_contain_text("Tax")
            expect(history).to_have_count(0)
            p.locator(".result-update button").click()
            expect(apply).to_be_enabled()
            expect(history).to_be_visible()
            checked("retry")
            apply.click()
            expect(p.locator(".decision.accept")).to_have_count(0)
            require(review.effects == [("goals/accept", {"goal": goal_id, "revision": latest["revision"]})],
                    "Applied a different version")
            require((folder / "invoice/rules.txt").read_text() == "Subtotal\nTax\n", "Incomplete result")
            p.locator("aside.side > div > .buttons button").first.click()
            expect(p.locator(".decision.accept")).to_be_visible()
            require(not run("git", "status", "--porcelain"), "Undo left a change")
            print(locale, width, "two windows, comparison, retry, versioned acceptance and undo passed", flush=True)
        finally:
            review.close()
            partner.close()


def large_result(browser, binary, root, locale, width, shots):
    """A small change in the middle of a long diff must remain readable."""
    env = {**environment(root), "AIXLARITY_LANG": locale, "CFFIXED_USER_HOME": str(root / "home")}
    folder, run, _ = project(root, "files", binary, env)
    (folder / "invoice").mkdir()
    for path, marker in (("a.txt", "First"), ("z.txt", "Final")):
        (folder / "invoice" / path).write_text((marker + "." * 108 + "\n") * 9000, encoding="utf-8")
    (folder / "invoice" / "b.bin").write_bytes(b"a\x00b")
    run("git", "add", "invoice")
    run("git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid", "commit", "-qm", "seed")
    run(binary, "trust", "set", "trusted", folder)
    goal = dict(title="核對帳單" if locale == "zh-TW" else "Check invoices", executor="fake", tickets=[dict(
        id="invoice", title="更新明細" if locale == "zh-TW" else "Update items",
        instructions="write invoice/a.txt A\nwrite invoice/b.bin B\nwrite invoice/c-帳單.txt Ready\nwrite invoice/z.txt Z",
        mandate={"write": ["invoice"]}, checks=[dict(name="invoice", run="grep -Fx Ready invoice/c-帳單.txt")])])
    spec = root / "large.json"
    spec.write_text(json.dumps(goal, ensure_ascii=False), encoding="utf-8")
    view = json.loads(run(binary, "goal", "run", spec, "--yes", "--json"))
    goal_id = view["id"]
    expanded = json.loads(run(binary, "goal", "ticket", "invoice", "--goal", goal_id, "--diff", "--json"))
    require(len(expanded["diff"].encode()) > 2_000_000, "Fixture too small")
    require(not any(row["truncated"] for row in expanded["file_index"]), "CLI lost part of the diff")
    with desktop(binary, env, root) as service:
        review = ReviewTab(browser, address(service, folder, goal_id), locale, width, goal, touch=width < 600)
        p = review.page
        try:
            review.progress(1)
            result = review.call("goals/diff", "[data-result=look]")
            require(result["truncated"] and len(result["diff"].encode()) <= 2_000_000, "Missing limit")
            require([entry["truncated"] for entry in result["file_index"]] == [True, False, False, True],
                    "Wrong files shortened")
            require([entry["removed"] for entry in result["file_index"]] == [9000, None, 0, 9000],
                    "Totals counted just the visible lines")
            files = p.locator(".result nav button")
            expect(files).to_have_count(4)
            expect(p.locator(".file-body .diff")).to_contain_text("First")
            expect(p.locator(".file-body .diff")).not_to_contain_text("Final")
            expect(p.locator(".file-body .preview-note")).to_be_visible()
            files.nth(1).click()
            expect(p.locator(".file-body")).to_contain_text("文字檔" if locale == "zh-TW" else "Not a text file")
            files.nth(3).click()
            expect(p.locator(".file-body .diff")).to_contain_text("Final")
            expect(p.locator(".file-body .diff")).not_to_contain_text("First")
            files.nth(2).click()
            expect(p.locator(".result-file")).to_have_text("invoice/c-帳單.txt")
            expect(p.locator(".file-body .diff")).to_contain_text("Ready")
            expect(p.locator(".file-body .preview-note")).to_have_count(0)
            require(p.evaluate("document.documentElement.scrollWidth <= innerWidth"), "Horizontal overflow")
            if shots:
                shots.mkdir(exist_ok=True, parents=True)
                p.screenshot(path=shots / f"{locale}-{width}-large.png")
            expect(p.locator(".file-body [data-result=evidence]")).to_be_visible()
            p.locator(".file-body .authors button:not([data-result])").click()
            expect(p.locator(".drawer .changed details")).to_have_count(4)
            expect(p.locator(".drawer .preview-note").first).to_contain_text("aixlarity goal ticket invoice")
            require(not run("git", "status", "--porcelain") and not review.effects, "Review changed project")
            require(not review.errors, str(review.errors))
            print(locale, width, "large files, literal paths, binary label, counts and ticket diff passed", flush=True)
        finally:
            review.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    engines = ("chromium", "firefox", "webkit")
    parser.add_argument("--browser", choices=(*engines, "all"), default="chromium")
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--all-sizes", action="store_true")
    parser.add_argument("--large", action="store_true", help="Also check previews over two megabytes")
    args = parser.parse_args()
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    exe = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    binary = args.binary.resolve(strict=True)
    sizes = [("zh-TW", 1280), ("en-US", 390)]
    if args.all_sizes:
        sizes.extend([("en-US", 1280), ("zh-TW", 390), ("en-US", 320), ("zh-TW", 320)])
    checks = [("compare", exercise, sizes)]
    if args.large:
        checks.append(("large", large_result, [("zh-TW", 1280), ("en-US", 320)]))
    with sync_playwright() as pw:
        for engine in engines if args.browser == "all" else (args.browser,):
            opts = {"executable_path": exe} if exe and engine == "chromium" else {}
            shots = args.screenshots
            if shots and args.browser == "all":
                shots = shots / engine
            with getattr(pw, engine).launch(**opts) as browser:
                for case, check, dimensions in checks:
                    for language, width in dimensions:
                        with tempfile.TemporaryDirectory(prefix=f"aix-{case}-") as directory:
                            check(browser, binary, Path(directory).resolve(), language, width, shots)
                        # Only this fixed line is kept in the local verification record.
                        print(engine, language, width, case, "PASS", flush=True)
