"""Exercise the Team view's scheduling decisions against a local desktop helper.

    python3 -B experiments/desktop/dispatch.py --binary target/debug/aixlarity

The three providers are advertised only to the UI. The draft is never started.
Only the built-in fake can run, inside a disposable, explicitly trusted Git repo.
"""

import argparse
import json
import re
import shutil
import tempfile
from functools import partial
from pathlib import Path
from urllib.parse import urlsplit

from panel import AGENTS, NAMES, address, expect, project, require, sync_playwright
from recap import DesktopTab, desktop, environment

TEAM = '.views button[data-view="team"]'
CARDS = ".coordination .handoff"
LANGUAGES = ("zh-TW", "en-US")


def checkout(zh, live):
    # The scheduler gives prices priority because the last ticket needs it.
    # Promotions overlaps its directory but writes a separate file, while the
    # independent receipt can occupy the second seat.
    spec = {
        "title": "確認結帳金額" if zh else "Verify checkout totals",
        "executor": "fake" if live else AGENTS[0],
        "tickets": [],
        "limits": {"workers": 2, "tries": 1},
    }
    if not live:
        spec["team"] = AGENTS[1:]
        spec["limits"].update(budget_usd=12, quotas={name: {"usd": 4, "workers": 2} for name in AGENTS})
    for index, (key, title, path) in enumerate(
        [
            ("prices", "更新價目表" if zh else "Update prices", "catalog/base.txt"),
            ("promo", "設定優惠條件" if zh else "Set promotion rules", "catalog/promo.txt"),
            ("receipt", "編排收據" if zh else "Format the receipt", "web/receipt.txt"),
            ("summary", "核對小計" if zh else "Verify the subtotal", "web/summary.txt"),
        ]
    ):
        ticket = {
            "id": key,
            "title": title,
            "mandate": {"write": ["catalog" if index == 0 else path]},
            "depends_on": ["prices"] if index == 3 else [],
            "instructions": title,
            "checks": [{"name": key, "run": f"test -s {path}"}],
        }
        if live:
            # An explicit permission gate makes a stable observation point.
            # The test declines; the fake does not run this optional command.
            ask = "ask wc -l catalog/base.txt\n" if index == 0 else ""
            ticket["instructions"] = f"{ask}write {path} {key}"
            if index == 3:
                ticket["checks"].append({"name": "prices", "run": "test -s catalog/base.txt"})
        else:
            ticket["executor"] = AGENTS[index % len(AGENTS)]
        spec["tickets"].append(ticket)
    return spec


