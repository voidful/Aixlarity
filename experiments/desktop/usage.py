"""Opt-in and opt-out in the actual desktop screen. No outbound analytics.

The Rust app and a temporary home run locally. Playwright intercepts /api/usage
before the Rust process can see test choices. No account, provider or key.
"""

import argparse
import json
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

from panel import expect, sync_playwright
from recap import desktop, environment

CANARY = "sensitive-private-project"
BOX = ".usage-settings"
CHOICE = ".usage-choice"


def link(service):
    service.stdin.write("link\n")
    service.stdin.flush()
    while line := service.stdout.readline():
        if "link" in (reply := json.loads(line)):
            return reply["link"]
    raise RuntimeError("Desktop did not issue a link")


def run(browser, service, locale, width, output, scenario="owner"):
    ctx = browser.new_context(locale=locale, viewport={"width": width, "height": 740},
                              color_scheme="dark" if width < 500 else "light", reduced_motion="reduce")
    entry = link(service)
    owner = urlsplit(entry).netloc
    seen, errors = [], []
    if scenario == "browser":
        entry = entry.replace("&desktop=yes", "")
    if scenario == "blocked":
        ctx.add_init_script("Object.defineProperty(navigator,'globalPrivacyControl',{value:true});")

    def local(route):
        req = route.request
        target = urlsplit(req.url)
        if target.scheme != "http" or target.netloc != owner:
            errors.append("external request")
            return route.abort()
        if target.path == "/api/usage":
            if target.query or req.method != "POST" or not req.headers.get("authorization", "").startswith("Bearer "):
                errors.append("request must be local and authenticated")
            msg = req.post_data_json
            if CANARY in req.post_data or "project" in msg or "params" in msg:
                errors.append("private data in a category")
            seen.append(msg)
            if scenario == "offline":
                return route.fulfill(json={"ok": False})
            if msg["kind"] == "allow":
                return route.fulfill(json={"ok": True, "permit": "local-test"})
            return route.fulfill(json={"ok": msg.get("permit") == "local-test"})
        if target.path == "/api/call":
            method = req.post_data_json["method"]
            if method == "goals/executors":
                return route.fulfill(json={"result": {"executors": []}})
            if method == "projects/open":
                return route.fulfill(json={"error": CANARY})
            if method not in ("projects/list", "projects/browse", "projects/example",
                              "goals/demo", "goals/list", "goals/files", "goals/view", "goals/sizes"):
                errors.append("unexpected operation " + method)
                return route.abort()
        return route.continue_()

    ctx.route("**/*", local)
    page = ctx.new_page()
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.set_default_timeout(6000)
    page.goto(entry)
    expect(page.locator(".welcome")).to_be_visible()
    assert not seen
    if scenario == "browser":
        expect(page.locator(CHOICE)).to_have_count(0)
        ctx.close()
        assert not errors and not seen
        return
    def open_settings():
        # The desktop workspace groups appearance, language and opt-in
        # under Settings. Older builds display the analytics button directly.
        page.locator(CHOICE).wait_for(state="attached")
        if not page.locator(CHOICE).is_visible():
            menu = page.locator("details.preferences-menu > summary")
            if not menu.is_visible() and page.locator(".nav-more").is_visible():
                page.locator(".nav-more").click()
            menu.click()
        expect(page.locator(CHOICE)).to_be_visible()

    open_settings()
    zh = locale == "zh-TW"
    page.locator(CHOICE).click()
    dialog = page.locator(BOX)
    expect(dialog).to_be_visible()
    expect(dialog.locator("h2")).to_have_text("桌面版使用分析" if zh else "Desktop analytics")
    assert not seen
    if scenario == "blocked":
        expect(dialog.locator(".usage-buttons")).to_have_count(0)
        expect(dialog).to_contain_text("隱私權" if zh else "privacy")
        ctx.close()
        assert not errors and not seen
        return

    def layout(tag):
        assert page.evaluate("""() => {
            const box = document.querySelector('dialog.usage-settings');
            return document.documentElement.scrollWidth <= innerWidth + 1
                && box.scrollWidth <= box.clientWidth + 1 && box.offsetWidth <= innerWidth
                && box.offsetHeight <= innerHeight && [...box.querySelectorAll('button,select')].every(el =>
                    el.scrollWidth <= el.clientWidth + 1 && el.getBoundingClientRect().right <= innerWidth);
        }"""), (locale, width, tag)
        if output:
            page.screenshot(path=output / f"{locale}-{width}-{tag}.png")

    layout("off")
    page.keyboard.press("Escape")
    expect(dialog).to_have_count(0)
    expect(page.locator(CHOICE)).to_be_focused()
    assert not seen
    page.locator(CHOICE).click()
    dialog.get_by_role("button", name="只同意這個視窗" if zh else "Allow for this window").click()
    if scenario == "offline":
        expect(dialog).to_contain_text("無法確認" if zh else "could not be confirmed")
        ctx.close()
        assert len(seen) == 1 and not errors
        return
    expect(dialog.locator(".usage-status")).to_have_attribute("data-active", "true")
    assert seen == [{"kind": "allow", "lang": "zh_tw" if zh else "en"}]
    layout("on")
    if scenario in {"expired", "reloaded", "new_link"}:
        if scenario == "expired":
            # A suspended webview may not run its timer until it is visible.
            with page.expect_response("**/api/usage"):
                page.evaluate("""() => {
                    const wake = Date.now() + 86400000;
                    Date.now = () => wake;
                    document.dispatchEvent(new Event('visibilitychange'));
                }""")
        else:
            if scenario == "reloaded":
                page.reload()
            else:
                with page.expect_response("**/api/enter"):
                    page.goto(link(service))
            expect(dialog).to_have_count(0)
            open_settings()
            page.locator(CHOICE).click()
        expect(dialog.locator(".usage-status")).to_have_attribute("data-active", "false")
        # Some engines skip pagehide requests during teardown. The next
        # page must be off regardless of whether that last stop arrived.
        assert [m["kind"] for m in seen] in ([["allow", "stop"], ["allow"]]
                                              if scenario == "reloaded" else [["allow", "stop"]])
        ctx.close()
        assert not errors
        return
    share = dialog.get_by_role("button", name="分享遇到的問題或需求" if zh else "Share a problem or request")
    share.click()
    expect(dialog.locator("select").first).to_be_focused()
    dialog.locator("select").first.select_option("waiting")
    expect(dialog.locator("[type=submit]")).to_be_disabled()
    dialog.locator("select").last.select_option("progress")
    layout("choices")
    assert all("pain" not in m.get("event", {}) for m in seen)
    dialog.get_by_role("button", name="取消" if zh else "Cancel", exact=True).click()
    share.click()
    for pick in dialog.locator("select").all():
        expect(pick).to_have_value("")
    dialog.locator("select").first.select_option("review")
    dialog.locator("select").last.select_option("handoff")
    dialog.locator("[type=submit]").click()
    expect(dialog.locator(".received")).to_be_visible()
    assert [m["event"] for m in seen[1:]] == [
        {"kind": "need_open"}, {"kind": "need_cancel"},
        {"kind": "need_submit", "pain": "review", "need": "handoff"},
    ], seen
    assert "local-test" not in page.evaluate("JSON.stringify([localStorage,sessionStorage,location.href])")
    page.keyboard.press("Escape")
    expect(dialog).to_have_count(0)
    # Only operation names and booleans cross this boundary. A real error is
    # still visible to the owner, but it must never reach the relay.
    action = """async () => {
        const {call} = await import('/api.js');
        try {await call('projects/open',{path:'sensitive-private-project'},'sensitive-private-project')}
        catch (error) {return error.message}
    }"""
    with page.expect_response("**/api/usage"):
        assert page.evaluate(action) == CANARY
    assert seen[-1]["event"] == {"kind": "operation", "task": "project", "ok": False}
    page.locator(CHOICE).click()
    with page.expect_response("**/api/usage"):
        dialog.get_by_role("button", name="關閉使用分析" if zh else "Turn off analytics").click()
    expect(dialog.locator(".usage-status")).to_have_attribute("data-active", "false")
    assert seen[-1]["kind"] == "stop"
    assert page.evaluate(action) == CANARY
    page.reload()
    open_settings()
    page.locator(CHOICE).click()
    expect(dialog.locator(".usage-status")).to_have_attribute("data-active", "false")
    assert len(seen) == 6
    ctx.close()
    assert not errors, errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/aixlarity"))
    parser.add_argument("--browser", choices=["chromium", "firefox", "webkit"], default="chromium")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.output:
        args.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder, sync_playwright() as pw:
        root = Path(folder)
        with desktop(args.binary.resolve(), environment(root), root) as service, getattr(pw, args.browser).launch() as browser:
            for locale in ["zh-TW", "en"]:
                for width in [320, 390, 768, 1280]:
                    run(browser, service, locale, width, args.output)
                for scenario in ["browser", "blocked", "offline", "expired", "reloaded", "new_link"]:
                    run(browser, service, locale, 768, None, scenario)
    print(args.browser, "20 local desktop flows passed, with all analytics intercepted")


if __name__ == "__main__":
    main()
