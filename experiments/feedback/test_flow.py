"""Optional offline UI check. No login, server, clipboard write or public post."""
import json
from pathlib import Path
from playwright.sync_api import sync_playwright


def exercise(page, lang):
    errors = []
    requests = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda request: requests.append(request.url))
    page.route("https://**/*", lambda route: route.abort())
    page.goto(Path(__file__).with_name("index.html").resolve().as_uri() + "?lang=" + lang)
    assert page.locator("html").get_attribute("lang") == lang
    assert page.locator("form").is_visible()
    assert page.locator("select:visible").count() == 10
    assert not page.locator("form").evaluate("form => form.checkValidity()")
    answers = dict(source="simulation", domain="mobile", task="fix", surface="desktop",
                   progress="no", action="yes", blocker="conflict", outcome="stopped",
                   satisfaction="2", alternative="cursor", otherSatisfaction="4", choice="alternative")
    for key, value in answers.items():
        page.locator(f"select[name='{key}']").select_option(value)
    assert page.locator("select:visible").count() == 12
    assert not page.locator("form").evaluate("form => form.checkValidity()")
    page.locator("input[name=consent]").check()
    page.locator("#language").click()
    assert page.locator("html").get_attribute("lang") != lang
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    page.locator("button[type=submit]").click()
    assert page.locator("#practice").is_visible() and page.locator("#share").is_hidden()
    preview = json.loads(page.locator("#payload").input_value())
    assert all(preview[key] == value for key, value in answers.items())
    with page.expect_download() as event:
        page.locator("#download").click()
    assert json.loads(event.value.path().read_text()) == preview
    page.locator("#edit").click()
    page.locator("select[name=alternative]").select_option("none")
    page.locator("select[name=source]").select_option("real")
    page.locator("button[type=submit]").click()
    unpaired = json.loads(page.locator("#payload").input_value())
    assert "otherSatisfaction" not in unpaired and "choice" not in unpaired
    assert preview["id"] == unpaired["id"]
    page.locator("summary").click()
    link = page.locator("#share a").get_attribute("href")
    assert link == "https://github.com/voidful/Aixlarity/issues/new?template=feedback.yml"
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    assert not errors, errors
    assert all(url.startswith(("file:", "blob:")) for url in requests), requests
    page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="chrome", headless=True)
        for lang in ("en", "zh-TW"):
            for width, scheme in ((320, "light"), (1280, "dark")):
                exercise(browser.new_page(viewport={"width": width, "height": 860}, color_scheme=scheme), lang)
                print(f"{lang} · {width}px · {scheme} passed")
        browser.close()
