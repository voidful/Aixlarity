"""Two owner windows, separate projects and an external CLI assessment.

Exercise the real cross-project cache. No approval, integration, or agent
command is allowed from these read-only checks of the owner's interface.
"""
import argparse
import json
import tempfile
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from overview import Visit, SWITCH, PANEL, POLL_TIMEOUT, snapshot
from panel import address, expect, project, require, sync_playwright
from recap import desktop, environment


class Reader(Visit):
    def route(self, route):
        request = route.request
        target = urlsplit(request.url)
        if target.scheme == "http" and target.netloc == self.origin and target.path == "/api/call":
            method = request.post_data_json["method"]
            if method in ("goals/instruction_issues", "goals/deliveries", "goals/diff"):
                return route.continue_()
        return super().route(route)


def run(root, binary, browser, locale, width, screenshots):
    zh = locale == "zh-TW"
    env = {**environment(root), "AIXLARITY_LANG": locale}
    projects = [project(root, name, binary, env) for name in ("editor", "shop")]
    for folder, cli, _ in projects:
        cli(binary, "trust", "set", "trusted", folder)
    first, _, seed = projects[0]
    current = seed(asking=True)
    target, cli, _ = projects[1]
    trusted, = (root / "home").rglob("trusted-folders.txt")
    trusted.with_name("recent-projects.txt").write_text(f"{first}\n{target}\n", encoding="utf-8")
    title = "每月對帳" if zh else "Monthly reconciliation"
    private = ["保留原本的日期。", "退款以負數顯示。"] if zh else ["Keep the original date.", "Show refunds as negative."]
    plan = {"title": title, "executor": "fake", "tickets": [
        {"id": "gate", "title": "Count rows", "instructions": "ask wc -l rows.txt\nwrite rows.txt 1",
         "mandate": {"write": ["rows.txt"]}, "checks": [{"name": "rows", "run": "grep 1 rows.txt"}]},
        {"id": "refund", "title": "匯出退款明細" if zh else "Export refunds", "depends_on": ["gate"],
         "instructions": "write refund.txt 125", "mandate": {"write": ["refund.txt"]},
         "checks": [{"name": "invoice", "run": "test -s refund.txt"}]},
    ]}
    source = root / "original.json"
    source.write_text(json.dumps(plan), encoding="utf-8")
    goal = json.loads(cli(binary, "goal", "run", source, "--yes", "--json", allow_wait=True))["id"]
    args = ("--goal", goal)
    for sentence in private:
        cli(binary, "goal", "tell", sentence, "refund", *args)
    cli(binary, "goal", "deny", "gate", *args)
    cli(binary, "goal", "resume", goal, "--yes", "--json")
    report = json.loads(cli(binary, "goal", "deliveries", *args, "--json"))
    numbers = sorted(message["id"] for message in report["messages"])
    require(len(numbers) == 2, "Both messages should be active")
    commit = report["recipients"][0]["work"]["commit"]

    def assess(index, verdict, previous, *extra):
        cli(binary, "goal", "check-instruction", "refund", verdict, "--previous", str(previous),
            "--commit", commit, "--note", str(numbers[index]), *args, *extra)

    def counts(no_ticket=0, held=0, pending=0, ready=0):
        expected = dict(no_ticket=no_ticket, held=held, pending=pending, ready=ready)
        raw = cli(binary, "goal", "deliveries", "--issues", *args, "--json")
        groups = json.loads(raw)["corrections"]
        require({key: sum(g[key] for g in groups.values()) for key in expected} == expected,
                f"Wrong groups {groups}")
        visible = cli(binary, "goal", "list", "--needs-you", "--json")
        require(all(word not in raw + visible for word in private + ["匯出退款明細", "Export refunds", "refund",
                    "grep 1", "follow-", commit]), "Private detail in navigation")
        listed = json.loads(visible)["goals"]
        if no_ticket or held or ready:
            require(len(listed) == 1 and listed[0]["corrections"] == expected, "Wrong CLI counts")
            line = cli(binary, "goal", "list", "--needs-you")
            require(f"deliveries --issues --goal {goal}" in line, "Missing CLI handoff")
        elif not pending:
            require(not listed, "A normal acceptance should return to review")

    counts()
    for i in range(2):
        assess(i, "needs-changes", 0)
    counts(no_ticket=2)
    corrected = json.loads(cli(binary, "goal", "deliveries", *args, "--json"))
    follow = corrected["recipients"][0]["work"]["follow_up"]["id"]
    source.write_text(json.dumps({
        "id": follow, "title": "Handle negative amounts", "depends_on": ["refund"],
        "instructions": "write refund.txt -125", "mandate": {"write": ["refund.txt"]},
        "checks": [{"name": "exact", "run": "grep -Fx -- -125 refund.txt"}],
    }))
    cli(binary, "goal", "follow-up", "refund", source, "--previous", "1", "--commit", commit,
        "--note", str(numbers[1]), *args)
    counts(no_ticket=1, held=1)
    cli(binary, "goal", "release", follow, *args)
    counts(no_ticket=1, pending=1)
    cli(binary, "goal", "resume", goal, "--yes", "--json")
    counts(no_ticket=1, ready=1)
    proof = json.loads(cli(binary, "goal", "deliveries", *args, "--json"))["recipients"][0]["work"]["follow_up"]
    before = snapshot(binary, projects)
    opts = dict(locale=locale, viewport={"width": width, "height": 820}, reduced_motion="reduce",
                service_workers="block")
    with desktop(binary, env, root) as service, browser.new_context(**opts) as owner, browser.new_context(**opts) as other:
        reader = Reader(owner, address(service, first, current), locale)
        second = Reader(other, address(service, first, current), locale)

        def start(tab):
            tab.page.locator(SWITCH).click()
            box = tab.page.locator(PANEL)
            box.locator('.overview-filters [data-group=attention]').click()
            box.locator("[data-reason]").select_option("corrections")
            tab.rows(box, [title])
            row = box.locator(".activity-row")
            expect(row).to_contain_text("待核對 1 項" if zh else "Ready to verify · 1")
            expect(row).to_contain_text("未開修正工單 1 項" if zh else "No follow-up yet · 1")
            require(not any(word in row.inner_text() for word in private), "Private text in row")
            return box, row

        panel, chosen = start(reader)
        other_panel, stale = start(second)
        if screenshots:
            screenshots.mkdir(parents=True, exist_ok=True)
            panel.screenshot(path=screenshots / f"{locale}-{width}-corrections.png")
        chosen.press("Enter")
        p = reader.page
        dialog = p.locator("#deliveries")
        expect(dialog).to_be_visible(timeout=POLL_TIMEOUT)
        reader.location(target, goal)
        url = urlsplit(p.url)
        require(not url.query and set(parse_qs(url.fragment, keep_blank_values=True)) == {"project", "goal"},
                "Private route state in URL")
        expect(dialog.locator(".delivery-note")).to_have_text(private[1])
        expect(dialog.locator("[data-delivery-filter=needs_changes]")).to_have_attribute("aria-pressed", "true")
        expect(dialog.locator("[data-inspect-ticket=refund]")).to_be_in_viewport(ratio=1)
        expect(dialog.locator(".delivery-filters")).to_have_count(0)
        if screenshots:
            dialog.screenshot(path=screenshots / f"{locale}-{width}-ready.png")
        dialog.locator("[data-inspect-ticket=refund]").click()
        expect(dialog.locator(".instruction-diff")).to_have_count(2)
        dialog.locator("header button.close").click()
        p.locator(".instruction-issues").click()
        expect(dialog.locator(".delivery-note")).to_have_text(private[1])
        dialog.locator("[data-next-concern]").click()
        expect(dialog.locator(".delivery-note")).to_have_text(private[0])
        expect(dialog.locator("[data-delivery-filter=needs_changes]")).to_have_attribute("aria-pressed", "true")
        require(dialog.evaluate("e => [e, ...e.querySelectorAll('.recap-body, footer')].every(n => n.scrollWidth <= n.clientWidth + 1)"),
                "Instruction queue overflowed")
        if screenshots:
            dialog.screenshot(path=screenshots / f"{locale}-{width}-queue.png")
        dialog.locator("[data-show-delivery]").click()
        expect(dialog.locator("[data-delivery-filter=all]")).to_be_focused()
        expect(dialog.locator(".delivery-filters")).to_be_visible()
        dialog.locator("header button.close").click()

        # The CLI changes only personal files. That must refresh the same
        # cached overview even though the journal remains byte-for-byte still.
        assess(1, "resolved", 1, "--follow-up", follow, "--follow-up-commit", proof["commit"])
        counts(no_ticket=1)
        expect(p.locator(".instruction-issues")).to_contain_text("1", timeout=POLL_TIMEOUT)
        expect(stale).not_to_contain_text("待核對" if zh else "Ready to verify", timeout=POLL_TIMEOUT)
        expect(stale).to_contain_text("未開修正工單 1 項" if zh else "No follow-up yet · 1")
        # Keep the stale row on screen through a simulated poll failure.
        second.disconnect = True
        expect(other_panel.locator("p.bad[role=status]")).to_be_visible(timeout=POLL_TIMEOUT)
        assess(0, "clear", 1)
        counts()
        second.disconnect = False
        stale.press("Enter")
        expect(second.page.locator(".toast")).to_contain_text("清單已更新" if zh else "The list changed")
        expect(second.page.locator("#deliveries")).to_have_count(0)
        second.location(target, goal)
        expect(p.locator(".instruction-issues")).to_have_count(0, timeout=POLL_TIMEOUT)
        # A damaged personal check must not erase the goal, claim zero
        # concerns, or change a receipt. Test only this disposable fixture.
        saved, = (root / "home").rglob(f"instruction-{numbers[0]}.json")
        intact = saved.read_bytes()
        try:
            bad = saved.with_suffix(".bad")
            bad.write_text("{")
            bad.replace(saved)
            shown = json.loads(cli(binary, "goal", "list", "--json", "--needs-you"))
            damaged, = shown["goals"]
            require(damaged["checks_unavailable"] and not shown["unreadable"] and
                    "corrections" not in damaged, "Damaged checks suppressed the goal or implied zero concerns")
            expect(p.locator(".decision.accept button.link").filter(has_text=(
                "無法讀取" if zh else "Could not read your checks"
            ))).to_be_visible(timeout=POLL_TIMEOUT)
        finally:
            saved.write_bytes(intact)
        counts()
        require(not reader.errors and not second.errors, str(reader.errors + second.errors))
    require(snapshot(binary, projects) == before, "A personal review or navigation changed a goal")
    print(locale, width, "two instructions, four states, both diffs, cache, stale link and no commands passed", flush=True)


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
            with tempfile.TemporaryDirectory(prefix="aix-corrections-") as tmp:
                run(Path(tmp).resolve(), binary, browser, locale, width, args.screenshots)
