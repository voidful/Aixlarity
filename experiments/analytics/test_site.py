"""Offline contract test. All traffic terminates in this test process.

Use the same three Playwright engines as experiments/try/test_browser.py.
The fixture stream, click events and survey answers never leave this machine.
"""

import argparse
import json
import re
from pathlib import Path
from urllib.parse import parse_qsl, urlsplit

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[2] / "docs"
SITE = "https://aixlarity.com"
COLLECTOR = "https://usage.aixlarity.com"
SECRET = "AIX_LOCAL_9be89"
# A deliberately curious stand-in for a tag. Even after consent it must not
# be able to inspect search terms or form fields in the surrounding page.
TAG = """
let readable = false;
let visitor;
try { readable = !!parent.document.body; } catch {}
const send = args => {
    const [type, key, params] = args;
    if (type === 'get') return args[3](visitor);
    if (type === 'config') visitor = params.client_id;
    if (!['config', 'consent', 'event'].includes(type)) return;
    fetch('https://www.google-analytics.com/g/collect', {
        mode: 'no-cors', method: 'POST',
        body: JSON.stringify({type, key, params, readable, ref: document.referrer})
    });
};
window.dataLayer.forEach(send);
window.dataLayer.push = send;
"""


class Fixture:
    stream = "G-TESTONLY00"

    def __init__(self, browser, dnt=False, unavailable=False):
        self.context = browser.new_context(service_workers="block", reduced_motion="reduce")
        self.context.route("**/*", self.intercept)
        self.errors, self.sent, self.tags = [], [], []
        self.unavailable = unavailable
        self.context.on("weberror", lambda error: self.errors.append(str(error.error)))
        self.context.add_init_script("""
            Object.defineProperty(navigator, 'clipboard', {configurable: true, value: {
                writeText: (() => { let attempts = 0; return async () => {
                    if (!attempts++) throw new Error('blocked by test');
                } })()
            }});
        """)
        if dnt:
            self.context.add_init_script("Object.defineProperty(navigator, 'doNotTrack', {value:'1'});")

    def intercept(self, route):
        req = route.request
        u = urlsplit(req.url)
        if u.netloc == "aixlarity.com":
            path = ROOT / u.path.lstrip("/")
            if path.is_dir():
                path /= "index.html"
            if not path.is_file() or ROOT not in path.resolve().parents:
                return route.fulfill(status=404)
            if path.suffix == ".html":
                html = re.sub('data-usage="[^"]*"', f'data-usage="{self.stream}"', path.read_text())
                return route.fulfill(body=html, content_type="text/html; charset=utf-8")
            if path.suffix in {".mjs", ".js"}:
                return route.fulfill(path=path, content_type="text/javascript")
            return route.fulfill(path=path)
        if u.netloc == "codespaces.new":
            return route.fulfill(body="Local stub", content_type="text/plain")
        if SECRET in req.url + str(req.headers) + (req.post_data or "") or "referer" in req.headers:
            self.errors.append("page content or referrer in third-party traffic")
        if req.url in {COLLECTOR + "/", COLLECTOR + "/usage-frame.js"}:
            path = ROOT.parent / "cloud" / "usage" / "public" / (u.path[1:] or "index.html")
            return route.fulfill(path=path, headers={"Content-Security-Policy": "frame-ancestors " + SITE})
        if u.netloc == "www.googletagmanager.com" and u.query == "id=G-TESTONLY00":
            self.tags.append(req.url)
            return route.abort() if self.unavailable else route.fulfill(body=TAG, content_type="text/javascript")
        if u.netloc == "www.google-analytics.com" and u.path == "/g/collect":
            self.sent.append(json.loads(req.post_data))
            return route.fulfill(status=204)
        self.errors.append("Unexpected external request " + u.netloc)
        return route.abort()

    def load(self, path, width=1280):
        page = self.context.new_page()
        page.set_default_timeout(5000)
        page.set_viewport_size({"width": width, "height": 820})
        page.goto(SITE + path)
        return page

    def events(self, name):
        return [s["params"] for s in self.sent if s["type"] == "event" and s["key"] == name]

    def wait(self, page, name, total=1):
        for _ in range(40):
            if len(self.events(name)) >= total:
                return
            page.wait_for_timeout(50)
        raise AssertionError((name, [m["key"] for m in self.sent], self.errors))

    def check(self):
        self.context.close()
        assert not self.errors, self.errors
        assert all(not e["readable"] and not e["ref"] for e in self.sent)
        for e in self.sent:
            if e["type"] == "config":
                p = e["params"]
                assert p["page_referrer"] == "" and p["send_page_view"] is False
                assert not p["allow_google_signals"] and not p["allow_ad_personalization_signals"]
                assert p["cookie_domain"] == "usage.aixlarity.com" and p["cookie_expires"] == 0
                assert re.fullmatch(r"\d{1,10}\.\d{1,10}", p["client_id"])
                assert int(p["client_id"].split(".")[0]) < 0x80000000
                assert re.fullmatch(r"https://aixlarity.com/([a-z-]+/)*", p["page_location"])
            if e["type"] == "consent":
                for field in ("ad_storage", "ad_user_data", "ad_personalization"):
                    assert e["params"][field] == "denied"


