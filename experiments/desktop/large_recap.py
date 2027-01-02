"""Search a large recap in the packaged UI. Use a stalled fake goal and scripted activity.

The CLI creates a goal stalled at its first permission request. Only one
scripted worker starts. The desktop serves the real UI. Substitute recap
counts for navigation only, never approve, acknowledge or use a model.
"""
import argparse
import json
import tempfile
from pathlib import Path
from time import perf_counter

from panel import address, expect, project, require, sync_playwright
from recap import RECAP, desktop, environment


class Reader:
    def __init__(self, page, tickets):
        self.opens = 0
        self.tickets = tickets
        self.errors = []
        page.on("pageerror", lambda e: self.errors.append(str(e)[:120]))
        page.route("**/api/call", self.serve)

    def serve(self, route):
        body = route.request.post_data_json
        method = body["method"]
        if method == RECAP:
            self.opens += 1
            end = body["params"]["through"]
            tickets = [
                {"id": ticket["id"], "started": 1, "failures": int(i % 2 == 1),
                 "approved": int(i % 3 == 0), "integrated": True, "interrupted": 0,
                 "incomplete": 0, "rejected": 0, "review_interrupted": 0, "withheld": int(i % 4 == 1)}
                for i, ticket in enumerate(self.tickets)
            ]
            return route.fulfill(json={"result": {"after": 0, "through": end,
                                                   "through_at": 3600000, "tickets": tickets}})
        if method == "goals/executors":
            return route.fulfill(json={"result": {"executors": [{"id": "fake", "models": []}]}})
        if method in {"goals/view", "goals/list", "goals/files", "goals/sizes", "goals/agents",
                      "goals/dossier", "goals/ticket_diff", "projects/list", "goals/instruction_issues"}:
            return route.continue_()
        self.errors.append("Unexpected call " + method)
        return route.abort()


