"""Offline regression matrix for the desktop helper, 25 products × 20 tasks.

Only the built-in fake executor runs. Program discovery is simulated and the
three-program drafts never start. Each product uses a disposable Git project.
"""

import argparse
import json
import shutil
import tempfile
from pathlib import Path
from time import perf_counter

from panel import (
    AGENTS,
    LIST_VIEW,
    NAMES,
    ROLES,
    Error,
    Visit,
    address,
    expect,
    local_service,
    project,
    require,
    sync_playwright,
)

# A product starts with two independent changes. The final check consumes
# both results. Longer plans branch off the same two roots.
PRODUCTS = [
    ("shop", "Checkout lead", "Add discount codes", "Coupon rules", "Subtotal UI"),
    ("公車", "交通資料分析師", "公車到站提醒", "更新站牌資料", "站牌訂閱介面"),
    ("reader", "Accessibility tester", "Improve keyboard navigation", "Focus order", "Skip links"),
    ("notes", "Offline app maintainer", "Recover offline notes", "Local history", "Merge dialog"),
    ("library", "Librarian", "Import library catalog", "ISBN parser", "Shelf index"),
    ("classes", "Course designer", "Grade homework", "Rubric", "Assignment list"),
    ("warehouse", "Logistics engineer", "Batch inventory audit", "Barcode parser", "Stock ledger"),
    ("發票", "財務系統開發者", "電子發票對帳", "檢查統一編號", "核對金額"),
    ("weather", "Data engineer", "Forecast dashboard", "Weather feed", "Temperature chart"),
    ("docs", "Technical writer", "Publish API changes", "Migration guide", "Example client"),
    ("garden", "IoT engineer", "Track water usage", "Sensor input", "Daily totals"),
    ("sound", "Audio researcher", "Align speech transcripts", "Segment boundaries", "Subtitle preview"),
    ("recipes", "Food editor", "Scale ingredient lists", "Serving size", "Unit conversion"),
    ("travel", "Localizer", "Plan trips across time zones", "Zone lookup", "Date formatter"),
    ("街區", "社群志工", "無障礙步道地圖", "標示坡度", "顯示電梯位置"),
    ("issues", "Open source maintainer", "Triage duplicates", "Issue search", "Label picker"),
    ("photos", "Mobile developer", "Export photo albums", "Metadata filter", "Zip packaging"),
    ("shows", "Events coordinator", "Seat reservations", "Availability map", "Seat selector"),
    ("sports", "Sports statistician", "League standings", "Score import", "Tie breakers"),
    ("dashboard", "Platform engineer", "Show build failures", "Job status", "Alert history"),
    ("game", "Game designer", "Save level progress", "Level schema", "Checkpoint dialog"),
    ("新聞", "新聞編輯", "整合即時新聞", "彙整稿件", "標記來源"),
    ("devices", "Release manager", "Ship desktop updates", "Version manifest", "Rollback guide"),
    ("catalog", "Search engineer", "Rank search results", "Query parser", "Facet counts"),
    ("archive", "Museum curator", "Browse oral histories", "Speaker index", "Audio chapters"),
]

CASES = [
    "trace a prerequisite to its scope",
    "recover from empty search using the keyboard",
    "hold and release one provider's tickets",
    "prioritize two branches then clear priority",
    "annotate part of the plan without dispatching",
    "transfer a provider's tickets to a peer",
    "pause and restore one provider's budget",
    "adjust concurrency and overall budget",
    "remove a prerequisite then undo the cascade",
    "withdraw a team instruction",
    "block self-review then choose another model",
    "retry a lost hold request",
    "pause active work and resume",
    "deny a command with guidance",
    "answer grouped permissions separately",
    "retry a false completion after a failed check",
    "detect an out-of-scope write",
    "withdraw a shared finding",
    "review the integrated source and cite a line",
    "apply and undo while keeping an unrelated edit",
]

TEAM = ".views button[data-view=team]"