class Dispatch(DesktopTab):
    def __init__(self, browser, link, locale, width, live, cli, screenshots, *, touch=False):
        self.zh = locale == "zh-TW"
        self.live = live
        self.cli = cli
        self.screenshots = screenshots
        self.locale = locale
        self.commands = []
        super().__init__(browser, link, locale, width, checkout(self.zh, live), touch=touch)
        self.touch = touch

    def route(self, route):
        request = route.request
        target = urlsplit(request.url)
        if target.scheme != "http" or target.netloc != self.origin or target.path != "/api/call":
            return super().route(route)
        body = request.post_data_json
        method, params = body["method"], body["params"]
        if method == "goals/executors":
            offers = [{"id": name, "models": [], "version": "fixture"} for name in AGENTS]
            return route.fulfill(json={"result": {"executors": [*offers, {"id": "fake", "models": []}]}})
        if method == "goals/create" and json.loads(params["json"]) == self.goal:
            return route.continue_()
        if method == "goals/command":
            command = params["command"]
            allowed = {"mode", "answer"} if self.live else {"hold", "workers", "adjust_quotas"}
            if command["do"] in allowed:
                self.commands.append(command)
                return route.continue_()
        if method in {
            "projects/list",
            "goals/list",
            "goals/sizes",
            "goals/files",
            "goals/view",
            "goals/preview_quotas",
            "goals/agents",
            "goals/dossier",
            "goals/ticket_diff",
            "goals/specs",
            "share/state",
        }:
            return route.continue_()
        self.errors.append(f"Unexpected RPC {method}")
        return route.abort()

    def create(self):
        p = self.page
        expect(p.locator(".members")).to_be_visible()
        p.locator("details:has(textarea[name=json]) > summary").click()
        p.fill("textarea[name=json]", json.dumps(self.goal, ensure_ascii=False))
        p.click("form:has(textarea[name=json]) button")
        expect(p.locator(".head h1")).to_have_text(self.goal["title"])
        expect(p.locator(".buttons.last .primary")).to_be_enabled()
        if self.live:
            p.click(".buttons.last .primary")
            expect(p.locator(".decision.approve")).to_contain_text("wc -l", timeout=30000)
            self.progress(1)
        else:
            expect(p.locator(".assignment:enabled")).to_have_count(3)
            expect(p.locator(".quota-card")).to_have_count(3)
        p.click(TEAM)
        expect(p.locator(CARDS)).to_have_count(4)
        if not self.live:
            for i, name in enumerate(AGENTS):
                expect(self.row(i).locator(".owner")).to_contain_text(NAMES[name])

    def row(self, i):
        return self.page.locator(f'{CARDS}[data-index="{i}"]')

    def capture(self, state):
        if self.screenshots:
            width = self.page.viewport_size["width"]
            suffix = "-touch" if self.touch else ""
            path = self.screenshots / f"{self.locale}-{width}-{state}{suffix}.png"
            self.page.locator(".coordination").scroll_into_view_if_needed()
            self.page.screenshot(path=path)

    def seats(self, count):
        p = self.page
        p.fill(".at-once input[name=workers]", str(count))
        p.click(".at-once button")
        expect(p.locator(".dial.agents strong")).to_have_text(str(count))

    def hold(self, enabled):
        text = ("暫緩" if self.zh else "Hold") if enabled else ("繼續做" if self.zh else "Let go on")
        if enabled:
            self.row(0).locator(".inspect").click(modifiers=["Shift"])
        self.page.locator(".acts").get_by_role("button", name=text, exact=True).click()
        expect(self.row(0).locator(".swatch.held")).to_have_count(int(enabled))

    def finish(self):
        p = self.page
        p.click(".decision.approve [data-key=n]")
        p.click(".decision.approve form button.primary")
        self.progress(4)
        expect(p.locator(".decision.accept")).to_be_visible(timeout=15000)
        require([cmd["do"] for cmd in self.commands] == ["mode", "answer"], "Unexpected fake commands")

    def verify(self, expected):
        """Cross-check the streamed UI against a fresh, independent journal read."""
        labels = {}
        expect(self.page.locator(CARDS)).to_have_count(4)
        for i, reason in enumerate(expected):
            ticket = self.goal["tickets"][i]
            row = self.row(i)
            expect(row.locator(".dispatch-reason")).to_have_count(int(reason is not None))
            if reason:
                copy = row.locator(f'.dispatch-reason[data-reason="{reason}"]')
                expect(copy).to_be_visible()
                labels[reason] = copy.inner_text()
            data = json.loads(self.cli("ticket", ticket["id"], "--json"))
            decision = data.get("dispatch") or {}
            require(decision.get("reason") == reason, f"{ticket['id']}: expected {reason}, got {decision}")
            if reason in {"overlap", "prerequisite"}:
                require(decision["other"] == "prices", f"Wrong blocking ticket: {decision}")
            if reason in {"ready", "quota"}:
                require(decision["executor"] == ticket["executor"], f"Wrong program: {decision}")
                expect(copy).to_contain_text(NAMES[ticket["executor"]])
        expect(self.page.locator(".coordination [data-dispatch]")).to_have_count(len(labels))
        for reason, explanation in labels.items():
            button = self.filter_button(reason)
            expect(button).to_be_enabled()
            expect(button.locator("b")).to_have_text(str(expected.count(reason)))
            for text in [explanation, button.inner_text()]:
                # A translated fixture title alone isn't a translated reason.
                for item in self.goal["tickets"]:
                    text = text.replace(item["title"], "")
                translated = re.search(r"[\u3400-\u9fff]", text)
                require(
                    bool(translated) == self.zh and text.strip(),
                    f"Unexpected language for {reason}: {text}",
                )
        self.geometry()

    def geometry(self):
        # Elements can be below the fold. The test measures their own text and
        # scroll container, then checks keyboard focus after real scrolling.
        issues = self.page.locator(".coordination").evaluate("""panel => {
          const bad = [];
          if (panel.scrollWidth > panel.clientWidth + 1 || panel.clientHeight < 100)
            bad.push('Team viewport');
          if (matchMedia('(pointer: coarse)').matches) {
            for (const el of panel.querySelectorAll('.team-heading button, .wait-overview, .handoff button, [data-dispatch]')) {
              if (el.getBoundingClientRect().height < 44) bad.push('Short touch target: ' + el.className);
            }
          }
          for (const el of panel.querySelectorAll('.wait-overview, [data-dispatch], .dispatch-reason')) {
            const box = el.getBoundingClientRect();
            const card = (el.closest('.handoff') || panel).getBoundingClientRect();
            const range = document.createRange();
            range.selectNodeContents(el);
            const clipped = Array.from(range.getClientRects()).some(line =>
              line.left < box.left - 2 || line.right > box.right + 2 ||
              line.top < box.top - 2 || line.bottom > box.bottom + 2);
            if (clipped || box.width < 18 || box.height < 12 || box.left < card.left - 1 ||
                box.right > card.right + 1 || el.scrollWidth > el.clientWidth + 1 ||
                el.scrollHeight > el.clientHeight + 1)
              bad.push({key:el.dataset.dispatch || el.dataset.reason, clipped, width: box.width});
          }
          return bad;
        }""")
        require(not issues, f"Clipped scheduling controls or labels: {issues}")

    def filter_button(self, reason):
        return self.page.locator(f'.coordination button[data-dispatch="{reason}"]')

    def choose(self, reason, indexes, keyboard=False):
        target = self.filter_button(reason)
        if keyboard:
            self.key_to(f'.coordination button[data-dispatch="{reason}"]')
            expect(target).to_be_focused()
            expect(target).to_be_in_viewport()
        else:
            target.click()
        expect(target).to_have_attribute("aria-pressed", "true")
        expect(self.page.locator(CARDS)).to_have_count(len(indexes))
        for i in indexes:
            expect(self.row(i).locator(f'.dispatch-reason[data-reason="{reason}"]')).to_be_visible()

    def clear(self, reason, emptied=False):
        target = self.filter_button(reason)
        if emptied:
            # A live update can start the last matching ticket. Preserve a
            # keyboard-accessible way to clear the now empty filter.
            expect(target.locator("b")).to_have_text("0")
            expect(self.page.locator(CARDS)).to_have_count(0)
        target.click()
        if emptied:
            expect(target).to_have_count(0)
        else:
            expect(target).to_have_attribute("aria-pressed", "false")
        expect(self.page.locator(CARDS)).to_have_count(4)

    def inspect(self, selector, i):
        p = self.page
        self.key_to(selector)
        expect(p.locator(".drawer h2")).to_have_text(self.goal["tickets"][i]["title"])
        reason = "overlap" if i == 1 else "ready"
        expect(p.locator(f'.drawer .dispatch-reason[data-reason="{reason}"]')).to_be_visible()
        if i == 1:
            expect(p.locator(".drawer .dispatch-reason button")).to_have_text(
                self.goal["tickets"][0]["title"]
            )
            self.capture("detail")
        # Escape alone can hide a layout regression where the drawer's
        # intrinsic width pushes its only pointer dismissal off screen.
        fits = p.locator(".drawer").evaluate("""drawer => {
          const bounds = drawer.getBoundingClientRect();
          const inside = selector => {
            const box = drawer.querySelector(selector).getBoundingClientRect();
            return box.width > 20 && box.left >= bounds.left - 1 && box.right <= bounds.right + 1;
          };
          return bounds.left >= -1 && bounds.right <= innerWidth + 1 &&
            drawer.scrollWidth <= drawer.clientWidth + 1 &&
            inside('header button') && inside('.dispatch-reason');
        }""")
        require(fits, "Ticket details or the Close button escaped the drawer")
        p.keyboard.press("Escape")
        expect(p.locator(".drawer")).to_have_count(0)

    def draft(self):
        p = self.page
        original = ["ready", "overlap", "ready", "prerequisite"]
        self.verify(original)
        self.capture("preview")
        self.choose("ready", [0, 2], keyboard=True)
        self.clear("ready")
        self.choose("prerequisite", [3])
        self.inspect(f"{CARDS} .incoming button", 0)
        expect(self.filter_button("prerequisite")).to_have_attribute("aria-pressed", "false")
        expect(p.locator(CARDS)).to_have_count(4)
        self.choose("overlap", [1])
        self.capture("conflict")
        self.inspect(f"{CARDS} .inspect", 1)
        self.inspect(f"{CARDS} .dispatch-reason button", 0)
        expect(self.filter_button("overlap")).to_have_attribute("aria-pressed", "false")
        expect(p.locator(CARDS)).to_have_count(4)
        require(not self.commands, "Inspecting the plan changed it")

        # A requested team size can exceed every provider slot put together.
        # Editing it must preserve both the requested number and throttle mode.
        p.fill(".at-once input[name=workers]", "100")
        p.click(".at-once button")
        hint = p.locator(".at-once .team-limit")
        expect(hint).to_contain_text("合計最多" if self.zh else "service limits add up")
        expect(hint.locator("input")).to_have_value("100")
        capped = json.loads(self.cli("status", "--json"))
        require(capped["requested_workers"] == 100 and capped["exactly"] == self.zh,
                "the global ceiling edit changed the throttle policy")

        # A worker limit is evaluated before scope overlap. Only the third
        # ticket can take the free slot after the conflicting one is skipped.
        self.seats(1)
        self.verify(["ready", "workers", "workers", "prerequisite"])
        self.choose("workers", [1, 2])
        self.capture("workers")
        self.seats(2)
        self.clear("workers", emptied=True)
        self.verify(original)
        self.hold(True)
        self.verify(["held", "ready", "ready", "prerequisite"])
        self.choose("held", [0])
        self.clear("held")
        self.hold(False)
        self.verify(original)

        # Zeroing only the third program's budget must not move that pinned
        # ticket to a different executor or classify it as a prerequisite.
        p.click(".quota-editor summary")
        for limit in (0, 4):
            p.fill(f".quota-editor [name=usd-{AGENTS[2]}]", str(limit))
            p.click(".quota-editor button[type=submit]")
            self.verify(["ready", "overlap", "quota", "prerequisite"] if not limit else original)
            if not limit:
                self.choose("quota", [2])
                self.capture("quota")
                self.clear("quota")
        p.reload()
        expect(p.locator(".buttons.last .primary")).to_be_enabled()
        if p.viewport_size["width"] == 390:
            p.set_viewport_size({"width": 320, "height": 720})
        p.click(TEAM)
        self.verify(original)
        self.capture("reload")
        first_visible = p.locator(".coordination").evaluate("""panel => {
          const bounds = panel.getBoundingClientRect();
          const title = panel.querySelector('.handoff .inspect').getBoundingClientRect();
          return title.top >= bounds.top - 1 && title.bottom <= bounds.bottom + 1;
        }""")
        require(first_visible, "Team controls leave no room to show the first ticket title")
        if self.touch:
            require(p.evaluate("matchMedia('(pointer: coarse)').matches"), "Expected touch layout")
            p.locator(".wait-overview").tap()
            expect(p.locator(".waits")).to_be_visible()
            p.locator(".waits .close").tap()
            expect(p.locator(".waits")).not_to_be_visible()
        if p.viewport_size["width"] == 320:
            self.choose("overlap", [1])
            self.inspect(f"{CARDS} .inspect", 1)
            self.clear("overlap")
        status = json.loads(self.cli("status", "--json"))
        require(status["mode"] == "draft" and not status["running"], "A real agent was started")
        require(
            [cmd["do"] for cmd in self.commands]
            == ["workers", "workers", "workers", "hold", "hold", "adjust_quotas", "adjust_quotas"],
            "Unexpected changes to the draft",
        )

    def in_progress(self):
        # An unanswered tool request reserves its write scope. The unrelated
        # task has finished, so a free worker alone cannot unblock either row.
        self.verify([None, "overlap", None, "prerequisite"])
        self.capture("waiting")
        self.choose("overlap", [1], keyboard=True)
        self.finish()
        self.clear("overlap", emptied=True)
        expect(self.page.locator(".handoff .swatch.integrated")).to_have_count(4)
        self.verify([None] * 4)
        self.capture("done")
        require(self.commands[-1].get("allowed") is False, "The optional command was not refused")


