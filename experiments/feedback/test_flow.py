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
    url = Path(__file__).with_name("index.html").resolve().as_uri() + "?lang=" + lang
    page.goto(url + "#surface=desktop&build=mobile-1.0.0-1&source=real&consent=on&satisfaction=5")
    assert page.locator("html").get_attribute("lang") == lang
    assert page.locator("form").is_visible()
    assert page.locator("select:visible").count() == 11
    assert page.locator("select[name=surface]").input_value() == "desktop"
    assert page.locator("select[name=build]").input_value() == ""
    assert page.locator("select[name=source]").input_value() == ""
    assert page.locator("select[name=satisfaction]").input_value() == ""
    assert not page.locator("input[name=consent]").is_checked()
    assert not page.locator("form").evaluate("form => form.checkValidity()")
    answers = dict(source="simulation", domain="mobile", task="fix", surface="desktop",
                   build="app-v0.7.0",
                   progress="no", action="yes", blocker="conflict", outcome="stopped",
                   satisfaction="2", alternative="cursor", otherSatisfaction="4", choice="alternative")
    for key, value in answers.items():
        page.locator(f"select[name='{key}']").select_option(value)
    assert page.locator("select:visible").count() == 13
    assert not page.locator("form").evaluate("form => form.checkValidity()")
    page.locator("input[name=consent]").check()
    page.locator("#language").click()
    assert page.locator("html").get_attribute("lang") != lang
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    page.locator("button[type=submit]").click()
    assert page.locator("#practice").is_visible() and page.locator("#share").is_hidden()
    preview = json.loads(page.locator("#payload").input_value())
    assert preview["schema"] == "aixlarity.feedback.v2"
    assert "connection" not in preview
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

    # A build hint only applies to the platform that received that build.
    build = page.locator("select[name=build]")
    for surface, number, expected in (
        ("ios", 1, "mobile-1.0.0-1"),
        ("android", 4, ""),
        ("android", 3, "mobile-1.0.0-3"),
        ("ios", 4, "mobile-1.0.0-4"),
    ):
        page.goto(url + f"#surface={surface}&build=mobile-1.0.0-{number}&connection=linked")
        page.reload()
        assert page.locator("select[name=surface]").input_value() == surface
        assert build.input_value() == expected
    page.locator("#language").click()
    assert build.input_value() == "mobile-1.0.0-4"
    page.locator("#language").click()

    # A user can change a suggested build. A phone browser is not the companion.
    build.select_option("mobile-1.0.0-1")
    assert page.locator("#mobileHelp").is_visible()
    assert page.locator("select[name=surface]").input_value() == "ios"
    assert page.locator("select[name=build]").input_value() == "mobile-1.0.0-1"
    for number in (1, 2, 3, 4):
        option = page.locator(f"select[name=build] option[value='mobile-1.0.0-{number}']")
        assert option.text_content() == (f"預覽版 1.0.0（{number}）" if lang == "zh-TW" else f"Preview 1.0.0 ({number})")
    assert page.locator("select[name=connection]").is_disabled()
    assert page.locator("select[name=source]").input_value() == ""
    assert not page.locator("input[name=consent]").is_checked()
    page.locator("select[name=source]").select_option("real")
    assert page.locator("select[name=connection]").is_visible()
    assert page.locator("select[name=connection]").input_value() == ""
    page.locator("select[name=connection]").select_option("linked")
    page.locator("select[name=surface]").select_option("browser")
    assert page.locator("select[name=connection]").is_disabled()
    assert page.locator("#mobileHelp").is_hidden()
    assert page.locator("select[name=build]").input_value() == ""
    page.locator("select[name=surface]").select_option("android")
    assert page.locator("select[name=connection]").input_value() == ""
    assert not page.locator("select[name=build] option[value='app-v0.7.0']").count()
    assert not page.locator("select[name=build] option[value='mobile-1.0.0-4']").count()
    phone = dict(build="mobile-1.0.0-3", domain="web", task="monitor", progress="na", action="no",
                 blocker="pairing", outcome="blocked", satisfaction="1", alternative="none")
    for key, value in phone.items():
        page.locator(f"select[name='{key}']").select_option(value)
    page.locator("input[name=consent]").check()
    assert not page.locator("form").evaluate("form => form.checkValidity()")
    page.locator("select[name=connection]").select_option("attempted")
    page.locator("#language").click()
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    page.locator("button[type=submit]").click()
    attempted = json.loads(page.locator("#payload").input_value())
    assert all(attempted[key] == value for key, value in phone.items())
    assert attempted["connection"] == "attempted" and attempted["surface"] == "android"
    assert attempted["id"] != preview["id"]
    page.locator("#edit").click()
    page.locator("select[name=source]").select_option("demo")
    assert page.locator("select[name=connection]").is_disabled()
    page.locator("button[type=submit]").click()
    demo = json.loads(page.locator("#payload").input_value())
    assert demo["source"] == "demo" and "connection" not in demo
    assert page.locator("#practice").is_visible() and page.locator("#share").is_hidden()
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