def layouts(page):
    for width in (320, 390, 768, 1024, 1440):
        page.set_viewport_size({"width": width, "height": 820})
        panel = page.locator("#site-usage")
        assert panel.evaluate("""panel => {
            const box = panel.getBoundingClientRect();
            if (panel.scrollWidth > panel.clientWidth + 1 || box.left < 0 || box.right > innerWidth + 1) return false;
            return [...panel.querySelectorAll('button,select')].every(control => {
                const r = control.getBoundingClientRect();
                return !r.width || r.height >= 44 && r.left >= box.left && r.right <= box.right + 1;
            });
        }"""), (width, panel.evaluate("""p => [p, ...p.querySelectorAll('button,select')].map(b => {
            const { left, right, height } = b.getBoundingClientRect();
            return [b.tagName, left, right, height, b.clientWidth, b.scrollWidth];
        })"""))


def exercise(browser, output):
    f = Fixture(browser)
    page = f.load("/?q=" + SECRET + "#" + SECRET)
    allow = page.locator("[data-allow]")
    expect(allow).to_be_visible()
    layouts(page)
    if output:
        page.locator("#site-usage").screenshot(path=output / "zh-choice.png")
        page.set_viewport_size({"width": 375, "height": 820})
        page.locator("#site-usage").screenshot(path=output / "zh-phone-choice.png")
        page.set_viewport_size({"width": 1280, "height": 820})
    page.locator(".view-picker [aria-controls=shot-report]").click()
    page.locator("[data-decline]").click()
    page.reload()
    expect(allow).to_have_text("變更設定")
    allow.click()
    expect(allow).to_have_text("同意")
    assert not f.tags and not f.sent
    allow.click()
    expect(page.locator("[data-open]")).to_be_visible()
    f.wait(page, "page_view")
    assert len(f.tags) == 1 and not f.events("ax_interest")
    page.locator(".view-picker [aria-controls=shot-dispatch]").click()
    f.wait(page, "ax_interest")
    assert f.events("ax_interest")[0]["ax_step"] == "shot-dispatch"
    copy = page.locator("#install .copy-btn").first
    copy.click()
    f.wait(page, "ax_obstacle")
    expect(page.locator("#install .usage-offer")).to_have_count(1)
    copy.click()
    f.wait(page, "ax_recovery")
    assert f.events("ax_recovery")[0]["ax_step"] == "copy_recovered"
    expect(page.locator("#install .usage-offer")).to_have_count(0)
    page.locator("[data-open]").click()
    page.locator("[data-pain]").select_option("waiting")
    page.locator("[data-need]").select_option("quota")
    page.locator("[data-cancel]").click()
    f.wait(page, "ax_need_cancel")
    assert not f.events("ax_need_submit")
    page.locator("[data-open]").click()
    expect(page.locator("[data-pain]")).to_have_value("")
    layouts(page)
    if output:
        page.locator("#site-usage").screenshot(path=output / "zh-wide.png")
    page.locator("[data-pain]").select_option("waiting")
    page.locator("[data-need]").select_option("progress")
    page.locator("[data-questions] button[type=submit]").click()
    f.wait(page, "ax_need_submit")
    assert f.events("ax_need_submit") == [{
        "ax_page": "home", "ax_lang": "zh_tw", "ax_surface": "site",
        "ax_pain": "waiting", "ax_need": "progress", "ax_step": "need.waiting.progress", "send_to": "G-TESTONLY00",
    }]
    assert all("ax_pain" not in s["params"] for s in f.sent if s["key"] != "ax_need_submit")
    second = f.load("/en/faq/", 390)
    expect(second.locator("[data-open]")).to_be_visible()
    second.locator("[data-open]").click()
    layouts(second)
    if output:
        second.set_viewport_size({"width": 320, "height": 810})
        second.locator("#site-usage").screenshot(path=output / "en-narrow.png")
    second.locator("[data-decline]").click()
    expect(page.locator("[data-status]")).to_have_text("網站使用分析已關閉。")
    for tab in (page, second):
        expect(tab.locator("#site-usage iframe")).to_have_count(0)
    page.locator(".view-picker [aria-controls=shot-list]").click()
    assert len(f.events("ax_interest")) == 1
    f.check()


