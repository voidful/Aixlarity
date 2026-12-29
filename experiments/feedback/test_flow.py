"""Offline UI check. Uses a fake clipboard, with no email, login or public post."""
import json
from pathlib import Path
from playwright.sync_api import sync_playwright


def exercise(page, lang):
    errors = []
    requests = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda request: requests.append(request.url))
    for pattern in ("https://**/*", "http://**/*"):
        page.route(pattern, lambda route: route.abort())
    page.add_init_script("""
        window.copied = [];
        Object.defineProperty(navigator, 'clipboard', { value: {
            async writeText(value) {
                if (window.denyCopy) throw Error('clipboard denied');
                window.copied.push(value);
            }
        }});
    """)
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
    for hint, expected in [
        ("surface=cli&surface=desktop&build=source", ""),
        ("surface=browser&build=source&build=unknown", "browser"),
        ("surface=cli&build=source&%62uild=unknown&choice=aixlarity", "cli"),
    ]:
        page.goto(url + "#" + hint)
        page.reload()
        assert page.locator("select[name=surface]").input_value() == expected
        assert page.locator("select[name=build]").input_value() == ""
        assert page.locator("select[name=choice]").input_value() == ""
    page.goto(url + "#surface=desktop&build=app-v0.24.1")
    page.reload()
    assert page.locator("select[name=build]").input_value() == "app-v0.24.1"
    assert page.locator("option[value='app-v0.24.1']").text_content() == (
        "發行版 0.24.1" if lang == "zh-TW" else "Release 0.24.1"
    )
    assert page.locator("option[value='app-v0.24.0']").count() == 1
    assert page.locator("option[value='app-v0.7.0']").count() == 1
    for code, label in [("muse", "Muse Code"), ("grok", "Grok Build"), ("cursor", "Cursor")]:
        assert page.locator(f"select[name=alternative] option[value={code}]").text_content() == label
    answers = dict(source="simulation", domain="mobile", task="fix", surface="desktop",
                   build="app-v0.24.1",
                   progress="no", action="yes", blocker="conflict", outcome="stopped",
                   satisfaction="2", alternative="muse" if lang == "zh-TW" else "grok",
                   otherSatisfaction="4", choice="alternative")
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
    private = page.locator("#privateShare")
    address = page.locator("#privateAddress")
    assert private.is_hidden() and address.input_value() == ""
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
    assert private.is_visible() and not private.evaluate("node => node.open")
    assert not private.locator("a, form").count()
    assert not page.locator("a[href^='mailto:']").count()
    before = page.url
    with page.expect_download() as event:
        page.locator("#download").click()
    assert json.loads(event.value.path().read_text()) == unpaired
    assert "@" not in json.dumps(unpaired)
    private.locator("summary").press("Enter")
    assert address.is_visible() and not address.is_editable()
    assert address.input_value() == "support@eric-lam.com"
    assert page.evaluate("window.copied") == []
    page.locator("#language").click()
    assert page.locator("html").get_attribute("lang") == lang
    text = private.inner_text()
    for phrase in (("下載 JSON", "自行", "附件", "寄件地址", "簽名檔", "撤回") if lang == "zh-TW" else
                   ("Download JSON", "attach", "sender address", "signature", "withdrawal")):
        assert phrase in text, phrase
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    page.locator("#copyAddress").click()
    assert page.evaluate("window.copied") == ["support@eric-lam.com"]
    assert ("尚未寄出" if lang == "zh-TW" else "Nothing sent") in page.locator("#addressStatus").inner_text()
    page.evaluate("window.denyCopy = true")
    page.locator("#copyAddress").click()
    assert address.evaluate("el => el.selectionStart === 0 && el.selectionEnd === el.value.length")
    assert ("手動複製" if lang == "zh-TW" else "manually") in page.locator("#addressStatus").inner_text()
    assert page.url == before
    page.evaluate("window.denyCopy = false")
    page.locator("#copy").click()
    assert json.loads(page.evaluate("window.copied[1]")) == unpaired
    assert len(page.evaluate("window.copied")) == 2
    page.locator("#share summary").click()
    link = page.locator("#share a").get_attribute("href")
    assert link == "https://github.com/voidful/Aixlarity/issues/new?template=feedback.yml"
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    page.locator("#edit").click()
    assert address.input_value() == ""
    page.locator("button[type=submit]").click()
    assert not private.evaluate("node => node.open") and not page.locator("#share").evaluate("node => node.open")
    assert page.locator("#addressStatus").text_content() == ""

    # A build hint only applies to the platform that received that build.
    build = page.locator("select[name=build]")
    for surface, number, expected in (
        ("ios", 1, "mobile-1.0.0-1"),
        ("android", 4, ""),
        ("android", 3, "mobile-1.0.0-3"),
        ("ios", 4, "mobile-1.0.0-4"),
        ("android", 5, "mobile-1.0.0-5"),
        ("ios", 5, "mobile-1.0.0-5"),
        ("android", 6, "mobile-1.0.0-6"),
        ("ios", 6, "mobile-1.0.0-6"),
        ("android", 7, "mobile-1.0.0-7"),
        ("ios", 7, "mobile-1.0.0-7"),
    ):
        page.goto(url + f"#surface={surface}&build=mobile-1.0.0-{number}&connection=linked")
        page.reload()
        assert page.locator("select[name=surface]").input_value() == surface
        assert build.input_value() == expected
    page.locator("#language").click()
    assert build.input_value() == "mobile-1.0.0-7"
    page.locator("#language").click()

    # A user can change a suggested build. A phone browser is not the companion.
    build.select_option("mobile-1.0.0-1")
    assert page.locator("#mobileHelp").is_visible()
    assert page.locator("select[name=surface]").input_value() == "ios"
    assert page.locator("select[name=build]").input_value() == "mobile-1.0.0-1"
    for number in (1, 2, 3, 4, 5, 6, 7):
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
    assert not page.locator("select[name=build] option[value^='app-v']").count()
    assert not page.locator("select[name=build] option[value='mobile-1.0.0-4']").count()
    phone = dict(build="mobile-1.0.0-7", domain="web", task="monitor", progress="na", action="no",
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
    assert private.is_visible()
    assert attempted["id"] != preview["id"]
    page.locator("#edit").click()
    page.locator("select[name=source]").select_option("demo")
    assert page.locator("select[name=connection]").is_disabled()
    page.locator("button[type=submit]").click()
    demo = json.loads(page.locator("#payload").input_value())
    assert demo["source"] == "demo" and "connection" not in demo
    assert page.locator("#practice").is_visible() and page.locator("#share").is_hidden()
    assert private.is_hidden() and address.input_value() == ""
    assert not errors, errors
    assert all(url.startswith(("file:", "blob:")) for url in requests), requests
    page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        channel = None if Path(pw.chromium.executable_path).is_file() else "chrome"
        browser = pw.chromium.launch(channel=channel, headless=True)
        for lang in ("en", "zh-TW"):
            for width, scheme in ((320, "light"), (1280, "dark")):
                exercise(browser.new_page(viewport={"width": width, "height": 860}, color_scheme=scheme), lang)
                print(f"{lang} · {width}px · {scheme} passed")
        browser.close()
