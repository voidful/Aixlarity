"""Check the local study in three offline browsers without sending a page request."""
from pathlib import Path
from urllib.parse import unquote, urlsplit

from playwright.sync_api import expect, sync_playwright

from continuation import EXAMPLES, OUTPUT


def check(page, engine, width):
    requests, errors = [], []
    page.on("pageerror", lambda error: errors.append(error.name))
    page.on("console", lambda msg: errors.append("console") if msg.type == "error" else None)
    page.on("request", lambda req: requests.append(req.resource_type)
            if req.url.startswith(("https:", "http:")) else None)
    page.goto(OUTPUT.as_uri())

    def fits():
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), (engine, width)

    def zoom(group):
        buttons = group.locator(".zoom")
        expect(buttons).to_have_count(2)
        for i in range(2):
            button = buttons.nth(i)
            button.focus()
            page.keyboard.press("Enter")
            modal = page.locator("dialog")
            expect(modal).to_be_visible()
            expect(modal.locator("img")).to_have_attribute("alt", button.locator("img").get_attribute("alt"))
            modal.locator("img").evaluate("img => img.decode()")
            if i:
                modal.locator(".close").click()
            else:
                page.keyboard.press("Escape")
            expect(modal).to_be_hidden()
            expect(button).to_be_focused()
            fits()

    page.locator("header img").evaluate("img => img.decode()")
    expect(page.locator("#numbers .intro-note b")).to_have_text("12 條本機操作路徑")
    choices = page.locator(".chooser button")
    expect(choices).to_have_count(len(EXAMPLES))
    for i in range(len(EXAMPLES)):
        choices.nth(i).click()
        expect(choices.nth(i)).to_have_attribute("aria-pressed", "true")
        expect(page.locator(".pair:visible")).to_have_count(1)
        zoom(page.locator(f"#pair-{i}"))
    page.locator('nav a[href="#phone"]').click()
    zoom(page.locator("#phone"))
    page.locator('#numbers a[href="#report"]').click()
    expect(page.locator('details#report[open]')).to_be_visible()
    page.locator('details#report > summary').click()
    expect(page.locator('details#report[open]')).to_have_count(0)
    for anchor in ("report", "methods"):
        page.locator(f'nav a[href="#{anchor}"]').click()
        section = page.locator(f"details#{anchor}[open]")
        expect(section).to_be_visible()
        assert section.locator(".readable").evaluate_all(
            "blocks => blocks.length > 0 && blocks.every(el => el.scrollWidth <= el.clientWidth + 1)"
        ), (anchor, engine, width)
        fits()
    urls = page.locator("a").evaluate_all("links => links.map(link => link.href)")
    for url in urls:
        u = urlsplit(url)
        if u.scheme == "file":
            assert Path(unquote(u.path)).is_file()
        else:
            assert u.scheme == "https"
    expect(page.locator('#methods table').first.locator('a[href^="https://x.com/poteto/status/"]')).to_have_count(8)
    assert not requests and not errors, (requests, errors)
    print(engine, width, len(urls), "links checked, keyboard, zoom and offline access passed", flush=True)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without -O")
    expect.set_options(timeout=12000)
    with sync_playwright() as pw:
        for name in ("chromium", "webkit", "firefox"):
            browser = getattr(pw, name).launch()
            try:
                for width, height, theme in ((1280, 880, "light"), (768, 900, "light"), (320, 620, "dark")):
                    context = browser.new_context(
                        viewport={"width": width, "height": height}, color_scheme=theme, offline=True, locale="zh-TW"
                    )
                    try:
                        check(context.new_page(), name, width)
                    finally:
                        context.close()
            finally:
                browser.close()
