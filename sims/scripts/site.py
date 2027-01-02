"""Local-only visual and privacy checks for the website exercise."""

import argparse
import threading
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from playwright.sync_api import sync_playwright

DOCS = Path(__file__).resolve().parents[2] / "docs"
TOKEN = "draft-7d0cec215ba"
PROMPT = "先規劃，等我確認再改\nCreate tests for every screen. " + TOKEN


class Static(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def exercise(browser, path, base, width, folder):
    page = browser.new_page(
        viewport={"width": width, "height": 830},
        timezone_id="Asia/Taipei",
        has_touch=width < 768,
        reduced_motion="reduce",
    )
    page.set_default_timeout(5500)
    errors = []
    page.on("pageerror", lambda err: errors.append(type(err).__name__))

    def offline(route):
        r = route.request
        if TOKEN in (r.post_data or "") + r.url + str(
            r.headers
        ) or not r.url.startswith(base + "/"):
            errors.append("outbound or draft in request")
            route.abort()
        else:
            route.continue_()

    page.route("**/*", offline)
    try:
        page.goto(base + path, wait_until="domcontentloaded")
        name = path.replace("/", "-") + str(width)
        preview = page.locator("section.goal-preview")
        preview.wait_for()
        field = preview.locator("textarea")
        action = preview.locator("[data-preview-run]")
        result = preview.locator(".preview-result")
        if folder:
            page.screenshot(path=folder / f"home{name}.png")
        action.click()
        assert "Codex" in result.inner_text()
        assert field.input_value()
        field.fill(PROMPT)
        assert not result.is_visible()
        field.press("Control+Enter")
        assert result.is_visible() and "Codex" in result.inner_text()
        assert (
            "approval" if path.startswith("/en/") else "確認"
        ) in result.inner_text()
        # A request can require review without explicitly naming a plan.
        for phrase in ("等我說可以再動手", "Wait until I say go"):
            field.fill(phrase + " " + TOKEN)
            field.press("Control+Enter")
            assert ("approval" if path.startswith("/en/") else "確認") in result.inner_text()
        field.fill(PROMPT)
        field.press("Control+Enter")
        preview.locator("[data-preview-source=api]").click()
        assert "OpenAI API" in result.inner_text() and "US$5" in result.inner_text()
        assert field.input_value() == PROMPT
        if folder:
            preview.screenshot(path=folder / f"site{name}.png")
        assert page.evaluate("document.body.scrollWidth<=innerWidth")
        assert page.evaluate(
            "!JSON.stringify([sessionStorage,localStorage,location.href]).includes('"
            + TOKEN
            + "')"
        )
        page.reload(wait_until="domcontentloaded")
        preview.wait_for()
        assert not field.input_value() and not result.is_visible()
        assert not errors, errors
        print(browser.browser_type.name, path, width, "PASS", flush=True)
    finally:
        page.close()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--shots", type=Path)
    ap.add_argument("--engine", choices=["chromium", "webkit", "firefox"])
    args = ap.parse_args()
    if args.shots:
        args.shots.mkdir(exist_ok=True, parents=True)
    with ThreadingHTTPServer(
        ("127.0.0.1", 0), partial(Static, directory=DOCS)
    ) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{server.server_port}"
        try:
            with sync_playwright() as pw:
                for engine in (
                    [args.engine] if args.engine else ("chromium", "webkit", "firefox")
                ):
                    browser = getattr(pw, engine).launch()
                    for path in ["/", "/try/", "/en/", "/en/try/"]:
                        for width in (360, 768, 1366):
                            exercise(
                                browser,
                                path,
                                base,
                                width,
                                args.shots if engine == "chromium" else None,
                            )
                    browser.close()
        finally:
            server.shutdown()


if __name__ == "__main__":
    main()