def guides(browser):
    f = Fixture(browser)
    p = f.load("/web-version/")
    p.locator("[data-allow]").click()
    f.wait(p, "page_view")
    repo = p.locator("[data-repository]")
    repo.fill(SECRET)
    repo.press("Enter")
    repo.press("Enter")
    f.wait(p, "ax_obstacle")
    expect(p.locator(".usage-offer")).to_have_count(1)
    p.locator(".usage-offer").click()
    expect(p.locator("[data-pain]")).to_have_value("")
    expect(p.locator("[data-need]")).to_have_value("")
    p.locator("[data-cancel]").click()
    assert not f.events("ax_need_submit")
    repo.fill("test/" + SECRET)
    repo.press("Enter")
    f.wait(p, "ax_recovery")
    expect(p.locator(".usage-offer")).to_have_count(0)
    search = p.locator("#searchInput")
    search.fill(SECRET)
    expect(p.locator(".search-empty")).to_be_visible()
    search.press("Enter")
    f.wait(p, "ax_obstacle", 2)
    assert [e["ax_step"] for e in f.events("ax_obstacle")] == ["repo_invalid", "search_miss"]
    search.fill("手機")
    if p.locator(".search-empty").is_visible():
        search.fill("協作")
    # Hold the destination in this fixture so the emitted event can be observed.
    p.locator("#sidebarNav").evaluate("nav => nav.addEventListener('click', e => e.preventDefault())")
    search.press("Enter")
    f.wait(p, "ax_recovery", 2)
    assert [e["ax_step"] for e in f.events("ax_recovery")] == ["repo_recovered", "search_recovered"]
    p.goto(SITE + "/en/faq/?q=" + SECRET + "#pro")
    f.wait(p, "ax_interest", 2)  # Web guide, then the Pro section.
    assert [e["ax_step"] for e in f.events("ax_interest")] == ["web_help", "plan_help"]
    assert f.events("ax_interest")[-1]["ax_page"] == "faq"
    p.goto(SITE + "/many-agents/")
    f.wait(p, "page_view", 3)
    toggle = p.locator("[data-expand-topics]")
    toggle.click()
    toggle.click()
    p.locator("#waits").click()
    f.wait(p, "ax_interest", 3)
    p.locator("#waits").click()
    p.locator("#waits").click()
    p.locator("#result-review").click()
    f.wait(p, "ax_interest", 4)
    assert [e["ax_step"] for e in f.events("ax_interest")] == [
        "web_help", "plan_help", "waiting_help", "review_help"]
    for url in [SITE + "/en/try/", SITE + "/try/", SITE + "/feedback/index.html", COLLECTOR + "/"]:
        p.goto(url)
        expect(p.locator("[data-usage]")).to_have_count(0)
    assert len(f.tags) == 3
    f.check()


def phone(browser):
    f = Fixture(browser)
    p = f.load("/android/", 375)
    p.locator("[data-allow]").click()
    f.wait(p, "page_view")
    # Treat the three Play links as interests. Keep even fixture navigations
    # away from the group, the store and actual enrollment.
    links = p.locator(".test-steps a[target=_blank]")
    expect(links).to_have_count(3)
    for link in links.all():
        link.evaluate("a => a.addEventListener('click', e => e.preventDefault())")
        link.click()
    f.wait(p, "ax_android_link", 3)
    assert {e["ax_step"] for e in f.events("ax_android_link")} == {"play_group", "play_opt_in", "play_store"}
    p.locator("#mobileMenuBtn").click()
    box = p.locator("#searchInput")
    box.fill(SECRET)
    expect(p.locator(".search-empty")).to_be_visible()
    assert not f.events("ax_obstacle")
    box.press("Enter")
    p.locator(".sidebar-search .usage-offer").click()
    expect(p.locator("#mobileMenuBtn")).to_have_attribute("aria-expanded", "false")
    expect(p.locator("[data-pain]")).to_be_focused()
    p.locator("[data-pain]").select_option("testing")
    p.locator("[data-need]").select_option("testing")
    # A privacy signal must win over remembered consent, including a partly
    # filled form. Do not carry the answers across a reload.
    p.add_init_script("Object.defineProperty(navigator, 'globalPrivacyControl', {value: true});")
    p.reload()
    expect(p.locator("[data-status]")).to_contain_text("隱私權")
    expect(p.locator("#site-usage iframe")).to_have_count(0)
    assert len(f.tags) == 1 and not f.events("ax_need_submit")
    f.check()