def check(page, binary, size, root, locale, baseline=False, record=None):
    env = environment(root)
    folder, command, _ = project(root, "review", binary, env)
    command(binary, "trust", "set", "trusted", folder)
    with desktop(binary, env, root) as server:
        zh = locale == "zh-TW"
        page.set_default_timeout(45000)
        # All dependents have equal impact. Stable ranking puts the last even ID
        # at the very end. Two same-titled records need visible, distinct IDs.
        name = "折價券退款核對" if zh else "Coupon refund check"
        prefix = "訂單明細" if zh else "Order details"
        target = f"part{size - 2}"
        tickets = [
            dict(id=f"part{i}", title=name if i >= size - 2 else f"{prefix} {i}",
                 depends_on=["part0"] if i else [], mandate={"write": [f"orders/{i}.txt"]},
                 instructions=("" if i else "ask wc -l private-request\n") + f"write orders/{i}.txt OK",
                 checks=[dict(name="summary", run=f"test -s orders/{i}.txt")])
            for i in range(size)
        ]
        plan = root / "plan.json"
        plan.write_text(json.dumps({"title": name, "tickets": tickets, "executor": "fake"}, ensure_ascii=False))
        initial = json.loads(command(binary, "goal", "run", plan, "--yes", "--json", allow_wait=True))
        require(initial["counts"]["blocked"] == 1, "Expected a single permission request")
        replay = Reader(page, tickets)
        page.goto(address(server, folder, initial["id"]))
        box = page.locator("#recap")
        page.locator("#recap-open").click()
        rows = box.locator("[data-recap-ticket]")
        expect(rows).to_have_count(20)
        query = box.get_by_role("searchbox")
        start = perf_counter()
        if baseline:
            expect(query).to_have_count(0)
            clicks = 0
            while rows.count() < size and clicks < size // 20:
                box.locator(".recap-body > button").last.click()
                clicks += 1
                expect(rows).to_have_count(min((clicks + 1) * 20, size))
            expect(rows.last).to_have_attribute("data-recap-ticket", target)
            print(f"baseline {size} · {clicks} expansions · {perf_counter() - start:.2f}s · last item visible in the list")
        else:
            expect(query).to_be_visible()
            expect(box.locator("#recap-seen")).to_have_attribute("aria-describedby", "recap-scope")
            expect(box.locator("#recap-scope")).to_contain_text(f"{size:,}")
            query.fill("private-request")
            expect(rows).to_have_count(0)
            query.press("Enter")
            expect(query).to_be_focused()
            query.fill(name)
            expect(rows).to_have_count(2)
            expect(rows.locator(".recap-id")).to_have_text([f"part{size - 1}", target])
            expect(box.locator("#recap-scope")).to_contain_text("顯示 2 項" if zh else "Showing 2 of")
            require(box.evaluate("""el => [el, el.querySelector('.recap-body'), ...el.querySelectorAll('li button')]
                .every(b => b.scrollWidth <= b.clientWidth + 1)"""), "Search or ticket label overflows")
            require(box.locator(".recap-filters b").evaluate_all("""numbers => numbers.every(number => {
                const range = document.createRange();
                range.selectNodeContents(number);
                return range.getClientRects().length === 1 && number.parentElement.scrollWidth
                    <= number.parentElement.clientWidth + 1;
            })"""), "Ticket count split across lines or overflowed")
            if record:
                record.mkdir(parents=True, exist_ok=True)
                page.screenshot(path=record / f"find-{locale}-{page.viewport_size['width']}.png")
            box.locator("[data-change=recovered]").click()
            expect(query).to_have_value(name)
            expect(rows).to_have_count(1)
            expect(rows).to_have_attribute("data-recap-ticket", f"part{size - 1}")
            query.fill(target.upper())
            expect(rows).to_have_count(0)
            box.locator("#recap-all-matches").click()
            expect(query).to_be_focused()
            expect(query).to_have_value(target.upper())
            expect(rows).to_have_count(1)
            expect(rows).to_have_attribute("data-recap-ticket", target)
            query.press("Escape")
            expect(query).to_have_value("")
            expect(rows).to_have_count(20)
            # A short ID that prefixes many longer ones must be first.
            query.fill("ＰＡＲＴ２")
            expect(rows.first).to_have_attribute("data-recap-ticket", "part2")
            box.locator(".ticket-search button").click()
            expect(query).to_be_focused()
            expect(query).to_have_value("")
            start = perf_counter()
            query.fill("  " + target.upper() + " ")
            expect(rows).to_have_count(1)
            query.press("Enter")
            expect(rows).to_be_focused()
            expect(rows).to_have_attribute("data-recap-ticket", target)
            elapsed = (perf_counter() - start) * 1000
            expect(box).to_be_visible()
            page.keyboard.press("Enter")
            expect(page.locator(".drawer h2")).to_have_text(name)
            expect(page.locator(".drawer header .dim")).to_contain_text(target)
            expect(box).to_have_count(0)
            print(f"{locale} {page.viewport_size['width']}px · {size} · selected last ticket by ID in {elapsed:.0f} ms")
        require(replay.opens == 1 and not replay.errors, str(replay.errors))
        latest = json.loads(command(binary, "goal", "status", initial["id"], "--json"))
        require(all(initial[k] == latest[k] for k in ("sequence", "needs", "counts")), "Goal changed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--baseline", action="store_true", help="Count expansions on 0.20.0")
    args = parser.parse_args()
    expect.set_options(timeout=30000)
    with sync_playwright() as pw, getattr(pw, args.browser).launch() as browser:
        sizes = [("en-US", 1280, 1000)]
        if not args.baseline:
            sizes += [("zh-TW", 320, 1000), ("zh-TW", 1280, 5000), ("en-US", 390, 5000)]
        for locale, width, size in sizes:
            with tempfile.TemporaryDirectory(prefix="aix-digest-") as folder:
                p = browser.new_page(locale=locale, viewport={"width": width, "height": 820},
                                     has_touch=width < 600, reduced_motion="reduce",
                                     color_scheme="dark" if width == 320 else "light")
                check(p, args.binary.resolve(strict=True), size, Path(folder).resolve(), locale,
                      args.baseline, args.screenshots)
                p.close()
