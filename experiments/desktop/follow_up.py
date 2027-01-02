"""From a personal check to a held correction, in a disposable Git project.

The two owner windows and CLI use the same goal. Only a deliberate release
may dispatch the correction. All executors and commands are local fixtures.
"""
import argparse
import json
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

from overview import Visit
from panel import address, expect, project, require, sync_playwright
from recap import desktop, environment


class Owner(Visit):
    def __init__(self, ctx, link, locale):
        self.submissions = []
        self.assessments = []
        self.release = None
        super().__init__(ctx, link, locale)

    def route(self, route):
        request = route.request
        url = urlsplit(request.url)
        if url.scheme == "http" and url.netloc == self.origin and url.path == "/api/call":
            body = request.post_data_json
            if body["method"] in {"goals/deliveries", "goals/instruction_issues", "goals/diff",
                                  "goals/dossier", "goals/specs", "goals/ticket_diff"}:
                return route.continue_()
            if body["method"] == "goals/check_instruction" and body["params"]["check"]["verdict"] == "resolved":
                self.assessments.append(body["params"])
                return route.continue_()
            if body["method"] == "goals/command":
                command = body["params"]["command"]
                if command["do"] == "follow_up":
                    self.submissions.append(command)
                    return route.continue_()
                if self.release and command == {"do": "hold", "tickets": [self.release], "on": False}:
                    self.release = None
                    return route.continue_()
        return super().route(route)


