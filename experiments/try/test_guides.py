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
        for (const btn of document.querySelectorAll('#backToTop, .invite-actions .btn, .invite-message .copy-btn, .test-steps .btn, .hero-actions .btn, .first-try .btn, .topic-jumps a, .reading-topic > summary, [data-expand-topics]')) {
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
    demo = page.locator("#try + p + ol")
    for text in (["Pause · Applied", "8", "Finish current work", "11", "Working 0"] if language == "en"
                 else ["暫停 · 已執行", "8 張", "做完手邊工作再停", "11 張", "進行中 0"]):
        expect(demo).to_contain_text(text)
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


def check_answer(page, fragment):
    heading = page.locator("#" + fragment)
    expect(heading).to_be_in_viewport()
    assert heading.evaluate("""heading => {
        const topic = heading.closest('details');
        const box = heading.getBoundingClientRect();
        return topic.open && box.top >= document.querySelector('.site-bar').getBoundingClientRect().bottom - 1
            && box.bottom <= innerHeight && topic.querySelector('.topic-body').offsetHeight > 0;
    }"""), (page.url, heading.bounding_box())


def reading(page, base, prefix, other):
    """Follow instructions in the order a new reader sees them, then return for help."""
    home = base + prefix
    guide = home + "many-agents/"
    page.set_viewport_size({"width": 390, "height": 844})
    page.goto(home)
    trial = page.locator(".hero-copy .btn").first
    expect(trial).to_have_attribute("href", prefix + "try/")
    expect(trial).to_be_in_viewport()
    page.locator('.hero-copy a[href="#install"]').click()
    expect(page.locator("#install-title")).to_be_in_viewport()
    page.locator(f'#install a[href="{prefix}many-agents/#first-goal"]').click()
    expect(page.locator("#first-goal")).to_be_in_viewport()
    expect(page.locator(".first-steps > li")).to_have_count(4)
    page.goto(guide)
    expect(page.locator(".first-try .btn")).to_be_in_viewport()
    expect(page.locator("details.reading-topic[open]")).to_have_count(0)
    page.locator(".first-try .btn").click()
    expect(page.locator('[data-case="shop"]')).to_have_attribute("aria-pressed", "true")
    page.locator('[data-ticket="permission"]').click()
    page.locator('[data-action="deny"]').click()
    page.locator('[data-action="retry"]').click()
    expect(page.locator("#lab [data-complete]")).to_be_visible()
    # A locator click scrolls automatically. A beginner still has to see
    # where to find the report before they can choose it.
    result = page.locator('[data-detail="finish"]')
    summary = page.locator(".report-lab summary")
    expect(result).to_be_focused()
    expect(result.locator("small")).to_contain_text(summary.locator("b").inner_text())
    expect(page.locator(".report-lab[open]")).to_have_count(0)
    assert result.evaluate("""panel => {
        const bar = document.querySelector('.site-bar').getBoundingClientRect();
        const report = document.querySelector('.report-lab summary').getBoundingClientRect();
        return panel.getBoundingClientRect().top >= bar.bottom - 1 && report.bottom <= innerHeight + 1;
    }"""), (prefix, result.bounding_box(), summary.bounding_box())
    summary.press("Enter")
    expect(page.locator(".report-lab li")).to_have_count(5)
    page.locator(".report-lab a").click()
    check_answer(page, "team-report")

    page.locator('.topic-jumps a[href="#mobile"]').click()
    check_answer(page, "mobile")
    # A second click on the same URL doesn't fire hashchange.
    page.locator("details.reading-topic:has(#mobile) > summary").click()
    page.locator('.topic-jumps a[href="#mobile"]').click()
    check_answer(page, "mobile")
    page.locator("a.language").click()
    expect(page).to_have_url(base + other + "many-agents/#mobile")
    check_answer(page, "mobile")
    page.locator(f'.topic-body a[href="{other}faq/#pro"]').click()
    check_answer(page, "pro")
    # Find a hidden answer from a different chapter, then search within it.
    page.goto(home + "faq/")
    search = page.locator("#searchInput")
    page.keyboard.press("/")
    expect(search).to_be_focused()
    search.fill("配對手機" if prefix == "/" else "Pair a phone")
    expect(page.locator(".section-link").first).to_have_attribute("href", prefix + "many-agents/#mobile")
    search.press("Enter")
    expect(page).to_have_url(guide + "#mobile")
    check_answer(page, "mobile")
    page.locator("#mobileMenuBtn").click()
    search.fill("分配額度" if prefix == "/" else "Set limits")
    search.press("Enter")
    expect(page.locator("#mobileMenuBtn")).to_have_attribute("aria-expanded", "false")
    check_answer(page, "allocation")
    expect(page.locator("#allocation")).to_be_focused()
    expect(page.locator(".quota-example tbody tr")).to_have_count(3)
    assert page.url == guide + "#allocation"
    page.goto(guide + "#section-2")
    check_answer(page, "section-2")
    page.evaluate("""Object.defineProperty(navigator, 'clipboard', {value: {
        writeText: async text => { window.copied = text; }
    }})""")
    for command in ("aixlarity ui --background", "aixlarity ui --stop"):
        block = page.locator(".code-window").filter(has_text=command)
        block.locator(".copy-btn").press("Enter")
        assert page.evaluate("window.copied") == command
    for path, anchor in [("many-agents", "allocation"), ("many-agents", "section-1"),
                         ("supervision", "handoff"), ("compare", "muse-grok"), ("faq", "analytics")]:
        page.goto(home + path + "/#" + anchor)
        check_answer(page, anchor)
        # A same-page jump can keep the previous answer open. Printing must
        # restore that exact set, including topics the reader opened by hand.
        opened = page.locator(".reading-topic[open] > summary > *")
        before_print = opened.evaluate_all("nodes => nodes.map(node => node.id)")
        page.evaluate("window.dispatchEvent(new Event('beforeprint'))")
        expect(page.locator(".reading-topic:not([open])")).to_have_count(0)
        page.evaluate("window.dispatchEvent(new Event('afterprint'))")
        assert before_print == opened.evaluate_all("nodes => nodes.map(node => node.id)")
        control = page.locator("[data-expand-topics]")
        control.press("Enter")
        expect(control).to_have_attribute("aria-expanded", "true")
        expect(page.locator(".reading-topic:not([open])")).to_have_count(0)
        for width in (320, 921, 1440):
            check_layout(page, width)
        control.press("Space")
        expect(page.locator(".reading-topic[open]")).to_have_count(0)
        page.set_viewport_size({"width": 390, "height": 844})
    with page.context.browser.new_page(java_script_enabled=False, viewport={"width": 320, "height": 800}) as paper:
        paper.goto(guide)
        expect(paper.locator("[data-expand-topics]")).to_be_hidden()
        paper.locator("details.reading-topic:has(#mobile) > summary").press("Enter")
        expect(paper.locator("#mobile")).to_be_visible()
        expect(paper.locator('.topic-body a[href="' + prefix + 'faq/#pro"]')).to_be_visible()


def earlier_links(page, base):
    """The original README still circulates with chapter links on the homepage."""
    page.goto(base + "/#dual-harness")
    expect(page).to_have_url(base + "/steering/")
    expect(page.locator(".chapter h1")).to_contain_text("協作進度")
    page.goto(base + "/")
    # A bookmark may be opened with the homepage already on screen.
    page.evaluate("location.hash = 'many-agents'")
    expect(page).to_have_url(base + "/many-agents/")
    expect(page.locator(".first-try")).to_be_visible()
    page.goto(base + "/#web-version")
    expect(page).to_have_url(base + "/web-version/")
    for prefix in ("/", "/en/"):
        # The initial anchor can move when the ten screenshots collapse.
        page.goto(base + prefix + "#install")
        expect(page.locator("#install-title")).to_be_in_viewport()
        page.goto(base + prefix + "#shot-report")
        expect(page.locator(".showcase figure:visible")).to_have_id("shot-report")
        expect(page.locator("#shot-report")).to_be_in_viewport()
        page.goto(base + prefix + "#tested")
        expect(page.locator("#tested")).to_be_in_viewport()
        assert page.locator("#tested").evaluate("""el => el.getBoundingClientRect().top >=
            document.querySelector('.site-bar').getBoundingClientRect().bottom - 1""")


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
        reading(page, base, "/", "/en/")
        reading(page, base, "/en/", "/")
        invitation(page, base, "zh-TW", "/", "/en/")
        invitation(page, base, "en", "/en/", "/")
        android_test(page, base, "zh-TW", "/", "/en/")
        android_test(page, base, "en", "/en/", "/")
        earlier_links(page, base)
        assert not failures, failures
        print(f"{args.browser} {browser.version} · {len(pages)} pages × {len(WIDTHS)} widths · "
              "8 study downloads, 2 offline sheets, 2 Android QR codes, 2 Android PDFs, keyboard, clipboard, "
              "10 gallery views, first exercise, topic links, print, language switching, offline disclosures and older links passed")


if __name__ == "__main__":
    main()
