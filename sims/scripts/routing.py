"""Recreate the decisions from two independent Sims observations.

Real UI on loopback. Only the preflight, the optional label and the receipt
are simulated here. The separate session_billing test exercises Rust.
No credential is read or written and the local fixture cannot start a goal.
"""
import argparse
import json
import time
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

from dispatch_consent import Lab, server
from lab import preflight

REQUEST = (
    "Let readers filter recipes by the number of servings, ingredients, allergies and preparation time. "
    "Keep the existing search field, selected filters and page position when coming back from a recipe. "
    "Update the query, results list, documentation and keyboard tests together. Cover empty results, "
    "combining filters, tap targets and clearing choices. Keep older bookmarked recipes working when "
    "they have no serving count or ingredient metadata. No paid API."
)
DUMMY = "fake-not-an-api-key"
SUBMIT = ".wish button[type=submit].primary"
EDITOR = ".wish [name=text]"


class Session:
    def __init__(self, base, page, folder):
        self.root = base
        self.page = page
        self.folder = folder
        self.label = "personal"
        self.revision = 2
        self.sent = []
        self.saved = []
        self.errors = []
        self.probes = 0
        page.set_default_timeout(12_000)
        page.on("pageerror", lambda error: self.errors.append(str(error)))
        page.route("**/*", self.route)
        page.goto(base + "#project=/work/Recipe")
        page.locator(".inspector .tool-state.selected").wait_for()
        self.submit = page.locator(SUBMIT)
        self.text = page.locator(EDITOR)

    def route(self, route):
        req = route.request
        if not req.url.startswith(self.root):
            self.errors.append("external request")
            return route.abort()
        if not req.url.endswith("/api/call"):
            return route.continue_()
        data = req.post_data_json
        method = data["method"]
        params = data.get("params") or {}
        if method == "goals/plan":
            assert json.dumps(self.label) not in json.dumps(params) and DUMMY not in json.dumps(params)
            assert "key_use" not in params and "key" not in params
            self.sent.append({key: params.get(key) for key in (
                "funding", "executor", "team", "reviewer", "workers", "budget_usd", "key_revision"
            )})
            return route.fulfill(json={"error": "Local test only"})
        if method not in ("goals/executors", "goals/key"):
            assert DUMMY not in json.dumps(data)
            return route.continue_()
        source = params["funding"]
        if method == "goals/key":
            assert source == "api" and params["executor"] == "gemini"
            assert params["key_revision"] == self.revision
            assert params["key"] == DUMMY
            self.label = params["key_use"]
            self.saved.append(self.label)
            self.revision += 1
        else:
            self.probes += 1
        answer = preflight(source)
        if source == "api":
            google = next(a for a in answer["executors"] if a["id"] == "gemini")
            google.update(key_from="Google", has_key=True)
            answer["key_uses"] = {"gemini": self.label}
        answer["key_revision"] = self.revision
        return route.fulfill(json={"result": answer, "at": int(time.time() * 1_000)})

    def capture(self, name):
        p = self.page
        assert p.evaluate("document.documentElement.scrollWidth <= innerWidth+1"), name
        if p.context.browser.browser_type.name == "chromium":
            p.screenshot(path=self.folder / f"{name}.png")

    def send(self):
        with self.page.expect_request(lambda r: r.url.endswith("/api/call")
                                      and r.post_data_json["method"] == "goals/plan"):
            self.submit.click()
        expect(self.submit).to_be_enabled()
        assert len(self.sent) == 1 and not self.errors
        return self.sent[0]


