"""Record only test content from the static UI and the offline simulation."""

import argparse
import threading
from pathlib import Path

from lab import Lab, ThreadingHTTPServer
from playwright.sync_api import sync_playwright

UI = Path(__file__).resolve().parents[2] / "crates/aixlarity-cli/ui"


def inspect(context, url, path, text, *, large=False, settings=False, api=False):
    page = context.new_page()
    page.route(
        "**/*",
        lambda r: (
            r.continue_()
            if r.request.url.startswith(url)
            and r.request.method == "GET"
            or (
                r.request.url.startswith(url + "api/")
                and b"goals/plan" not in (r.request.post_data_buffer or b"")
            )
            else r.abort()
        ),
    )
    page.goto(url + "#project=/work/Recipe")
    if large:
        page.add_style_tag(
            content="body, body :is(p,button,span,b,summary,small,select,textarea,input,label,li){font-size: 1.5rem !important}"
        )
    editor = page.locator("textarea#request")
    if api:
        page.locator(".funding button").last.click()
        page.locator(".billing-info").wait_for()
        assert (
            page.locator(".wish button[type=submit]").get_attribute("aria-describedby")
            == "billing-sources"
        )
    editor.fill(text)
    page.wait_for_selector(".current-plan .step")
    if settings:
        page.locator(".inspector .advanced > summary").click()
    page.mouse.move(3, 3)
    page.wait_for_timeout(200)
    assert page.evaluate("document.documentElement.scrollWidth<=innerWidth+1")
    assert editor.input_value() == text
    page.screenshot(path=path, full_page=True, animations="disabled")
    context.close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("folder", type=Path)
    args = parser.parse_args()
    args.folder.mkdir(exist_ok=True, parents=True)
    with ThreadingHTTPServer(("127.0.0.1", 0), Lab) as server:
        server.ui = UI
        server.recovered = False
        threading.Thread(target=server.serve_forever, daemon=True).start()
        url = f"http://127.0.0.1:{server.server_port}/"
        try:
            with sync_playwright() as pw:
                browser = pw.webkit.launch()
                for name, width, height, locale, appearance, text in (
                    (
                        "desktop",
                        1280,
                        800,
                        "zh-TW",
                        "dark",
                        "讓問卷可以依主題搜尋和篩選，並補上測試。\n請保留既有的登入流程。",
                    ),
                    (
                        "review",
                        1280,
                        800,
                        "en-US",
                        "light",
                        "Plan only. Add search and a topic filter to surveys, then test both.",
                    ),
                    (
                        "settings",
                        1440,
                        860,
                        "zh-TW",
                        "light",
                        "新增搜尋和篩選，補上測試。",
                    ),
                    (
                        "compact",
                        390,
                        844,
                        "zh-TW",
                        "light",
                        "新增搜尋和篩選，補上測試。",
                    ),
                    (
                        "billing",
                        390,
                        844,
                        "zh-TW",
                        "light",
                        "新增搜尋和篩選，補上測試。",
                    ),
                    ("large", 320, 540, "zh-TW", "dark", "新增搜尋和篩選，補上測試。"),
                ):
                    ctx = browser.new_context(
                        viewport={"width": width, "height": height},
                        locale=locale,
                        color_scheme=appearance,
                        has_touch=width < 800,
                        service_workers="block",
                    )
                    inspect(
                        ctx,
                        url,
                        args.folder / f"{name}.png",
                        text,
                        large=name == "large",
                        settings=name == "settings",
                        api=name == "billing",
                    )
                browser.close()
        finally:
            server.shutdown()


if __name__ == "__main__":
    main()
