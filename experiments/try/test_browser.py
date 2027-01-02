"""Exercise the built /try/ pages, locally by default or with --base https://aixlarity.com.

Needs Python Playwright with Chromium, Chrome, Firefox or WebKit. Never starts an
agent, grants clipboard access, posts feedback or keeps downloaded goals.
"""

import argparse
import json
import re
import sys
from contextlib import contextmanager
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

PRODUCTS = ("shop", "transit", "notes", "audio", "archive", "access")
TICKETS = ("source", "permission", "check", "join", "finish")
DOCS = Path(__file__).resolve().parents[2] / "docs"
MARKER = "AIX_DRAFT_LOCAL_4819"


class QuietFiles(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


@contextmanager
def site(base):
    if base:
        yield base.rstrip("/")
        return
    handler = partial(QuietFiles, directory=str(DOCS))
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield "http://127.0.0.1:" + str(server.server_port)
        finally:
            server.shutdown()
            thread.join()


def launch(pw, engine):
    if engine == "chromium" and not Path(pw.chromium.executable_path).is_file():
        return pw.chromium.launch(channel="chrome", headless=True)
    return getattr(pw, engine).launch(headless=True)


class Visit:
    def __init__(self, browser, base, language, width):
        engine = browser.browser_type.name
        # Option-Tab includes links on Macs where WebKit skips them by default.
        self.tab = "Alt+Tab" if engine == "webkit" and sys.platform == "darwin" else "Tab"
        self.mobile = width == 320
        self.zh = language == "zh-Hant"
        self.width = width
        self.scheme = "dark" if self.mobile == (language == "en") else "light"
        self.home = base + ("/en/" if language == "en" else "/")
        self.trial = self.home + "try/"
        self.context = browser.new_context(
            viewport={"width": width, "height": 780}, color_scheme=self.scheme,
            # Firefox can exercise a narrow touch viewport but has no mobile emulation.
            has_touch=self.mobile, is_mobile=self.mobile and engine != "firefox", service_workers="block",
        )
        self.blocked = []
        self.errors = []
        self.loading = False
        self.download = None

        # Static assets may load while opening a page. Once it is ready, even
        # a same-site image, beacon or query could disclose which choice was made.
        def guard(route):
            request = route.request
            if MARKER in request.url or MARKER in str(request.headers) or MARKER.encode() in (request.post_data_buffer or b""):
                self.blocked.append("Draft in network request")
                route.abort()
                return
            # Chromium requests the same icon as "other" after hash changes.
            icon = request.resource_type == "other" and request.url in (
                base + "/favicon.ico", base + "/assets/aixlarity-icon.png")
            # WebKit classifies the static manifest as "other". Restrict this
            # exception to its exact URL during page load, with no query string.
            manifest = request.resource_type == "other" and request.url == base + "/site.webmanifest"
            page_asset = (self.loading and request.url.startswith(base + "/") and
                          (manifest or request.resource_type in {
                              "document", "script", "stylesheet", "image", "font", "manifest"}))
            # Only a deliberate download may request the exact static file
            # (a goal or a blank worksheet), with no decision, query or draft.
            if request.method == "GET" and (page_asset or icon or request.url == self.download):
                route.continue_()
            else:
                self.blocked.append((request.method, request.resource_type, urlsplit(request.url).path))
                route.abort()

        def block_socket(socket):
            self.blocked.append("WebSocket")
            socket.close()

        self.context.route("**/*", guard)
        self.context.route_web_socket("**/*", block_socket)
        # Both the fallback and the download must work without access to the
        # participant's clipboard. Only the clipboard API is replaced.
        self.context.add_init_script("""Object.defineProperty(navigator, 'clipboard', {
            value: { writeText: async text => {
                window.lastClipboardAttempt = text;
                throw new DOMException('Denied', 'NotAllowedError');
            } }
        })""")
        self.page = self.context.new_page()
        self.page.set_default_timeout(5000)
        self.page.on("pageerror", lambda error: self.errors.append(str(error)))
        self.lab = self.page.locator("#lab")

    def reach(self, selector):
        control = self.page.locator(selector).first
        expect(control).to_be_visible()
        expect(control).to_be_enabled()
        if self.mobile:
            control.tap()
            return control
        # Walk backwards to earlier controls. Tabbing past the footer in Firefox
        # can return to the edited draft instead of the first link. Calling
        # focus() directly would conceal a missing tab stop or a focus trap.
        reverse = control.evaluate("""target => document.activeElement !== document.body &&
            !!(target.compareDocumentPosition(document.activeElement) & Node.DOCUMENT_POSITION_FOLLOWING)""")
        key = "Shift+" + self.tab if reverse else self.tab
        for _ in range(90):
            if self.page.evaluate("s => document.activeElement.matches(s)", selector):
                return control
            self.page.keyboard.press(key)
        raise AssertionError(f"{key} could not reach {selector} from {self.page.url}")

    def activate(self, selector):
        control = self.reach(selector)
        if not self.mobile:
            self.page.keyboard.press("Space" if control.evaluate("e => e.matches('button')") else "Enter")

    def open(self, language):
        self.loading = True
        response = self.page.goto(self.home, timeout=30000)
        assert response.ok, response.status
        self.activate('.hero-actions a[href$="/try/"]')
        self.page.wait_for_url(self.trial + "*", timeout=30000)
        expect(self.lab).to_be_visible()
        self.page.wait_for_load_state("networkidle", timeout=30000)
        self.loading = False
        expect(self.page.locator("html")).to_have_attribute("lang", language)
        scenarios = json.loads(self.page.locator("#practice-data").text_content())["cases"]
        self.goals = {case["id"]: case["goal"] for case in scenarios}
        self.briefs = {case["id"]: case["brief"] for case in scenarios}
        assert sorted(self.goals) == sorted(PRODUCTS)
        buttons = self.lab.locator("button[data-case]")
        assert sorted(buttons.evaluate_all("els => els.map(el => el.dataset.case)")) == sorted(PRODUCTS)
        self.selected("shop")
        self.board()
        self.shortcut()
        for ticket in ("source", "join", "finish"):
            self.detail(ticket)

    def shortcut(self):
        # The diagram may be below the fold. A shortcut should only move
        # to the pending question, never grant permission or rerun a check.
        shortcut = self.page.locator("[data-next-ticket]")
        expect(shortcut).to_be_in_viewport(ratio=1)
        expect(shortcut).to_have_text("查看任務" if self.zh else "View ticket")
        for ticket, decision in (("permission", "deny"), ("check", "retry"), ("finish", None)):
            self.activate("[data-next-ticket]")
            self.visible_panel(ticket)
            expect(self.lab.locator(".decision")).to_be_focused()
            self.board(permission=ticket != "permission", retried=ticket == "finish")
            if decision:
                self.activate(f'[data-action="{decision}"]')
        expect(shortcut).to_have_text("查看結果" if self.zh else "See result")
        self.activate("[data-reset]")
        self.board()
        expect(shortcut).to_have_text("查看任務" if self.zh else "View ticket")

    def selected(self, product):
        expect(self.lab.locator('[data-case][aria-pressed="true"]')).to_have_attribute("data-case", product)
        expect(self.lab.locator(".objective h2")).to_have_text(self.goals[product]["title"])
        assert urlsplit(self.page.locator("a.language").get_attribute("href")).fragment == product

    def board(self, permission=False, retried=False):
        done = permission and retried
        expected = dict(zip(TICKETS, (
            "integrated", "integrated" if permission else "asking", "integrated" if retried else "parked",
            "integrated" if permission else "waiting", "integrated" if done else "waiting",
        )))
        rows = self.lab.locator("button[data-ticket]").evaluate_all(
            "els => els.map(el => [el.dataset.ticket, el.dataset.stage])")
        assert len(rows) == len(expected) and dict(rows) == expected, (self.page.url, expected, rows)
        assert self.lab.locator("[data-complete]").is_visible() == done
        assert self.lab.locator("[data-back]").is_enabled() == (permission or retried)
        count = sum(stage == "integrated" for stage in expected.values())
        text = f"已整合 {count} / 5" if self.zh else f"{count} of 5 integrated"
        expect(self.lab.locator(".completion b")).to_have_text(text)
        label = f"{count} 項任務" if self.zh else "1 ticket" if count == 1 else f"{count} tickets"
        expect(self.lab.locator("[data-result-count]")).to_have_text(label)
        summary = self.lab.locator(".wait-lab")
        assert summary.is_visible() == (not done)
        if not done:
            expect(summary.locator("[data-wait-count]")).to_have_attribute(
                "data-wait-count", "1" if permission else "2")
            paths = []
            if not permission:
                paths += ["join permission", "finish join permission"]
            if not retried:
                paths.append("finish check")
            actual = summary.locator("[data-wait-path]").evaluate_all("rows => rows.map(r => r.dataset.waitPath)")
            assert sorted(paths) == sorted(actual), (paths, actual)
            if not permission and not retried:
                expect(summary.locator("summary")).to_contain_text("兩個來源" if self.zh else "both sources")
            elif retried:
                expect(summary.locator("summary")).to_contain_text("同一個來源" if self.zh else "same source")
        self.check()

    def explore_waits(self, record=None):
        self.activate(".wait-lab summary")
        self.check()
        paths = self.lab.locator(".wait-lab [data-wait-path]")
        expect(paths).to_have_count(3)
        expect(paths.first).to_be_visible()
        # A long ticket title can leave its card before the page itself scrolls.
        clipped = paths.locator(".step").evaluate_all("""steps => steps.filter(
            step => step.scrollWidth > step.clientWidth + 1 ||
                step.getBoundingClientRect().right > step.closest('li').getBoundingClientRect().right + 1
        ).map(step => step.textContent)""")
        assert not clipped, (self.page.url, self.width, clipped)
        if record:
            record.mkdir(parents=True, exist_ok=True)
            lang = "zh-TW" if self.zh else "en"
            self.capture(".wait-lab", record / f"wait-{lang}-{self.width}.png")
        # Change what is inspected without making any decision.
        self.activate('[data-inspect-source="check"]')
        expect(self.lab.locator('[data-detail="check"]')).to_be_focused()
        self.board()
        self.activate('[data-inspect-source="permission"]')
        expect(self.lab.locator('[data-detail="permission"]')).to_be_focused()
        self.board()

    def capture(self, selector, path):
        # A tall locator screenshot can splice the sticky navigation into
        # the middle of the example. Preserve the width and leave the whole
        # panel in view below the header, then restore the test viewport.
        view = self.page.viewport_size
        panel = self.page.locator(selector)
        height = panel.evaluate("el => Math.ceil(el.getBoundingClientRect().height)")
        try:
            self.page.set_viewport_size({**view, "height": max(view["height"], height + 180)})
            panel.evaluate("el => el.scrollIntoView({block:'center', behavior:'instant'})")
            self.page.wait_for_function("""selector => {
                const r = document.querySelector(selector).getBoundingClientRect();
                return r.top >= document.querySelector('.site-bar').getBoundingClientRect().bottom &&
                    r.bottom <= innerHeight + 1;
            }""", arg=selector)
            panel.screenshot(path=path)
        finally:
            self.page.set_viewport_size(view)

    def check(self):
        viewport, content = self.page.evaluate("() => [innerWidth, document.documentElement.scrollWidth]")
        assert viewport == self.width and content <= viewport + 1, (self.page.url, viewport, content)
        assert not self.errors, self.errors
        assert not self.blocked, self.blocked

    def detail(self, ticket):
        control = f'#lab [data-ticket="{ticket}"]'
        self.activate(control)
        self.visible_panel(ticket)
        # A keyboard can be used on a narrow screen too. When the choices
        # move below the diagram, focus follows them for either input method.
        panel = self.lab.locator(".decision")
        stacked = panel.evaluate("""el => el.getBoundingClientRect().top >=
            el.parentElement.querySelector(".flow").getBoundingClientRect().bottom - 1""")
        expect(panel if stacked else self.page.locator(control)).to_be_focused()
        self.check()

    def visible_panel(self, ticket):
        panel = self.lab.locator(f'[data-detail="{ticket}"]')
        expect(panel).to_be_visible()
        # Checking visibility before the next click matters: Playwright
        # would otherwise scroll straight to the missing action for us.
        top, bottom, header, height = panel.evaluate("""el => {
            const box = el.getBoundingClientRect();
            return [box.top, box.bottom, document.querySelector('.site-bar').getBoundingClientRect().bottom, innerHeight];
        }""")
        assert top >= header - 1 and bottom <= height + 1, (ticket, self.width, top, bottom, header, height)

    def example(self, product):
        self.download = self.trial + "goals/" + product + ".json"
        with self.page.expect_download() as download:
            self.activate("[data-download]")
        file = download.value
        self.download = None
        assert product in file.suggested_filename and file.suggested_filename.endswith(".json"), file.suggested_filename
        goal = json.loads(file.path().read_text(encoding="utf-8"))
        assert goal == self.goals[product]
        assert goal["executor"] == "fake" and goal["tickets"]
        assert all(ticket.get("executor", "fake") == "fake" for ticket in goal["tickets"])
        self.activate("[data-copy]")
        fallback = self.page.locator("textarea[data-fallback]")
        expect(fallback).to_be_visible()
        assert self.page.evaluate("window.lastClipboardAttempt") == fallback.input_value()
        assert json.loads(fallback.input_value()) == goal
        self.check()

    def files(self, product, expected, changed=False):
        lab = self.lab.locator(".result-lab")
        expect(lab.locator("li").first).to_be_visible()
        expect(lab.locator("li")).to_have_count(len(expected))
        rows = lab.locator("li").evaluate_all("""items => items.map(row => [
            row.dataset.file, row.querySelector('b').textContent, row.querySelector('code').textContent,
            row.querySelector('span').textContent])""")
        wanted = [[t["id"], t["title"], t["mandate"]["write"][0], t["checks"][0]["name"]]
                  for t in self.goals[product]["tickets"] if t["id"] in expected]
        assert rows == wanted, (product, expected, rows)
        assert lab.locator(".result-update").is_visible() == changed
        if product == "shop":
            # Global inline code styling can leave a light background behind
            # dark-mode path text. Check painted backgrounds, including the
            # card below transparent rows, in both color schemes.
            colors = lab.locator("li code, li span, p, button, a").evaluate_all("""nodes =>
                nodes.filter(n => n.getClientRects().length).map(node => {
                    let parent = node;
                    while (getComputedStyle(parent).backgroundColor === 'rgba(0, 0, 0, 0)')
                        parent = parent.parentElement;
                    return [node.tagName, getComputedStyle(node).color, getComputedStyle(parent).backgroundColor];
                })""")
            for tag, foreground, background in colors:
                low, high = sorted(luminance(c) for c in (foreground, background))
                assert (high + .05) / (low + .05) >= 4.5, (tag, self.scheme, foreground, background)
        self.check()

    def report(self, product, actions=()):
        # Reconstruct the expected order independently of the page recording.
        merged, repeated = ["source"], set()
        for key in actions:
            if key == "permission":
                merged += ["permission", "join"]
                repeated.add(key)
            else:
                if "join" in merged:
                    repeated.add(key)
                merged.append("check")
        if len(actions) == 2:
            merged.append("finish")
        rerun, reused = len(repeated), len(merged) - len(repeated)
        lab = self.lab.locator(".report-lab")
        expect(lab.locator("[data-check-count]")).to_have_text(
            f"整合時重跑 {rerun} 項，沿用 {reused} 項" if self.zh else
            f"Integration checks · {rerun} rerun, {reused} reused")
        expect(lab.locator("li")).to_have_count(5)
        expect(lab.locator("li").first).to_be_visible()
        rows = lab.locator("li").evaluate_all("""items => items.map(row => [
            row.querySelector('button').dataset.reportTicket, row.querySelector('button').textContent,
            row.querySelector('strong').textContent, row.querySelector('span').textContent,
            [...row.children].every(child => child.scrollWidth <= child.clientWidth + 1 &&
                child.getBoundingClientRect().right <= row.getBoundingClientRect().right + 1)])""")
        assert [r[0] for r in rows[:len(merged)]] == merged
        titles = {t["id"]: t["title"] for t in self.goals[product]["tickets"]}
        assert {r[0]: r[1] for r in rows} == titles
        for i, (key, title, label, result, fits) in enumerate(rows, 1):
            assert fits, (self.width, title, label, result)
            if key in merged:
                assert label == (f"第 {i} 項整合" if self.zh else f"Integrated #{i}")
                if key == "check":
                    assert ("重試後通過" if self.zh else "Passed on retry") in result
                if key in repeated:
                    assert ("重跑後通過" if self.zh else "Reran and passed") in result
                else:
                    assert ("沿用通過的結果" if self.zh else "Reused passing check") in result
            elif key == "check":
                assert ("單獨檢查未通過" if self.zh else "Failed in isolation") in result
            else:
                assert result == ("尚未檢查" if self.zh else "No checks yet")
        self.check()

    def run(self, product, decision, record=None):
        self.activate(f'#lab [data-case="{product}"]')
        self.selected(product)
        assert urlsplit(self.page.url).fragment == product, self.page.url
        self.board()
        lab = self.lab.locator(".result-lab")
        expect(lab.locator("li")).to_have_count(0)
        self.activate(".report-lab summary")
        self.report(product)
        self.activate('[data-report-ticket="check"]')
        expect(self.lab.locator('[data-detail="check"]')).to_be_focused()
        self.board()
        self.activate(".result-lab summary")
        reviewed = shown = {"source"}
        self.files(product, shown)
        default = self.page.locator("textarea[data-draft]").input_value()
        assert self.briefs[product] in default and not default.lstrip().startswith("{")
        for ticket in self.goals[product]["tickets"]:
            assert ticket["title"] in default
            assert ticket["instructions"] not in default and ticket["checks"][0]["run"] not in default
            if ticket["id"] == "finish":
                assert ticket["checks"][0]["name"] in default
        # Every product and decision runs in both orders across the two widths.
        order = ("permission", "check") if (decision == "allow") != self.mobile else ("check", "permission")
        processed = set()
        for ticket in order:
            if self.mobile and processed:
                # Follow the waiting ticket's link to the one remaining blocker.
                self.detail("join" if ticket == "permission" else "finish")
                self.activate(f'#lab [data-jump="{ticket}"]')
                expect(self.lab.locator(f'[data-detail="{ticket}"]')).to_be_visible()
            else:
                self.detail(ticket)
            action = decision if ticket == "permission" else "retry"
            self.activate(f'#lab [data-action="{action}"]')
            processed.add(ticket)
            self.board(permission="permission" in processed, retried="check" in processed)
            self.report(product, order[:len(processed)])
            # Keep reading the chosen scope even if more tickets finish.
            self.files(product, shown, changed=True)
            # Cover both comparing at each step and reviewing two decisions at once.
            if decision == "deny" and len(processed) == 1:
                continue
            latest = set(TICKETS) if len(processed) == 2 else reviewed | (
                {"permission", "join"} if ticket == "permission" else {"check"})
            shown = latest - reviewed
            self.activate('[data-result="compare"]')
            recent = lab.locator('[data-result="recent"]')
            expect(recent).to_have_attribute("aria-pressed", "true")
            if not self.mobile:
                expect(recent).to_be_focused()
            self.files(product, shown)
            if record and product == "shop" and decision == "deny":
                lang = "zh-TW" if self.zh else "en"
                self.capture(".result-lab", record / f"result-{lang}-{self.width}.png")
            self.activate('[data-result="all"]')
            expect(recent).to_have_attribute("aria-pressed", "false")
            self.files(product, latest)
            self.activate('[data-result="recent"]')
            self.files(product, shown)
            reviewed = latest
        # Both permission choices release the same branch. Check the visible
        # decision history too, or swapping the two buttons would go undetected.
        trail = self.lab.locator(".trail p")
        words = {"allow": "已允許", "deny": "已拒絕"} if self.zh else {"allow": "Allowed", "deny": "Denied"}
        expect(trail).to_contain_text(words[decision])
        expect(trail).not_to_contain_text(words["allow" if decision == "deny" else "deny"])
        if product == "shop" and decision == "allow":
            if record:
                lang = "zh-TW" if self.zh else "en"
                self.capture(".report-lab", record / f"report-{lang}-{self.width}.png")
            self.activate("#lab [data-adapt]")
            expect(self.page.locator("textarea[data-draft]")).to_be_focused()
            self.activate("details#adapt summary")
            expect(self.page.locator("textarea[data-draft]")).to_be_hidden()
        self.example(product)
        self.activate("#lab [data-back]")
        self.board(permission=order[0] == "permission", retried=order[0] == "check")
        self.report(product, order[:1])
        self.files(product, {"source", "permission", "join"} if order[0] == "permission"
                   else {"source", "check"})
        expect(lab.locator(".result-scopes")).to_be_hidden()
        self.activate("#lab [data-reset]")
        expect(self.lab.locator(".report-lab ul")).to_be_hidden()
        expect(lab.locator("li")).to_have_count(0)
        self.selected(product)
        self.board()
        expect(self.page.locator("textarea[data-fallback]")).to_be_hidden()

    def draft(self):
        if not self.page.locator("details#adapt").evaluate("e => e.open"):
            self.activate("details#adapt summary")
        field = self.page.locator("textarea[data-draft]")
        expect(field).to_be_visible()
        return field

    def private_draft(self):
        self.activate('#lab [data-case="shop"]')
        self.activate(".result-lab summary")
        self.files("shop", {"source"})
        self.detail("permission")
        self.activate('#lab [data-action="deny"]')
        self.board(permission=True)
        self.files("shop", {"source"}, changed=True)
        self.activate('[data-result="refresh"]')
        self.files("shop", {"source", "permission", "join"})
        expect(self.lab.locator(".result-scopes")).to_be_hidden()
        original = self.draft().input_value()
        url = self.page.url
        storage = "() => JSON.stringify([localStorage, sessionStorage, history.state])"
        before = self.page.evaluate(storage)
        # Deliberately inert markup must remain plain text, even when a draft
        # is restored on a different visit to the same project.
        text = MARKER + """ 🧭 "R&D" & '測試' <em data-draft-marker>文字</em>\n# 進度 50%"""
        field = self.reach("textarea[data-draft]")
        if self.mobile:
            field.fill(text)
        else:
            self.page.keyboard.press("ControlOrMeta+a")
            self.page.keyboard.insert_text(text)
        self.activate("[data-copy-draft]")
        expect(field).to_be_focused()
        assert self.page.evaluate("window.lastClipboardAttempt") == text
        assert field.input_value() == text
        assert field.evaluate("e => e.selectionStart === 0 && e.selectionEnd === e.value.length")
        assert self.page.url == url
        assert self.page.evaluate(storage) == before
        assert not self.page.locator("[data-draft-marker]").count()
        self.check()

        self.activate('#lab [data-case="transit"]')
        self.selected("transit")
        self.board()
        expect(self.lab.locator(".result-lab li")).to_have_count(0)
        self.activate(".result-lab summary")
        self.files("transit", {"source"})
        assert self.briefs["transit"] in self.draft().input_value()
        assert MARKER not in field.input_value()
        self.detail("check")
        self.activate('#lab [data-action="retry"]')
        self.board(retried=True)
        self.activate('#lab [data-case="shop"]')
        self.selected("shop")
        self.board(permission=True)
        expect(self.lab.locator(".trail p")).to_contain_text("已拒絕" if self.zh else "Denied")
        assert self.draft().input_value() == text
        assert self.page.url == url
        self.example("shop")  # Download and clipboard fallback must still match the reference goal.
        assert self.page.evaluate(storage) == before
        assert not self.page.locator("[data-draft-marker]").count()
        assert not self.page.evaluate("""marker => [...document.querySelectorAll(
            'a[href], form, input, textarea:not([data-draft])'
        )].some(e => (e.href || e.action || e.value || '').includes(marker))""", MARKER)
        # Going from a rehearsal to a real comparison must never include
        # the draft, a chosen answer, or an identifier in a URL or download.
        sheet = "worksheet-zh-TW.html" if self.zh else "worksheet-en.html"
        self.download = urlsplit(self.home)._replace(path="/feedback/" + sheet).geturl()
        with self.page.expect_download() as download:
            self.activate("#adapt .field-trial a[download]")
        self.download = None
        file = download.value
        assert file.path().read_bytes() == (DOCS / "feedback" / sheet).read_bytes()
        file.delete()
        invite = self.page.locator("#adapt .field-trial a[target=_blank]")
        assert invite.evaluate("a => a.href") == self.home + "participate/#compare"
        assert {"noopener", "noreferrer"} <= set(invite.get_attribute("rel").split())
        assert self.draft().input_value() == text and self.page.url == url
        assert self.page.evaluate(storage) == before and not self.blocked
        # Progress and drafts both belong to the current task, independently.
        self.activate('#lab [data-case="transit"]')
        self.board(retried=True)
        assert self.briefs["transit"] in self.draft().input_value()
        self.activate('#lab [data-case="shop"]')
        self.board(permission=True)
        assert self.draft().input_value() == text
        return original

    def allocation(self, record=None):
        before = self.draft().input_value()
        self.activate('.try-allocation')
        expect(self.page.locator('.language')).to_have_attribute(
            'href', re.compile(r"#allocation$"))
        table = self.page.locator(".batch-table")
        expect(table.locator("tbody tr")).to_have_count(5)
        results = [
            (0, 3, 6, [], "Claude"),
            (1, 3, 6, ["receipt", "guide"], "Claude"),
            (2, 2, 2, ["prices", "coupon", "guide"], "Codex"),
            (3, 3, 6, ["prices"], "Codex"),
        ]
        for preset, starts, dollars, changed, author in results:
            self.activate(f'button[data-batch="{preset}"]')
            selected = self.page.locator('button[data-batch][aria-pressed="true"]')
            expect(selected).to_have_attribute("data-batch", str(preset))
            numbers = self.page.locator("[data-batch-metrics]").inner_text()
            assert re.findall(r"\d+", numbers) == [str(starts), str(dollars)]
            assert table.locator("td.changed").evaluate_all(
                "cells => cells.map(td => td.parentElement.dataset.job)") == changed
            expect(table.locator('[data-job="prices"] td:last-child')).to_contain_text(author)
            if preset == 1:
                expect(table.locator('[data-job="receipt"] td:last-child')).to_contain_text(
                    "額度不足" if self.zh else "Low quota")
                if record:
                    record.mkdir(parents=True, exist_ok=True)
                    name = ("zh-TW" if self.zh else "en") + f"-{self.width}.png"
                    self.capture("#allocation", record / name)
            self.check()
        assert self.draft().input_value() == before

    def reopen(self, original):
        # A fresh document must resolve a shared hash even without prior page state.
        for fragment, expected in (("shop", "shop"), ("archive", "archive"), ("unknown-product", "shop")):
            self.loading = True
            self.page.goto(self.trial + "#" + fragment)
            self.page.reload(timeout=30000)
            expect(self.lab).to_be_visible()
            self.page.wait_for_load_state("networkidle", timeout=30000)
            self.loading = False
            self.selected(expected)
            self.board()
            if expected == "shop":
                assert self.draft().input_value() == original
                self.check()


def luminance(color):
    # These controls use opaque sRGB colors.
    rgb = re.fullmatch(r"rgb\((\d+),\s*(\d+),\s*(\d+)\)", color)
    assert rgb, color
    channels = [int(n) / 255 for n in rgb.groups()]
    linear = [c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4 for c in channels]
    return sum(c * w for c, w in zip(linear, [.2126, .7152, .0722]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--screenshots", type=Path, help="Save waits, results and allocation at each size")
    parser.add_argument("--allocation-only", action="store_true")
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--base", help="Use an existing website instead of serving docs/ on loopback.")
    args = parser.parse_args()
    with site(args.base) as base, sync_playwright() as pw, launch(pw, args.browser) as browser:
        for language in ("zh-Hant", "en"):
            for width in (320, 1280):
                visit = Visit(browser, base, language, width)
                try:
                    visit.open(language)
                    if args.allocation_only:
                        visit.allocation(args.screenshots)
                        print(f"{language} · {width}px · {visit.scheme} · 4 allocations passed", flush=True)
                        continue
                    visit.explore_waits(args.screenshots)
                    for product in PRODUCTS:
                        for decision in ("allow", "deny"):
                            visit.run(product, decision, args.screenshots)
                    original = visit.private_draft()
                    visit.allocation(args.screenshots)
                    visit.reopen(original)
                    print(f"{language} · {width}px · {visit.scheme} · 12 paths + private draft passed", flush=True)
                finally:
                    visit.context.close()
    if not args.allocation_only:
        print("48 browser paths with recorded waits, team reports and comparisons, 4 private drafts and 16 allocation previews passed. Only icons and explicit goal or worksheet downloads allowed after load.")


if __name__ == "__main__":
    main()