def client(browser, base, directory):
    page = browser.new_page(viewport={"width": 320, "height": 540}, has_touch=True,
                            locale="en-US", color_scheme="light")
    page.clock.install()
    test = Session(base, page, directory)
    test.text.fill(REQUEST)
    expect(test.submit).to_be_enabled()
    expect(page.locator(".route-preview")).to_contain_text("Codex")
    expect(page.locator(".route-preview")).to_contain_text("4 agents")
    assert not page.locator(".advanced[open]").count()
    test.capture("touch")
    results = {}
    for n, name in [(1, "parallel"), (2, "reviewer"), (0, "executor")]:
        page.locator(".route-preview .step b").nth(n).tap()
        focused = page.evaluate("document.activeElement.name")
        results[f"jump_{name}"] = focused == name
        if name == "parallel" and results[f"jump_{name}"]:
            test.capture("focus")
    assert not test.sent
    page.locator(".limit-readout").tap()
    budget = page.locator(".advanced [name=budget]")
    expect(budget).to_be_focused()
    note = page.locator("#workload-note")
    results["adjacent_explanation"] = note.is_visible() and "API" in note.inner_text() and (
        budget.get_attribute("aria-describedby") == "workload-note"
    )
    test.capture("workload")
    expect(budget).to_have_value("6")
    panel = page.locator(".allocation-reason")
    results["trace_allocation"] = False
    if panel.is_visible():
        panel.locator("summary").tap()
        expect(panel).to_contain_text("Up to 4 agents")
        expect(panel).to_contain_text("US$6.00")
        panel.scroll_into_view_if_needed()
        test.capture("why")
        results["trace_allocation"] = True
    page.locator(".members input[value=claude]").check()
    page.locator("[name=parallel]").fill("2")
    page.locator("[name=agents-claude]").fill("1")
    page.locator("[name=agents-codex]").fill("1")
    page.locator("[name=reviewer]").select_option("antigravity")
    expect(page.locator(".route-preview")).to_contain_text("2 agents")
    expect(page.locator(".route-preview")).to_contain_text("Antigravity")
    # Move the browser clock only. The server fixture will issue a fresh
    # window on the next probe. Missing quota must not be reported as zero.
    page.clock.fast_forward(125_000)
    test.text.fill(REQUEST + " ")
    current = page.locator(".tool-state.selected small")
    expect(current).not_to_contain_text("76%")
    results["expired_distinct"] = "expired" in current.inner_text().lower()
    expect(page.locator(".tools")).to_contain_text("Quota unknown")
    page.locator(".inspector-top").scroll_into_view_if_needed()
    test.capture("expiry")
    page.locator(".inspector .refresh").tap()
    expect(current).to_contain_text("76%")
    assert test.probes >= 2 and not test.saved
    record = test.send()
    results["preserve_client"] = (record["funding"] == "client" and record["executor"] == "codex"
                                  and record["team"] == ["claude"] and record["workers"] == 2
                                  and record["budget_usd"] == 6 and record["reviewer"]["executor"] == "antigravity")
    page.close()
    return results


def billing(browser, base, directory):
    page = browser.new_page(viewport={"width": 854, "height": 534}, locale="zh-TW",
                            color_scheme="dark", device_scale_factor=1.5)
    test = Session(base, page, directory)
    test.text.fill("讓食譜頁支援列印")
    expect(test.submit).to_be_enabled()
    page.locator(".funding button").last.click()
    source = page.locator("#billing-sources")
    expect(source).to_contain_text("Google")
    expect(test.submit).to_be_enabled()
    test.capture("billing")
    change = page.locator("[data-key-for=gemini]")
    results = dict(personal_visible="個人" in source.inner_text(), cancel_safe=False,
                   blocked_during_edit=False, label_changed=False, no_persistence=False, only_explicit_key=False)
    if change.is_visible():
        change.click()
        field = page.locator(".key[data-agent=gemini] input")
        expect(field).to_be_focused()
        field.fill(DUMMY)
        expect(test.submit).to_be_disabled()
        field.press("Escape")
        expect(test.submit).to_be_enabled()
        results["cancel_safe"] = not test.saved and not test.sent and "個人" in change.inner_text()
        change.click()
        expect(field).to_be_focused()
        field.fill(DUMMY)
        page.locator(".key[data-agent=gemini] select").select_option("work")
        test.text.press("Control+Enter")
        expect(test.submit).to_be_disabled()
        results["blocked_during_edit"] = not test.saved and not test.sent
        field.press("Enter")
        expect(change).to_contain_text("工作用")
        expect(test.submit).to_be_enabled()
        results["label_changed"] = test.saved == ["work"] and not test.sent
        expect(field).to_have_count(0)
        change.scroll_into_view_if_needed()
        test.capture("work-key")
        stored = page.evaluate("JSON.stringify([localStorage, sessionStorage])")
        results["no_persistence"] = all(s not in stored for s in (DUMMY, "key_uses", "key_use", "personal", '"work"'))
        record = test.send()
        results["only_explicit_key"] = (record["funding"] == "api" and record["executor"] == "gemini"
                                        and record["key_revision"] == 3 and record["budget_usd"] == 3)
    assert not test.errors
    page.close()
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--ui", type=Path, default=Path("crates/aixlarity-cli/ui"))
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--engines", nargs="+", default=["chromium", "webkit", "firefox"])
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    records = {}
    with server(Lab) as lab, sync_playwright() as pw:
        lab.ui = args.ui.resolve()
        lab.recovered = False
        origin = f"http://127.0.0.1:{lab.server_port}/"
        for engine in args.engines:
            browser = getattr(pw, engine).launch()
            try:
                for run in [client, billing]:
                    name = f"{engine}-{run.__name__}"
                    records[name] = run(browser, origin, args.out)
                    print(name, records[name], flush=True)
            finally:
                browser.close()
    (args.out / "routing.json").write_text(json.dumps(records, indent=2) + "\n")
    raise SystemExit(0 if all(all(row.values()) for row in records.values()) else 1)