def verify_tag(browser, tag_path, stream_id="G-TESTONLY00"):
    """Replay a downloaded public tag. Never forward a request to the network."""
    class Replay(Fixture):
        stream = stream_id

        def intercept(self, route):
            request = route.request
            url = urlsplit(request.url)
            if url.netloc in ("aixlarity.com", "usage.aixlarity.com"):
                return super().intercept(route)
            if SECRET in request.url + str(request.headers) + (request.post_data or "") or "referer" in request.headers:
                self.errors.append("unexpected page data in tag traffic")
            if request.url == "https://www.googletagmanager.com/gtag/js?id=" + self.stream:
                return route.fulfill(path=tag_path, content_type="text/javascript")
            if url.netloc.endswith(".google-analytics.com") and url.path == "/g/collect":
                query = dict(parse_qsl(url.query))
                for line in (request.post_data or "").splitlines() or [""]:
                    self.sent.append({**query, **dict(parse_qsl(line))})
                return route.fulfill(status=204, headers={"Access-Control-Allow-Origin": "*"})
            self.errors.append("unexpected tag destination")
            route.abort()

    f = Replay(browser)
    page = f.load("/en/?q=" + SECRET + "#" + SECRET)
    page.locator("[data-allow]").click()
    page.locator("[data-open]").click()
    page.locator("[data-pain]").select_option("waiting")
    page.locator("[data-need]").select_option("progress")
    page.locator("[data-questions] button[type=submit]").click()
    for _ in range(100):
        if len(f.sent) >= 3:
            break
        page.wait_for_timeout(100)
    for cookie in f.context.cookies():
        if cookie["name"].startswith("_ga"):
            assert cookie["domain"].lstrip(".") == "usage.aixlarity.com" and cookie["expires"] <= 0
    page.locator("[data-decline]").click()
    expect(page.locator("#site-usage iframe")).to_have_count(0)
    assert not any(c["name"].startswith("_ga") for c in f.context.cookies())
    f.context.close()
    assert not f.errors, f.errors
    assert sorted(e.get("en", "") for e in f.sent) == ["ax_need_open", "ax_need_submit", "page_view"]
    for e in f.sent:
        assert e["tid"] == stream_id and e["dl"] == SITE + "/en/" and not e.get("dr")
        assert re.fullmatch(r"\d{1,10}\.\d{1,10}", e["cid"]) and int(e["cid"].split(".")[0]) < 0x80000000
        assert e.get("npa") == "1" and e["ep.ax_page"] == "home" and e["ep.ax_surface"] == "site"
        if e["en"] == "ax_need_submit":
            assert e["ep.ax_pain"] == "waiting" and e["ep.ax_need"] == "progress"
        else:
            assert "ep.ax_pain" not in e and "ep.ax_need" not in e


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", choices=["chromium", "webkit", "firefox"])
    parser.add_argument("--output", type=Path)
    parser.add_argument("--tag-script", type=Path, help="Local gtag.js. No requests leave this fixture.")
    parser.add_argument("--tag-id", default="G-TESTONLY00", help="Public ID matching the local script")
    args = parser.parse_args()
    if not re.fullmatch(r"G-[A-Z0-9]{8,15}", args.tag_id):
        parser.error("Invalid measurement ID")
    if args.output:
        args.output.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as pw:
        browser = getattr(pw, args.engine).launch()
        exercise(browser, args.output)
        guides(browser)
        phone(browser)
        deny = Fixture(browser, dnt=True)
        p = deny.load("/en/")
        expect(p.locator("[data-status]")).to_contain_text("privacy")
        assert not deny.tags and not deny.sent
        deny.check()
        down = Fixture(browser, unavailable=True)
        p = down.load("/en/")
        p.locator("[data-allow]").click()
        expect(p.locator("[data-status]")).to_contain_text("unavailable")
        expect(p.locator("[data-open]")).to_be_hidden()
        assert not down.sent
        down.check()
        if args.tag_script:
            verify_tag(browser, args.tag_script, args.tag_id)
            print(args.engine, "verified locally intercepted Google tag requests")
        browser.close()
    print(args.engine, "passed consent, sandbox, survey, problems, recovery, revocation and blocked tag")


if __name__ == "__main__":
    main()
