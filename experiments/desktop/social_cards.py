"""Capture both social previews from the built home pages with Playwright Chromium.

Install a Traditional Chinese font (e.g. Noto Sans CJK TC). Run after building
the site, inspect both PNGs, then rebuild to refresh the image URLs in metadata.
"""
import re
from pathlib import Path
from urllib.parse import urlparse

from playwright.sync_api import sync_playwright

DOCS = Path(__file__).resolve().parents[2] / "docs"
CARDS = [
    ("", "aixlarity-card.png", "按額度指派任務，接著執行測試。\n你可以查看進度，確認後再套用。", "其他任務會繼續進行。"),
    ("en/", "aixlarity-card-en.png", "An open-source multi-agent platform.\nYou choose what to apply.", "Other tickets keep moving."),
]

# Keep the real wordmark, headline and three tickets. Freeze the demo before a
# decision so the same person is asked the same question in both languages.
STYLE = """
    .site-bar { display: none; }
    body { --sans: "Adwaita Sans", "Noto Sans CJK TC", system-ui, sans-serif; }
    .hero { width: 1200px; height: 630px; border: 0; }
    .intro { width: 1080px; height: 100%; padding: 0; grid-template-columns: 466px 574px; gap: 40px; }
    .hero .big-wordmark { margin: 0; width: 202px; }
    .hero h1 { font-size: 70px; margin: 48px 0 24px; line-height: 1.23; }
    :lang(zh) .hero h1 { font-size: 62px; }
    :lang(en) .hero h1 { line-height: 1.07; }
    .hero-pitch { font-size: 22px; line-height: 1.6; white-space: pre; letter-spacing: -.02em; }
    .question code { font-family: var(--sans); }
    .hero-copy > :not(.big-wordmark, h1, .hero-pitch), .demo-note, noscript { display: none; }
"""


def serve(route):
    # Only the local page and stylesheet are needed. Never contact the live site.
    path = urlparse(route.request.url).path
    if path in ("/", "/en/", "/style.css"):
        route.fulfill(path=DOCS / path[1:] / "index.html" if path.endswith("/") else DOCS / "style.css")
    else:
        route.abort()


def capture(browser, language, name, pitch, detail):
    page = browser.new_page(viewport={"width": 1200, "height": 630}, reduced_motion="reduce")
    page.route("**/*", serve)
    page.goto("https://aixlarity.test/" + language)
    page.add_style_tag(content=STYLE)
    page.evaluate("""([pitch, detail]) => {
        const get = selector => document.querySelector(selector);
        get('.hero-copy').prepend(get('.big-wordmark'));
        get('.hero-pitch').textContent = pitch;
        get('[data-command]').textContent = detail;
        get('.choices').hidden = false;
        return document.fonts.ready;
    }""", [pitch, detail])
    hero = page.locator(".hero")
    text = hero.inner_text()
    required = ["Claude", "Codex", "Antigravity", "multi-agent" if language else "AI 自動分工"]
    if re.search(r"\bIDE\b", text, re.I) or not all(word in text for word in required):
        raise ValueError(text)
    clipped = hero.locator("h1, .hero-pitch, .ticket, .question, .intro").evaluate_all(
        "elements => elements.filter(e => e.scrollWidth > e.clientWidth + 1).map(e => e.innerText)")
    if clipped:
        raise ValueError(f"Clipped text in {name}: {clipped}")
    hero.screenshot(path=DOCS / "assets" / name, animations="disabled")
    page.close()


if __name__ == "__main__":
    with sync_playwright() as pw, pw.chromium.launch() as chromium:
        for card in CARDS:
            capture(chromium, *card)
