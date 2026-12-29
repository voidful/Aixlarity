"""Check the published layouts and invitation downloads using a temporary browser.

Run next to test_browser.py. The local default serves only the built docs tree.
The study form is never filled in, and no real clipboard permission is needed.
"""

import argparse
from urllib.parse import urlsplit
from xml.etree import ElementTree

from playwright.sync_api import expect, sync_playwright
from test_browser import DOCS, launch, site

# Test both sides of the two breakpoints where the article gutters change.
WIDTHS = (320, 390, 720, 920, 921, 1024, 1180, 1181, 1280, 1440)


def check_layout(page, width):
    page.set_viewport_size({"width": width, "height": 812})
    # Smooth motion is disabled. Wait for the page's scroll handler and layout.
    errors = page.evaluate("""async () => {
        scrollTo(0, document.documentElement.scrollHeight);
        await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
        const errors = [];
        if (document.documentElement.scrollWidth > innerWidth + 1) errors.push('page too wide');
        for (const btn of document.querySelectorAll('#backToTop, .invite-actions .btn, .invite-message .copy-btn, .test-steps .btn')) {
            if (!btn.getClientRects().length || getComputedStyle(btn).visibility === 'hidden') continue;
            const b = btn.getBoundingClientRect();
            if (b.width < 43.9 || b.height < 43.9 || b.right > innerWidth + .5 || b.left < -.5)
                errors.push(btn.outerHTML.slice(0, 120));
            if (btn.id !== 'backToTop') continue;
            if (document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2) !== btn)
                errors.push('back button covered');
            for (const node of document.querySelectorAll('.content-body, .chapter-nav')) {
                const r = node.getBoundingClientRect();
                if (b.left < r.right && b.right > r.left && b.top < r.bottom && b.bottom > r.top)
                    errors.push('overlaps ' + node.className);
            }
        }
        return errors;
    }""")
    assert not errors, (page.url, width, errors)


def invitation(page, base, language, prefix, other):
    url = base + prefix + "participate/"
    expected = "aixlarity-invite-" + language + ".pdf"
    page.goto(url + "#invite")
    button = page.locator(".invite-message .copy-btn")
    message = page.locator(".invite-message code").text_content()
    assert message.strip().endswith("https://aixlarity.com" + prefix + "participate/")
    sheet = "worksheet-" + language + ".html"
    with page.expect_download() as saved:
        page.locator(f'a[download][href="/feedback/{sheet}"]').click()
    assert saved.value.suggested_filename == sheet
    assert saved.value.path().read_bytes() == (DOCS / "feedback" / sheet).read_bytes()
    for width in (320, 390, 1024, 1280):
        page.set_viewport_size({"width": width, "height": 812})
        with page.expect_download() as pending:
            page.locator(".invite-actions a[download]").click()
        download = pending.value
        assert download.suggested_filename == expected
        assert download.path().read_bytes() == (DOCS / "assets" / expected).read_bytes()
        # A download can leave the document near the top. Exercise the real
        # scroll condition that makes this button visible before pressing it.
        page.evaluate("window.scrollTo(0, document.documentElement.scrollHeight)")
        top = page.locator("#backToTop")
        expect(top).to_be_visible()
        expect(top).to_be_in_viewport()
        top.press("Enter")
        expect(page.locator("#mainContent")).to_be_focused()
        page.wait_for_function("window.scrollY < 1")
    # Simulate both clipboard outcomes without overwriting the visitor's clipboard.
    page.set_viewport_size({"width": 320, "height": 812})
    page.evaluate("""Object.defineProperty(navigator, 'clipboard', {value: {
        writeText: async text => { window.copied = text; }
    }})""")
    button.press("Enter")
    assert page.evaluate("window.copied") == message
    page.evaluate("() => { navigator.clipboard.writeText = async () => { throw Error('denied'); }; }")
    expect(button).to_be_enabled()
    button.press("Enter")
    expect(button).to_have_text("Copy manually" if language == "en" else "請手動複製")
    assert page.evaluate("window.getSelection().toString()") == message
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth + 1")
    page.locator(".invite-actions a[hreflang]").click()
    expect(page.locator("#invite")).to_be_in_viewport()
    assert page.url == base + other + "participate/#invite"


def android_test(page, base, language, prefix, other):
    # No sign-in, auto-enrollment or outgoing requests to the stores. Follow
    # the same three external destinations a tester can choose without JS.
    path = prefix + "android/"
    page.goto(base + prefix + "#mobile")
    page.locator(f'#mobile a[href="{path}"]').click()
    assert page.url == base + path
    steps = page.locator(".test-steps a")
    expected = [
        "https://groups.google.com/g/aixlarity-android-test/about?hl=" + language,
        "https://play.google.com/apps/testing/ai.aixlarity.mobile",
        "https://play.google.com/store/apps/details?id=ai.aixlarity.mobile",
    ]
    assert steps.evaluate_all("links => links.map(a => a.href)") == expected
    for step in steps.all():
        assert step.get_attribute("target") == "_blank"
        assert "noreferrer" in step.get_attribute("rel")
        step.focus()
        expect(step).to_be_focused()
    for suffix in ("png", "pdf"):
        filename = f"android-test-{language}.{suffix}"
        with page.expect_download() as pending:
            page.locator(f'.invite-actions a[download][href="/assets/{filename}"]').press("Enter")
        download = pending.value
        assert download.suggested_filename == filename
        assert download.path().read_bytes() == (DOCS / "assets" / filename).read_bytes()
    message = page.locator(".invite-message code").text_content()
    assert "14" in message and message.endswith("https://aixlarity.com" + path)
    page.evaluate("""Object.defineProperty(navigator, 'clipboard', {value: {
        writeText: async text => { window.copied = text; }
    }})""")
    page.locator(".invite-message .copy-btn").press("Enter")
    assert page.evaluate("window.copied") == message
    page.locator(".invite-actions a[hreflang]").click()
    expect(page.locator("#invite")).to_be_in_viewport()
    assert page.url == base + other + "android/#invite"
    with page.context.browser.new_page(java_script_enabled=False, viewport={"width": 320, "height": 800}) as paper:
        paper.goto(base + path)
        assert paper.locator(".test-steps a").evaluate_all("links => links.map(a => a.href)") == expected
        expect(paper.locator(".invite-message code")).to_be_visible()
        assert paper.evaluate("document.documentElement.scrollWidth <= innerWidth + 1")


