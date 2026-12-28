"""Fill downloaded sheets with synthetic observations, offline and without JavaScript."""
import argparse
from pathlib import Path
import re

from playwright.sync_api import sync_playwright

DOCS = Path(__file__).resolve().parents[2] / "docs" / "feedback"


def run(browser, engine, lang, output=None):
    sheet = DOCS / f"worksheet-{lang}.html"
    loads = []
    # WebKit's offline emulator also blocks the initial file: navigation.
    # Block network loads before opening the file on every engine. Switch
    # WebKit offline as soon as the file opens, before touching any fields.
    page = browser.new_page(java_script_enabled=False, offline=engine != "webkit", locale=lang)
    page.on("request", lambda r: loads.append(r.url))
    page.route("https://**/*", lambda route: route.abort())
    page.route("http://**/*", lambda route: route.abort())
    page.goto(sheet.as_uri())
    if engine == "webkit":
        page.context.set_offline(True)
    assert not page.evaluate("navigator.onLine")
    assert page.locator("html").get_attribute("lang") == lang
    assert not page.locator("form, a, button, [src], [href]").count()
    fields = page.locator("input[type=text]")
    assert fields.count() == 11
    for entry in fields.all():
        assert not entry.input_value()
        entry.fill(("進" if lang == "zh-TW" else "W") * (int(entry.get_attribute("maxlength")) - 1) + "X")
    assert not page.locator("input:checked").count()
    for side in "AB":
        for name in ("progress", "action", "result", "score"):
            group = page.locator(f'input[name="{side}-{name}"]')
            assert group.count() == (5 if name == "score" else 4)
            (group.first if side == "A" else group.last).check()
    page.locator('[name="choice"]').last.check()
    assert page.locator("input:checked").count() == 9
    for width in [320, 390, 800, 801, 1280]:
        page.set_viewport_size({"width": width, "height": 850})
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth+1"), (lang, width)
        assert page.evaluate("""[...document.querySelectorAll('input')].every(e => {
            const bounds = e.getBoundingClientRect();
            return bounds.width > 0 && bounds.left >= 0 && bounds.right <= innerWidth + 1;
        })"""), (lang, width)
        if output and width in (390, 1280):
            page.screenshot(full_page=True, path=output / f"{lang}-{width}.png")
    if engine == "chromium":
        for paper in ("A4", "Letter"):
            data = page.pdf(format=paper)
            assert len(re.findall(rb"/Type\s*/Page\b", data)) == 1, (lang, paper, "expected one page")
            if output:
                (output / f"{lang}-{paper}.pdf").write_bytes(data)
    page.keyboard.press("Enter")
    assert page.url == sheet.as_uri()
    assert all(link == sheet.as_uri() for link in loads), loads
    page.close()
    print(engine, lang, "offline, independent answers and five widths passed", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", choices=["chromium", "firefox", "webkit"], default="chromium")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.output:
        args.output.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as pw:
        options = {}
        if args.browser == "chromium" and not Path(pw.chromium.executable_path).is_file():
            options["channel"] = "chrome"
        with getattr(pw, args.browser).launch(**options) as browser:
            for language in ("zh-TW", "en"):
                run(browser, args.browser, language, args.output)