def run(browser, binary, locale, width, live, screenshots, *, touch=False):
    with tempfile.TemporaryDirectory(prefix="aix-dispatch-") as temp:
        root = Path(temp).resolve()
        env = environment(root)
        folder, command, _ = project(root, "Checkout", binary, env)
        command(binary, "trust", "set", "trusted", folder)
        with desktop(binary, env, root) as service:
            cli = partial(command, binary, "goal")
            tab = Dispatch(browser, address(service, folder, None), locale, width, live, cli, screenshots, touch=touch)
            try:
                if not live:
                    tab.goal["limits"]["exactly"] = tab.zh
                tab.create()
                if live:
                    tab.in_progress()
                else:
                    tab.draft()
                require(
                    not command("git", "status", "--porcelain", "--untracked-files=all"),
                    "Viewing the queue or running without acceptance changed the original project",
                )
            finally:
                tab.close()
    mode = "fake run" if live else "three-provider draft"
    print(f"OK {locale} · {width}px · {mode}{' · touch' if touch else ''}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/aixlarity"))
    parser.add_argument("--screenshots", type=Path, help="optional directory for UI snapshots")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    executable = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    with sync_playwright() as pw, pw.chromium.launch(executable_path=executable) as browser:
        for locale in LANGUAGES:
            run(browser, binary, locale, 390, live=False, screenshots=args.screenshots, touch=True)
            for width in (390, 1280):
                run(browser, binary, locale, width, live=False, screenshots=args.screenshots)
            run(
                browser,
                binary,
                locale,
                390 if locale == "zh-TW" else 1280,
                live=True,
                screenshots=args.screenshots,
            )


if __name__ == "__main__":
    main()