def team_report(page, base, lang, prefix):
    """Check the actual gallery and guide on both sides of the compact image switch."""
    page.goto(base + prefix)
    picker = page.locator(".view-picker")
    controls = picker.get_by_role("button")
    expect(controls).to_have_count(10)
    for i in range(10):
        control = controls.nth(i)
        control.press("Enter")
        expect(control).to_have_attribute("aria-pressed", "true")
        expect(page.locator(".showcase figure:visible")).to_have_id(control.get_attribute("aria-controls"))
    picker.locator('[aria-controls="shot-report"]').click()
    report = page.locator("#shot-report")
    for width in (320, 390, 619, 620, 621, 768, 960, 1150, 1151, 1280, 1440, 621, 620, 390):
        page.set_viewport_size({"width": width, "height": 820})
        assert picker.evaluate("""bar => [...bar.querySelectorAll("button")].every(btn => {
            const rect = btn.getBoundingClientRect();
            return rect.left >= 0 && rect.right <= innerWidth + .5 &&
                btn.scrollWidth <= btn.clientWidth + 1 && btn.scrollHeight <= btn.clientHeight + 1;
        })"""), (lang, width, "gallery control clipped")
        img = report.locator("img")
        img.scroll_into_view_if_needed()
        # Force a real paint at the new size. A headless WebKit viewport can
        # report a new innerWidth but still have the old picture until paint.
        file = f"aixlarity-ui-{lang}-report{'-compact' if width <= 620 else ''}.png"
        for _ in range(6):
            page.screenshot()
            # A cold CDN fetch can take longer than six repaints. Wait for the
            # transfer separately, then still require the right decoded image.
            expect(img).to_have_js_property("complete", True, timeout=10_000)
            painted = img.evaluate("""async image => {
                await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
                return image.complete && image.naturalWidth && image.currentSrc.split('/').at(-1);
            }""")
            if painted == file:
                break
        assert painted == file, (lang, width, painted, file)
        assert img.evaluate("""image => {
            const rect = image.getBoundingClientRect();
            return rect.width > 0 && rect.height > 0 && rect.left >= -.5 &&
              rect.right <= innerWidth + .5 &&
              Math.abs(rect.height - rect.width * image.naturalHeight / image.naturalWidth) < 2;
        }"""), (lang, width, "report image cropped or distorted")
    for anchor in ("team-report", "requests"):
        link = report.locator(f'figcaption a[href="{prefix}many-agents/#{anchor}"]')
        expect(link).to_be_visible()
    report.locator('figcaption a').first.click()
    expect(page.locator("#team-report")).to_be_visible()
    expect(page.locator("#requests")).to_have_count(1)
    expect(page.locator('.code-window').filter(has_text="aixlarity goal explain")).to_have_count(1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--base", help="Use an existing site instead of serving docs/ on loopback.")
    args = parser.parse_args()
    sitemap = ElementTree.parse(DOCS / "sitemap.xml")
    pages = [urlsplit(loc.text).path for loc in sitemap.iter("{http://www.sitemaps.org/schemas/sitemap/0.9}loc")]
    assert pages and len(pages) == len(set(pages))
    with site(args.base) as base, sync_playwright() as pw, launch(pw, args.browser) as browser:
        failures = []
        page = browser.new_page(reduced_motion="reduce")
        page.on("pageerror", lambda error: failures.append(str(error)))
        for path in pages:
            response = page.goto(base + path)
            assert response.ok, (path, response.status)
            page.evaluate("document.fonts.ready.then(() => true)")
            for width in WIDTHS:
                check_layout(page, width)
        team_report(page, base, "zh", "/")
        team_report(page, base, "en", "/en/")
        invitation(page, base, "zh-TW", "/", "/en/")
        invitation(page, base, "en", "/en/", "/")
        android_test(page, base, "zh-TW", "/", "/en/")
        android_test(page, base, "en", "/en/", "/")
        assert not failures, failures
        print(f"{args.browser} {browser.version} · {len(pages)} pages × {len(WIDTHS)} widths · "
              "8 study downloads, 2 offline sheets, 2 Android QR codes, 2 Android PDFs, keyboard, clipboard, "
              "10 gallery views, responsive team report, language links and Android pages without JavaScript passed")


if __name__ == "__main__":
    main()