class Replay(Visit):
    def __init__(self, page, product, case, folder, baseline):
        super().__init__(page, product % len(ROLES), case, folder)
        self.number = product
        self.label, _, self.title, self.left, self.right = PRODUCTS[product]
        self.commands = []
        self.reviewed_versions = None
        self.scripted = case >= 12
        self.lost = False
        self.baseline = baseline
        self.spec = self.fixture()
        self.import_times = {"request": None, "response": None, "displayed": None}
        self.import_start = None
        page.on("response", self.receive_plan)

    def mark(self, stage):
        if self.import_start is not None:
            self.import_times[stage] = round((perf_counter() - self.import_start) * 1000)

    def receive_plan(self, response):
        # Timings belong in the test log only. No payloads, local paths, goal
        # IDs or authorisation headers are needed to diagnose a delayed plan.
        if not response.url.endswith("/api/call"):
            return
        method = response.request.post_data_json.get("method")
        if method == "goals/create":
            self.mark("response")
        elif method == "goals/specs" and self.journey == 8:
            self.reviewed_versions = response

    def path(self, key):
        return f"{key}/{self.label}.txt"

    def fixture(self):
        case = self.journey
        workers = 2 + self.number % 3
        spec = {"title": self.title, "tickets": [], "limits": {"workers": workers, "tries": 1}}
        if self.scripted:
            spec["executor"] = "fake"
        else:
            spec.update(executor=self.lead, team=[a for a in AGENTS if a != self.lead])
            spec["limits"].update(budget_usd=12, quotas={a: {"usd": 4, "workers": 2} for a in AGENTS})
        titles = [self.left, self.right, f"{self.label} acceptance"]
        if not self.scripted:
            titles += [
                f"{self.label} regression {i}" for i in range(30 if case == 1 else 2 + self.number % 5)
            ]
        for i, title in enumerate(titles):
            key = f"part{i}"
            path = self.path(key)
            depends = [] if i < 2 else ["part0", "part1"] if i == 2 else [f"part{i % 2}"]
            if case == 1 and i > 2:
                depends = ["part0"]
            ticket = {
                "id": key,
                "title": title,
                "depends_on": depends,
                "mandate": {"write": [path]},
                "instructions": f"{title} – {self.title}",
                "checks": [{"name": "delivery", "run": f"test -s {path}"}],
            }
            if not self.scripted:
                ticket["executor"] = [
                    self.lead,
                    self.peer,
                    next(a for a in AGENTS if a not in (self.lead, self.peer)),
                ][i % 3]
            else:
                script = [f"write {path} {title}"]
                if case == 12 and i < 2:
                    script.append("sleep 1800")
                if (case == 13 and i == 0) or (case == 14 and i < 2):
                    # FakeExecutor asks for this string but never executes it.
                    script.insert(0, "ask rm -rf build")
                if case == 15 and i == 0:
                    script = [f"write {path} incorrect", "claim Complete", f"[again] write {path} {title}"]
                    ticket["checks"][0]["run"] = f"grep -F '{title}' {path}"
                if case == 16 and i == 0:
                    script.append("write forbidden.txt outside")
                if case == 17 and i == 0:
                    script.append(f"claim Found [{path}]: Review {self.label} inputs.")
                if i == 2:
                    for prior in depends:
                        ticket["checks"].append({"name": prior, "run": f"test -s {self.path(prior)}"})
                ticket["instructions"] = "\n".join(script)
            spec["tickets"].append(ticket)
        return spec

    def serve(self, route):
        body = route.request.post_data_json
        method, params = body["method"], body["params"]
        if method == "goals/executors":
            offers = [{"id": a, "models": ["small", "large"], "version": "test"} for a in AGENTS]
            return route.fulfill(json={"result": {"executors": [*offers, {"id": "fake", "models": []}]}})
        if method == "goals/create" and json.loads(params["json"]) == self.spec:
            self.mark("request")
            return route.continue_()
        if method == "goals/command":
            cmd = params["command"]
            verb = cmd["do"]
            self.commands.append(cmd)
            if verb == "hold" and self.journey == 11 and not self.lost:
                self.lost = True
                return route.abort()
            if (self.journey == 8 and not self.scripted and verb == "selected"
                    and cmd.get("action") == "remove" and cmd.get("versions")):
                return route.continue_()
            if verb in (
                {"answer", "retry", "resolve_failures", "mode", "forget"}
                if self.scripted
                else {"first", "hold", "edit", "revise", "adjust_quotas", "workers", "budget", "say", "unsay"}
            ):
                return route.continue_()
        elif method in {
            "goals/recap",
            "goals/recap_seen",
            "goals/instruction_issues",
            "projects/list",
            "goals/list",
            "goals/files",
            "goals/sizes",
            "goals/view",
            "goals/preview_quotas",
            "goals/agents",
            "goals/specs",
            "goals/change_recorded",
            "goals/dossier",
            "goals/ticket_diff",
            "goals/accept",
            "goals/undo",
            "goals/diff",
            "goals/changed_text",
            "goals/folders",
            "goals/findings",
        }:
            return route.continue_()
        self.errors.append("unexpected service: " + method)
        return route.abort()

    def begin(self, link, locale):
        p = self.page
        p.goto(link)
        expect(p.locator("html")).to_have_attribute("lang", "zh-Hant" if locale == "zh-TW" else "en")
        # The sizes of previous goals arrive separately and insert a line
        # above the import control. Start the fixture once that list is ready.
        expect(p.locator(".members")).to_be_visible()
        if p.locator(".start .goals").count():
            expect(p.locator(".start .goals + p.dim")).to_be_visible(timeout=10000)
        p.locator("details:has(textarea[name=json]) > summary").click()
        p.fill("textarea[name=json]", json.dumps(self.spec, ensure_ascii=False))
        self.import_start = perf_counter()
        p.click("form:has(textarea[name=json]) button[type=submit]")
        expect(p.locator(".head h1")).to_have_text(self.title)
        self.mark("displayed")
        expect(p.locator(".buttons.last .primary")).to_be_enabled()
        if self.scripted:
            p.click(".buttons.last .primary")
        else:
            expect(p.locator(".assignment:enabled")).to_have_count(3)
            expect(p.locator(".quota-card")).to_have_count(3)
            if not self.baseline:
                self.team()

    def team(self):
        p, case = self.page, self.journey
        tickets = self.spec["tickets"]
        p.click(TEAM)
        cards = p.locator(".coordination .handoff")
        first = p.locator('.handoff[data-index="0"]')
        expect(p.locator(".team-summary-counts b")).to_have_text([str(len(tickets) - 2), "0", "0"])
        expect(first.locator(".owner")).to_contain_text(NAMES[self.lead])
        if case in (0, 1, 8):
            first.locator(".downstream").click()
            children = first.locator(".dependents")
            expected = [t["title"] for t in tickets if "part0" in t["depends_on"]]
            if case == 1:
                p.click(".team-more")
                expect(cards).to_have_count(len(tickets))
                children.locator("button.link").click()
            expect(children.locator("button > span")).to_have_text(expected)
            children.locator("button").first.click()
            expect(p.locator(".drawer h2")).to_have_text(tickets[2]["title"])
            expect(p.locator('.handoff[data-index="2"] .incoming button')).to_have_count(2)
            p.keyboard.press("Escape")
            expect(p.locator(".drawer")).to_have_count(0)
        elif case in (2, 3, 4, 5):
            first.locator("button.inspect").click()
            expect(p.locator(".drawer h2")).to_have_text(self.left)
            p.keyboard.press("Escape")
            expect(p.locator(".drawer")).to_have_count(0)
            p.fill(".filter", self.peer)
            expect(cards).to_have_count(sum(t["executor"] == self.peer for t in tickets))
            p.keyboard.press("Escape")
            expect(cards).to_have_count(len(tickets))
        else:
            latest = p.locator(".team-heading .group button:last-child")
            latest.click()
            expect(latest).to_have_attribute("aria-pressed", "true")
            expect(cards).to_have_count(len(tickets))

    def spotlight(self):
        if self.baseline:
            return
        p = self.page
        p.click(".side .focus-team")
        expect(p.locator(".handoff.expanded .inspect")).to_be_focused()
        expect(p.locator(".dependents button > span")).to_have_text(self.spec["tickets"][2]["title"])
        expect(p.locator(".team-summary-counts b")).to_have_text(["1", "0", "0"])

    def draft(self):
        p, case = self.page, self.journey
        tickets = self.spec["tickets"]
        peer = p.locator(".assignment").filter(has_text=NAMES[self.peer])
        n_peer = sum(t["executor"] == self.peer for t in tickets)
        toolbar = p.locator(".acts")
        rows = p.locator(".list .line")

        def action(en, zh):
            toolbar.get_by_role("button", name=zh if self.zh else en, exact=True).click()

        if case == 0:
            p.click(LIST_VIEW)
            p.locator(".later .what button").filter(has_text=tickets[2]["title"]).click()
            expect(p.locator(".drawer .terms button")).to_have_count(2)
            p.locator(".drawer .terms button").filter(has_text=self.left).click()
            expect(p.locator(".drawer h2")).to_have_text(self.left)
            expect(p.locator(".drawer .terms")).to_contain_text(self.path("part0"))
        elif case == 1:
            p.click(LIST_VIEW)
            p.keyboard.press("/")
            expect(p.locator(".filter")).to_be_focused()
            p.keyboard.insert_text("does-not-exist")
            expect(p.locator(".list > p.dim")).to_be_visible()
            p.keyboard.press("Escape")
            # The list only mounts rows near the viewport.
            expect(p.locator(".list")).to_have_attribute("aria-rowcount", str(len(tickets) + 1))
            p.keyboard.press("/")
            p.keyboard.insert_text(self.peer)
            expect(p.locator(".list")).to_have_attribute("aria-rowcount", str(n_peer + 1))
            p.keyboard.press("Tab")
            expect(p.locator(".views button.link")).to_be_focused()
            p.keyboard.press("Enter")
            expect(peer).to_have_attribute("aria-pressed", "true")
        elif case in (2, 11):
            p.click(LIST_VIEW)
            peer.click()
            action("Hold", "暫緩")
            if case == 11:
                expect(p.locator(".strip.bad")).to_be_visible()
                expect(p.locator(".line.held")).to_have_count(0)
                action("Hold", "暫緩")
                expect(p.locator(".strip.bad")).to_have_count(0)
            expect(p.locator(".line.held.selected")).to_have_count(n_peer)
            if not self.baseline:
                expect(p.locator(".list section.held .line.held.selected")).to_have_count(n_peer)
            action("Let go on", "繼續做")
            expect(p.locator(".line.held")).to_have_count(0)
            if not self.baseline:
                expect(p.locator(".list section.held")).to_have_count(0)
            require(self.commands[-1]["on"] is False, "hold was not released")
        elif case == 3:
            p.click(LIST_VIEW)
            p.check(".next header input")
            expect(p.locator(".line.selected")).to_have_count(2)
            action("Do first", "優先做")
            expect(p.locator(".line.selected i.first")).to_have_count(2)
            action("Not first", "取消優先")
            expect(p.locator(".line i.first")).to_have_count(0)
        elif case == 4:
            peer.click()
            note = f"Preserve {self.label} compatibility."
            p.fill(".box textarea", note)
            p.locator(".box button[type=submit]").first.click()
            p.click(".speak .opens")
            expect(p.locator(".popover .words")).to_contain_text(self.right)
            expect(p.locator(".popover .words")).to_contain_text(note)
            p.click(".words .link")
            expect(p.locator(".words li")).to_have_count(0)
            require(not self.commands, "remark dispatched without approval")
        elif case == 5:
            peer.click()
            action("Agent", "代理")
            p.locator(".popover .models button").filter(has_text=NAMES[self.lead]).last.click()
            p.click(".popover .primary")
            expect(peer).to_be_disabled()
            p.click(LIST_VIEW)
            expect(p.locator(".line.selected .maker").filter(has_text=NAMES[self.lead])).to_have_count(n_peer)
        elif case == 6:
            card = p.locator(".quota-card").filter(has_text=NAMES[self.peer])
            p.click(".quota-editor summary")
            for amount in (0, 6):
                p.fill(f".quota-editor [name=usd-{self.peer}]", str(amount))
                p.click(".quota-editor button[type=submit]")
                expect(card.locator(".warn")).to_have_count(int(amount == 0))
                expect(card.locator("small").first).to_contain_text(f"${amount}.00")
                slash = "／" if self.zh else "/"
                expect(card.locator("strong")).to_contain_text(str(int(bool(amount))) + slash)
        elif case == 7:
            p.fill(".at-once input[name=workers]", "1")
            p.click(".at-once button")
            expect(p.locator(".dial.agents strong")).to_have_text("1")
            p.fill(".side input[name=usd]", "8")
            p.click(".side form.limit:has([name=usd]) button")
            expect(p.locator(".dial.money")).to_contain_text("$8.00")
            p.reload()
            expect(p.locator(".at-once input[name=workers]")).to_have_value("1")
            expect(p.locator(".side input[name=usd]")).to_have_value("8")
        elif case == 8:
            p.click(LIST_VIEW)
            p.locator(".what button").filter(has_text=self.left).click()
            toolbar.get_by_role("button", name="移除" if self.zh else "Remove").click()
            expected = {t["id"] for t in tickets if t["id"] == "part0" or "part0" in t["depends_on"]}
            expect(toolbar.locator(".popover button.primary")).to_contain_text(str(len(expected)))
            toolbar.locator(".popover button.primary").click()
            expect(rows).to_have_count(len(tickets) - len(expected))
            removed = self.commands[-1]
            if removed["do"] == "selected":
                versions = removed["versions"]
                # An untouched draft starts at revision zero. Compare the
                # exact versions with the last read from the local service.
                require(self.reviewed_versions is not None, "Missing removal preview")
                seen = self.reviewed_versions.json()["result"]["versions"]
                require(removed["action"] == "remove" and len(versions) == len(expected)
                        and versions == seen
                        and {v["ticket"] for v in versions} == expected, "wrong versioned removal")
            else:
                require(set(removed["edit"]["remove"]) == expected, "wrong cascade on an older version")
            p.click(".toast button:not(.close)")
            expect(rows).to_have_count(len(tickets))
            p.locator(".what button").filter(has_text=tickets[2]["title"]).click()
            expect(p.locator(".drawer .terms button")).to_have_count(2)
        elif case == 9:
            p.click(".speak .group button:last-child")
            expect(p.locator(".speak .group button:last-child")).to_have_attribute("aria-pressed", "true")
            note = f"Do not change {self.label} history."
            p.fill(".box textarea", note)
            p.click(".box .primary")
            p.click(".speak .opens")
            expect(p.locator(".popover .words")).to_contain_text(note)
            p.click(".words .link")
            expect(p.locator(".speak .opens")).to_have_count(0)
            require([c["do"] for c in self.commands] == ["say", "unsay"], "guidance lifecycle")
        elif case == 10:
            p.click(".head button.back")
            p.fill(".wish textarea[name=text]", self.title)
            fields = p.locator(".wish .fields select")
            fields.nth(0).select_option(self.lead)
            fields.nth(3).select_option(self.lead)
            fields.nth(1).select_option("small")
            fields.nth(4).select_option("small")
            submit = p.locator(".wish button.primary[type=submit]")
            expect(submit).to_be_disabled()
            expect(p.locator(".peer [role=alert]")).to_be_visible()
            fields.nth(4).select_option("large")
            expect(submit).to_be_enabled()
            require(not self.commands, "reviewer launched without approval")

    def catch_up(self):
        """Review the same work, including failures which the board already resolved."""
        p, case = self.page, self.journey
        if not self.scripted:
            expect(p.locator("#recap-open")).to_have_count(0)
            return "draft"
        before = list(self.commands)
        p.click("#recap-open")
        expect(p.locator("#recap-seen")).to_be_visible()
        recap = p.locator("#recap")
        expect(recap).to_have_attribute("data-after", "0")
        filters = recap.locator(".recap-filters button")

        def check_title():
            # Older helpers displayed only the title. When IDs are present,
            # require the matching ticket's exact ID, even for duplicate titles.
            title = recap.locator("[data-recap-ticket=part0] strong")
            expect(title).to_be_visible()
            suffix = " part0" if title.locator(".recap-id").count() else ""
            expect(title).to_have_text(self.left + suffix)

        if case in (15, 16):
            filters.nth(1).click()
            expect(recap.locator("li button")).to_have_count(1)
            check_title()
            if case == 16:
                # Reading about a violation must not approve or retry the work.
                p.click("#recap-seen")
                expect(p.locator(".decision.look")).to_contain_text("forbidden.txt")
                require(self.commands == before, "the recap issued a command")
                return "blocked"
        filters.nth(3).click()
        expect(recap.locator("li button")).to_have_count(3)
        check_title()
        shown = recap.get_attribute("data-through")
        p.click("#recap-seen")
        expect(recap).to_have_count(0)
        p.click("#recap-open")
        # A command such as withdrawing a finding can finish after the first
        # snapshot. Its record must stay after the receipt, never be swallowed.
        expect(recap).to_have_attribute("data-after", shown)
        through = int(recap.get_attribute("data-through"))
        require(through >= int(shown), "the goal moved backwards")
        expect(recap.locator("#recap-seen")).to_have_count(int(through > int(shown)))
        expect(recap.locator("li")).to_have_count(0)
        p.keyboard.press("Escape")
        require(self.commands == before, "the recap issued a command")
        return "recovered" if case == 15 else "integrated"

    def execute(self):
        p, case = self.page, self.journey
        done = p.locator(".decision.accept")
        if case == 12:
            expect(p.locator(".legend button:has(.working) b")).to_have_text("2")
            p.click(".steer > button")
            expect(p.locator(".dials > button.primary")).to_be_visible()
            self.spotlight()
            p.click(".dials > button.primary")
            expect(done).to_be_visible(timeout=12000)
            require([c["mode"] for c in self.commands] == ["running", "paused", "running"], "mode history")
        elif case in (13, 14):
            card = p.locator(".decision.approve")
            expect(card).to_contain_text("rm -rf build")
            self.spotlight()
            if case == 14:
                expect(card.locator(".which input")).to_have_count(2)
                # An approval arriving after its peer stays unchecked. Either
                # can be the late one. Explicitly choose what may be allowed,
                # even if the earlier request was the one we want to deny.
                before = list(self.commands)
                left = card.locator(".which").filter(has_text=self.left).locator("input")
                right = card.locator(".which").filter(has_text=self.right).locator("input")
                allow = card.locator("[data-key=y]")
                right.uncheck()
                left.uncheck()
                expect(allow).to_be_disabled()
                require(self.commands == before, "clearing the batch issued a command")
                left.check()
                expect(right).not_to_be_checked()
                expect(card.locator(".which input:checked")).to_have_count(1)
                allow.click()
                expect(card.locator(".which")).to_have_count(1)
                expect(card.locator(".which")).to_contain_text(self.right)
                require(
                    len(self.commands) == len(before) + 1
                    and self.commands[-1]["ticket"] == "part0" and self.commands[-1]["allowed"],
                    "included an unchecked approval",
                )
                remaining = card.locator(".which input")
                expect(remaining).not_to_be_checked()
                remaining.check()
            card.locator("[data-key=n]").click()
            note = f"Keep {self.label} files"
            card.locator("input[name=note]").fill(note)
            card.locator("form button.primary").click()
            expect(done).to_be_visible(timeout=9000)
            last = self.commands[-1]
            if case == 14:
                require(len(self.commands) == len(before) + 2, "unexpected extra answer")
            require(
                not last["allowed"]
                and last["note"] == note
                and last["ticket"] == ("part1" if case == 14 else "part0"),
                "refusal not scoped",
            )
        elif case in (15, 16):
            stuck = p.locator(".decision.look")
            expect(stuck).to_contain_text(self.left)
            self.spotlight()
            expect(p.locator(".legend button:has(.waiting) b")).to_have_text("1")
            expect(done).to_have_count(0)
            if case == 15:
                stuck.locator(".which button").click()
                expect(p.locator(".drawer .proof .failed")).to_contain_text("delivery")
                stuck.locator("input[name=note]").fill(f"Check {self.label} output.")
                stuck.locator("button.primary").click()
                expect(done).to_be_visible(timeout=9000)
            else:
                expect(stuck).to_contain_text("forbidden.txt")
                require(not (self.folder / "forbidden.txt").exists(), "escaped worktree")
        else:
            expect(done).to_be_visible(timeout=9000)
            if not self.baseline:
                p.click(TEAM)
                expect(p.locator(".handoff .swatch.integrated")).to_have_count(3)
                expect(p.locator(".team-summary-counts b")).to_have_text(["0", "0", "0"])
            if case == 17:
                p.click(".dial.findings button.opens")
                expect(p.locator("ul.findings")).to_contain_text(f"Review {self.label} inputs.")
                p.click("ul.findings button.link")
                expect(p.locator(".dial.findings")).to_have_count(0)
                require(self.commands[-1]["do"] == "forget", "finding still shared")
            else:
                done.locator(".buttons button.primary").click()
                path = self.path("part0")
                p.locator(".result nav button").filter(has_text=path).click()
                expect(p.locator(".result .diff")).to_contain_text(self.left)
                if case == 18:
                    p.click(".source-tabs button:last-of-type")
                    expect(p.locator(".source")).to_contain_text(self.left)
                    p.click(".source .at button")
                    expect(p.locator(".desk textarea")).to_have_value(path + ":1 ")
                else:
                    readme = self.folder / "README.md"
                    edit = f"Draft: {self.title}"
                    readme.write_text(edit)
                    done.locator(".buttons button.primary").click()
                    undo = p.locator("aside.side > div > .buttons button").first
                    expect(undo).to_be_visible()
                    for t in self.spec["tickets"]:
                        require(
                            (self.folder / self.path(t["id"])).read_text().strip() == t["title"],
                            "integrated file missing",
                        )
                    undo.click()
                    expect(done).to_be_visible()
                    require(readme.read_text() == edit, "undo lost a local edit")
        require(
            not any((self.folder / self.path(t["id"])).exists() for t in self.spec["tickets"]),
            "project changed without acceptance or remained changed after undo",
        )


