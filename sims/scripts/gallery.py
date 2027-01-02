"""Build and exercise an offline walkthrough using only the listed QA screens."""

import argparse
import json
import re
from base64 import b64encode
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def pack(out: Path):
    doc = (ROOT / "preview.html").read_text()
    assets = {}
    for name in re.findall(r"^  \['((?:comparison/)?[a-z0-9-]+)',", doc, re.MULTILINE):
        path = ROOT / "shots" / ("" if "/" in name else "2026-12-30") / (name + ".png")
        data = path.read_bytes()
        assert data.startswith(b"\x89PNG")
        assets[name] = "data:image/png;base64," + b64encode(data).decode()
    assert len(assets) == 19
    before = "const imagePath=id=>"
    start = doc.index(before)
    end = doc.index("\n", start)
    inline = "const shots=" + json.dumps(assets) + ";\nconst imagePath=id=>shots[id];"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(doc[:start] + inline + doc[end:])
    print(f"{len(assets)} views · {out.name}", flush=True)


def check(out, screens):
    from playwright.sync_api import sync_playwright

    screens.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as pw:
        for name, width, height, scheme in (
            ("chromium", 1440, 900, "light"),
            ("webkit", 390, 844, "dark"),
            ("firefox", 320, 568, "light"),
        ):
            browser = getattr(pw, name).launch()
            try:
                page = browser.new_page(
                    viewport={"width": width, "height": height},
                    color_scheme=scheme,
                    locale="zh-TW",
                    offline=True,
                )
                errors = []
                page.on("pageerror", lambda _, errors=errors: errors.append("page"))
                page.on(
                    "request",
                    lambda r, errors=errors: (
                        errors.append("external") if r.url.startswith("http") else None
                    ),
                )
                page.set_default_timeout(6000)
                page.goto(out.as_uri())
                page.locator("nav button").first.wait_for()
                assert page.locator("nav button").count() == 4
                views = 0
                for i, nav in enumerate(page.locator("nav button").all()):
                    nav.click()
                    assert nav.get_attribute("aria-pressed") == "true"
                    for j, button in enumerate(page.locator("#steps button").all()):
                        button.click()
                        assert button.get_attribute("aria-pressed") == "true"
                        page.locator("#shot").evaluate("i=>i.decode()")
                        assert page.evaluate(
                            "document.documentElement.scrollWidth <= innerWidth + 1"
                        )
                        if j == 0:
                            page.evaluate("scrollTo(0,0)")
                            page.screenshot(
                                path=screens / f"{name}-{i}.png", full_page=True
                            )
                        views += 1
                    page.locator("#expand").click()
                    page.locator("#large").evaluate("i=>i.decode()")
                    page.locator("#zoom").click()
                    assert page.locator("#large").evaluate(
                        "i=>i.clientWidth===i.naturalWidth"
                    )
                    assert page.locator("dialog").evaluate(
                        "d=>d.scrollWidth<=d.clientWidth+1"
                    )
                    page.locator("#zoom").click()
                    if i % 2:
                        page.locator("#close").click()
                    else:
                        page.keyboard.press("Escape")
                    page.locator("dialog").wait_for(state="hidden")
                assert views == 19 and not errors, (views, errors)
                print(name, width, "PASS", views, flush=True)
            finally:
                browser.close()


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("output", type=Path)
    ap.add_argument("--check", type=Path)
    args = ap.parse_args()
    pack(args.output)
    if args.check:
        check(args.output.resolve(), args.check)
