"""Replay the recorded inbox with a keyboard or touch, keeping the draft private."""
import argparse
import re
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

from test_browser import MARKER, Visit, launch, site


class CatchUp(Visit):
    def state(self, group, goals, selected, counts):
        root = self.page.locator(".recap-lab")
        expect(root.locator('[data-recap-filter][aria-pressed=true]')).to_have_attribute("data-recap-filter", group)
        assert root.locator("[data-recap-filter] b").all_text_contents() == list(map(str, counts))
        assert root.locator("[data-recap-goal]:visible").evaluate_all(
            "rows => rows.map(row => row.dataset.recapGoal)") == goals
        if selected:
            current = root.locator('[data-recap-goal][aria-pressed=true]')
            expect(current).to_have_attribute("data-recap-goal", selected)
            n = {"shop": 5, "transit": 2, "notes": 3}[selected]
            expect(current.locator(".done")).to_have_count(n)
            expect(current.locator("small")).to_contain_text(f"{n}/5")
            expect(root.locator("h3")).to_have_text(self.goals[selected]["title"])
            need = root.locator(".needs-you")
            if selected == "shop":
                expect(need).to_have_count(0)
            elif selected == "transit":
                expect(need).to_have_text("等你核准" if self.zh else "Your approval")
            else:
                expect(need).to_have_text("驗收失敗" if self.zh else "Check failed")
        else:
            expect(root.locator("[data-recap-read]")).to_have_count(0)
            expect(root.locator("h3")).to_contain_text("沒有未讀" if self.zh else "No unread")
        clipped = root.locator("button:visible, .recap-detail, li, .recap-foot").evaluate_all(
            "els => els.filter(e => e.scrollWidth > e.clientWidth + 1).map(e => e.tagName)")
        assert not clipped, (self.width, self.zh, clipped)
        self.check()

    def exercise(self, record):
        self.detail("permission")
        self.activate('#lab [data-action=deny]')
        self.board(permission=True)
        store = "() => JSON.stringify([localStorage, sessionStorage])"
        before = self.page.evaluate(store)
        draft = self.draft()
        draft.fill(MARKER)
        self.activate(".try-recap")
        assert self.page.url == self.trial + "#catch-up"
        expect(self.page.locator(".recap-lab")).to_be_visible()
        expect(self.page.locator("a.language")).to_have_attribute("href", re.compile(r"#catch-up$"))
        all_goals = ["shop", "transit", "notes"]
        self.state("unread", all_goals, "shop", (3, 2, 2))
        self.activate("[data-recap-filter=recovered]")
        self.state("recovered", all_goals[:2], "shop", (3, 2, 2))
        self.activate("[data-recap-goal=transit]")
        expect(self.page.locator(".recap-detail")).to_be_focused()
        self.state("recovered", all_goals[:2], "transit", (3, 2, 2))
        # A focus event alone does not guarantee the action is visible.
        expect(self.page.locator("[data-recap-read=transit]")).to_be_in_viewport(ratio=0.99)
        if record:
            record.mkdir(exist_ok=True, parents=True)
            lang = "zh-TW" if self.zh else "en"
            self.page.screenshot(path=record / f"catch-{lang}-{self.width}.png")
        self.activate("[data-recap-read=transit]")
        expect(self.page.locator(".recap-detail")).to_be_focused()
        self.state("pending", all_goals[1:], "transit", (2, 1, 2))
        expect(self.page.locator(".recap-foot [role=status]")).to_be_in_viewport(ratio=0.99)
        expect(self.page.locator(".recap-foot [role=status]")).to_contain_text("已讀" if self.zh else "marked as read")
        expect(self.page.locator("[data-recap-read]")).to_have_count(0)
        self.activate("[data-recap-goal=notes]")
        self.activate("[data-recap-read=notes]")
        self.state("pending", all_goals[1:], "notes", (1, 1, 2))
        self.activate("[data-recap-filter=unread]")
        self.state("unread", ["shop"], "shop", (1, 1, 2))
        self.activate("[data-recap-read=shop]")
        self.state("unread", [], None, (0, 0, 2))
        self.activate("[data-recap-filter=pending]")
        self.state("pending", all_goals[1:], "transit", (0, 0, 2))
        self.activate("[data-recap-reset]")
        self.state("unread", all_goals, "shop", (3, 2, 2))
        expect(self.page.locator("[data-recap-filter=unread]")).to_be_focused()
        self.board(permission=True)
        assert self.page.evaluate(store) == before and draft.input_value() == MARKER
        self.activate("[data-recap-read=shop]")
        self.state("unread", all_goals[1:], "transit", (2, 1, 2))
        self.loading = True
        self.page.reload(timeout=30000, wait_until="networkidle")
        self.loading = False
        self.state("unread", all_goals, "shop", (3, 2, 2))
        assert MARKER not in self.page.locator("textarea[data-draft]").input_value()
        assert self.page.evaluate(store) == before
        self.board()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--base", help="Use the public site instead of local docs/")
    parser.add_argument("--screenshots", type=Path)
    args = parser.parse_args()
    with site(args.base) as base, sync_playwright() as pw, launch(pw, args.browser) as browser:
        for language in ("zh-Hant", "en"):
            for width in (1280, 320, 390):
                visit = CatchUp(browser, base, language, width)
                try:
                    visit.open(language)
                    visit.exercise(args.screenshots)
                    print(f"{language} · {width}px · {visit.scheme} · three goals, two decisions preserved")
                finally:
                    visit.context.close()


if __name__ == "__main__":
    main()