def cohort(browser, binary, number, cases, baseline, recap=False, timings=False):
    label, role, title, *_ = PRODUCTS[number]
    with tempfile.TemporaryDirectory(prefix="aix500-") as directory:
        root = Path(directory).resolve()
        home = root / "home"
        home.mkdir()
        env = {
            "HOME": str(home),
            "SHELL": "/bin/sh",
            "TMPDIR": str(root),
            "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
            "LANG": "en_US.UTF-8",
        }
        folder, command, _ = project(root, label, binary, env)
        command(binary, "trust", "set", "trusted", folder)
        process = local_service(binary, env, root)
        try:
            for j in cases:
                locale = ("zh-TW", "en-US", "zh-TW", "ja-JP", "en-GB")[(number + j) % 5]
                width = (1024, 1152, 1280, 1440, 1600)[(number + 3 * j) % 5]
                theme = ("dark", "light")[(number + j // 2) % 2]
                motion = ("reduce", "no-preference")[(number // 2 + j) % 2]
                ctx = browser.new_context(
                    locale=locale,
                    color_scheme=theme,
                    reduced_motion=motion,
                    viewport={"width": width, "height": 768 if width < 1280 else 900},
                )
                page = ctx.new_page()
                r = Replay(page, number, j, folder, baseline)
                r.zh = locale == "zh-TW"
                result = {
                    "product": label,
                    "role": role,
                    "goal": title,
                    "case": j,
                    "task": CASES[j],
                    "locale": locale,
                    "width": width,
                    "theme": theme,
                    "motion": motion,
                    "team_view": not baseline,
                }
                try:
                    r.begin(address(process, folder, None), locale)
                    if recap and not r.scripted:
                        result["recap"] = r.catch_up()
                    r.execute() if r.scripted else r.draft()
                    if recap and r.scripted:
                        result["recap"] = r.catch_up()
                    r.layout()
                    require(not r.errors, str(r.errors))
                    result["passed"] = True
                except (AssertionError, Error, OSError) as e:
                    result.update(passed=False, reason=str(e)[:220], errors=r.errors)
                    print(f"{number}.{j} failed: {str(e)[:1500]} {r.errors}", flush=True)

                finally:
                    if timings or not result.get("passed"):
                        print("import-ms", json.dumps({"product": number, "case": j, **r.import_times}), flush=True)
                    ctx.close()
                yield result
        finally:
            process.stdin.close()
            process.wait(15)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--start", type=int, default=0)
    parser.add_argument("--end", type=int, default=len(PRODUCTS))
    parser.add_argument("--cases", nargs="+", type=int, choices=range(len(CASES)), default=range(len(CASES)))
    parser.add_argument("--baseline", action="store_true", help="skip team view on the 0.4.0 helper")
    parser.add_argument("--recap", action="store_true", help="also verify Catch up on 0.6.0 and later")
    parser.add_argument("--timings", action="store_true", help="print elapsed import milestones without changing the result file")
    args = parser.parse_args()
    if not 0 <= args.start < args.end <= len(PRODUCTS) or len(set(args.cases)) != len(args.cases):
        parser.error("Choose a nonempty range of products and distinct task numbers.")
    binary = args.binary.resolve(strict=True)
    chrome = shutil.which("chromium") or shutil.which("google-chrome")
    mac = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    results = []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=mac if mac.is_file() else chrome)
        for n in range(args.start, args.end):
            results.extend(cohort(browser, binary, n, args.cases, args.baseline, args.recap, args.timings))
            print(f"{sum(r['passed'] for r in results)}/{len(results)} verified", flush=True)
            args.output.write_text(
                "[\n" + ",\n".join(json.dumps(row, ensure_ascii=False) for row in results) + "\n]\n"
            )
        browser.close()
    return 0 if all(r["passed"] for r in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