def run(root, binary, browser, locale, width, screenshots):
    env = environment(root)
    folder, cli, _ = project(root, "Order totals", binary, env)
    cli(binary, "trust", "set", "trusted", folder)
    zh = locale == "zh-TW"
    note_text = "保留每筆退款的負號。" if zh else "Keep the minus sign on each refund."
    title = "修正退款金額" if zh else "Correct the refund amount"
    plan = {"title": "每月對帳" if zh else "Monthly reconciliation", "executor": "fake", "tickets": [
        {"id": "gate", "title": "讀取筆數" if zh else "Count rows",
         "instructions": "ask wc -l source.txt\nwrite rows.txt 1",
         "mandate": {"write": ["rows.txt"]}, "checks": [{"name": "rows", "run": "grep 1 rows.txt"}]},
        {"id": "refund", "title": "匯出退款明細" if zh else "Export refunds", "depends_on": ["gate"],
         "instructions": "write refund.txt 125\nclaim Original report",
         "mandate": {"write": ["refund.txt"]}, "checks": [{"name": "exists", "run": "test -s refund.txt"}]},
    ]}
    source = root / "example.json"
    source.write_text(json.dumps(plan), encoding="utf-8")
    goal = json.loads(cli(binary, "goal", "run", source, "--yes", "--json", allow_wait=True))["id"]
    args = ("--goal", goal)
    cli(binary, "goal", "tell", note_text, "refund", *args)
    cli(binary, "goal", "deny", "gate", *args)
    result = json.loads(cli(binary, "goal", "resume", goal, "--yes", "--json"))
    require(result["counts"]["integrated"] == 2, "Original work did not integrate")

    def delivery():
        report = json.loads(cli(binary, "goal", "deliveries", "--json", *args))
        row, = report["recipients"]
        require(row["ticket"] == "refund" and report["text"] == note_text, "Wrong recipient")
        return report, row["work"]

    report, work = delivery()
    binding = (*args, "--commit", work["commit"], "--note", str(report["selected"]))

    def assess(verdict, previous):
        cli(binary, "goal", "check-instruction", "refund", verdict, "--previous", str(previous), *binding)

    def status():
        return json.loads(cli(binary, "goal", "status", goal, "--json"))

    def ticket(key):
        return json.loads(cli(binary, "goal", "ticket", key, "--json", *args))

    assess("needs-changes", 0)
    other_hold = width == 320
    if other_hold:
        spare = {"id": "spare", "title": "Wait", "instructions": "write spare.txt later",
                 "mandate": {"write": ["spare.txt"]}, "checks": [{"name": "exists", "run": "test -s spare.txt"}]}
        source.write_text(json.dumps({"add": [spare]}), encoding="utf-8")
        cli(binary, "goal", "edit", source, *args)
        cli(binary, "goal", "hold", "spare", *args)
    sequence = status()["sequence"]
    assign = "write refund.txt -125"
    proof = "grep -Fx -- -125 refund.txt"

    def draft(tab):
        page = tab.page
        page.locator("#deliveries-open").click()
        page.locator("#deliveries [data-follow-up=refund]").click()
        form = page.locator("form.drawer.form")
        expect(form).to_be_visible()
        expect(form.locator(".follow-up-source")).to_contain_text(note_text)
        expect(form.locator(".chips li")).to_have_count(1)
        expect(form.locator(".chips button")).to_have_count(0)
        for field in ("instructions", "write", "network"):
            expect(form.locator(f"[name={field}]")).to_have_value("")
        expect(form.locator(".check input.mono")).to_have_value("")
        form.locator("[name=title]").fill(title)
        form.locator("[name=instructions]").fill(assign)
        form.locator("[name=write]").fill("refund.txt")
        form.locator(".check input.mono").fill(proof)
        require(form.evaluate("""e => [e, e.querySelector('.fields'), e.querySelector('footer')]
            .every(n => n.scrollWidth <= n.clientWidth + 1)"""), "Correction form overflowed")
        return form

    with desktop(binary, env, root) as service:
        link = address(service, folder, goal)
        opts = dict(locale=locale, viewport={"width": width, "height": 820},
                    reduced_motion="reduce", service_workers="block")
        with browser.new_context(**opts) as first, browser.new_context(**opts) as second:
            owner = Owner(first, link, locale)
            # The desktop issues a single-use link for every new window.
            other = Owner(second, address(service, folder, goal), locale)
            p = owner.page
            first_form = draft(owner)
            require(not owner.submissions and sequence == status()["sequence"], "Draft dispatched work")
            assess("clear", 1)
            first_form.locator("[name=save]").click()
            expect(first_form.get_by_role("alert")).to_be_visible()
            expect(first_form.locator("[name=instructions]")).to_have_value(assign)
            require(sequence == status()["sequence"], "A stale draft reached the journal")
            first_form.locator("footer button[type=button]").click()
            assess("needs-changes", 2)
            correction = delivery()[1]["follow_up"]["id"]
            first_form = draft(owner)
            second_form = draft(other)
            if screenshots:
                screenshots.mkdir(parents=True, exist_ok=True)
                first_form.locator(".fields").evaluate("e=>e.scrollTop=0")
                first_form.screenshot(path=screenshots / f"{locale}-{width}-follow-up.png")
            first_form.locator("[name=save]").click()
            expect(first_form).to_have_count(0)
            expect(p.locator(".decision.held")).to_be_visible()
            second_form.locator("[name=save]").click()
            expect(second_form.get_by_role("alert")).to_be_visible()
            require(len(owner.submissions) == 2 and len(other.submissions) == 1, "Unexpected submissions")
            command = owner.submissions[-1]
            require(command["ticket"]["depends_on"] == ["refund"], "Wrong dependency")
            require(note_text not in json.dumps(command, ensure_ascii=False) and
                    "Original report" not in json.dumps(command), "Read-only text escaped into the assignment")
            held = ticket(correction)
            require(held["held"] and held["attempt"] == 0 and held["spent_usd"] == 0, "Started too early")
            require(held["follow_up_of"] == "refund", "Missing original ticket")
            require(not status()["running"] and status()["counts"]["total"] == 3 + int(other_hold),
                    "Unexpected runner or duplicate")
            require(delivery()[1]["assessment"]["verdict"] == "needs_changes", "Draft changed the assessment")
            require(delivery()[1]["follow_up"]["state"] == "held", "Missing link to held ticket")
            p.locator("#deliveries-open").click()
            view = p.locator("#deliveries [data-follow-up=refund]")
            expect(view).to_contain_text("查看修正任務" if zh else "View follow-up")
            view.click()
            owner.release = correction
            primary = p.locator(".decision.held button.primary")
            if other_hold:
                expect(primary).to_contain_text(correction)
            primary.click()
            if other_hold:
                expect(primary).to_have_text("繼續執行" if zh else "Let it go on", timeout=30000)
                require(ticket("spare")["held"] and ticket("spare")["attempt"] == 0, "Released an unrelated ticket")
                cli(binary, "goal", "drop", "spare", *args)
            expect(p.locator(".decision.accept")).to_be_visible(timeout=30000)
            require(owner.release is None and ticket(correction)["attempt"] == 1, "Wrong release")
            require(status()["counts"]["integrated"] == 3, "Correction did not integrate")
            expect(p.locator(".decision.accept .instruction-issues")).to_be_visible()
            unverified = delivery()[1]
            require(unverified["assessment"]["verdict"] == "needs_changes", "Automatic compliance claim")
            proof_id = unverified["follow_up"]["commit"]
            require(proof_id and proof_id != work["commit"] and unverified["follow_up"]["state"] == "integrated",
                    "Wrong correction commit")
            before = status()["sequence"]
            p.locator(".decision.accept .instruction-issues").click()
            dialog = p.locator("#deliveries")
            dialog.locator("[data-inspect-ticket=refund]").click()
            expect(dialog.locator(".instruction-diff")).to_have_count(2)
            patches = json.loads(cli(binary, "goal", "deliveries", "--note", str(report["selected"]),
                                     "--patch", "refund", "--json", *args))
            require(dialog.locator(".instruction-diff").all_text_contents() ==
                    [patches["diff"], patches["follow_up_diff"]], "Comparison differs from the CLI")
            require("+125" in patches["diff"] and "+-125" in patches["follow_up_diff"], "Wrong changed lines")
            require(dialog.evaluate("""e => [e, ...e.querySelectorAll('.recap-body,.instruction-diff,footer')]
                .every(n => n.scrollWidth <= n.clientWidth + 1)"""), "Correction comparison overflowed")
            require(dialog.locator(".changes section").evaluate_all("""([a,b]) => innerWidth >= 900
                ? a.getBoundingClientRect().right < b.getBoundingClientRect().left
                : a.getBoundingClientRect().bottom < b.getBoundingClientRect().top"""), "Changes overlap")
            expect(dialog.locator("[data-verdict=resolved]")).to_be_enabled()
            if screenshots:
                dialog.locator(".recap-body").evaluate("e=>e.scrollTop=0")
                dialog.screenshot(path=screenshots / f"{locale}-{width}-verify.png")
            require(not owner.assessments and not other.assessments, "Reading changed an assessment")
            dialog.locator("[data-verdict=resolved]").click()
            expect(dialog.locator("[data-delivery-filter=resolved] b")).to_have_text("1")
            expect(dialog.locator("[data-delivery-filter=needs_changes] b")).to_have_text("0")
            check = {"ticket": "refund", "note": report["selected"], "commit": work["commit"], "previous": 3,
                     "verdict": "resolved", "follow_up": {"id": correction, "commit": proof_id}}
            require(owner.assessments == [{"goal": goal, "check": check}], "Wrong proof sent by the owner")
            dialog.locator("[data-delivery-filter=resolved]").click()
            expect(dialog.locator("[data-follow-up=refund]")).to_be_visible()
            dialog.locator("header button.close").click()
            expect(p.locator(".decision.accept .instruction-issues")).to_have_count(0)
            saved = delivery()[1]
            require(saved["assessment"]["verdict"] == "resolved" and saved["assessment"]["revision"] == 4 and
                    saved["follow_up"]["original"] == unverified["assessment"], "Missing original assessment")
            require(status()["sequence"] == before, "Checking a correction caused an agent event")
            require(not cli("git", "status", "--porcelain"), "The original project changed")
            require(not owner.errors and not other.errors, str(owner.errors + other.errors))
            print(locale, width, "stale draft, duplicate, hold, release, both diffs and verification passed", flush=True)

    # A new assessment can request another change without reusing a previous
    # proof or assignment. Use the CLI alone, including the explicit release.
    if width != 320:
        return
    assess("needs-changes", 4)
    follow = delivery()[1]["follow_up"]
    new_id = follow["id"]
    require(new_id != correction and follow["state"] == "available", "Previous proof reused")
    update = {"id": new_id, "title": title, "instructions": "write refund.txt -125.00",
              "depends_on": ["refund"], "mandate": {"write": ["refund.txt"]},
              "checks": [{"name": "exact", "run": "grep -Fx -- -125.00 refund.txt"}]}
    source.write_text(json.dumps(update), encoding="utf-8")
    created = json.loads(cli(binary, "goal", "follow-up", "refund", source, "--previous", "5", *binding, "--json"))
    require(created == {"ticket": new_id, "queued": False} and ticket(new_id)["held"], "CLI skipped hold")
    cli(binary, "goal", "release", new_id, *args)
    cli(binary, "goal", "resume", goal, "--yes", "--json")
    changes = json.loads(cli(binary, "goal", "deliveries", "--note", str(report["selected"]),
                             "--patch", "refund", "--json", *args))
    follow = delivery()[1]["follow_up"]
    require(changes["diff"] == patches["diff"] and "+-125.00" in changes["follow_up_diff"], "Wrong CLI patch")
    require(follow["checks"] == follow["passed"] == 1 and follow["commit"] != proof_id, "Missing CLI proof")
    cli(binary, "goal", "check-instruction", "refund", "resolved" if zh else "needs-changes",
        "--previous", "5", "--follow-up", new_id,
        "--follow-up-commit", follow["commit"], *binding)
    checked = delivery()[1]
    require(checked["assessment"]["revision"] == 6, "Incorrect CLI revision")
    if zh:
        require(checked["assessment"]["verdict"] == "resolved" and
                checked["follow_up"]["commit"] == follow["commit"], "Incorrect CLI confirmation")
    else:
        require(checked["assessment"]["verdict"] == "needs_changes" and checked["follow_up"]["state"] == "available"
                and checked["follow_up"]["id"] != new_id and not status()["running"], "Incorrect CLI follow-up")
    require(not cli("git", "status", "--porcelain"), "The CLI modified the original project")
    print(locale, width, "CLI second follow-up and", checked["assessment"]["verdict"], "passed", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--all-sizes", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    cases = [("zh-TW", 390), ("en-US", 1280)]
    if args.all_sizes:
        cases += [("zh-TW", 1280), ("en-US", 390), ("zh-TW", 320), ("en-US", 320)]
    with sync_playwright() as pw, getattr(pw, args.browser).launch() as browser:
        for locale, width in cases:
            with tempfile.TemporaryDirectory(prefix="aix-follow-up-") as tmp:
                run(Path(tmp).resolve(), binary, browser, locale, width, args.screenshots)
