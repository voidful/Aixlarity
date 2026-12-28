"""Production site build and in-memory workerd. Intercept every browser request."""
import argparse
from contextlib import contextmanager
from http.client import HTTPConnection
from pathlib import Path
from subprocess import PIPE, Popen, check_output
from urllib.parse import urlparse
import hashlib
import json
import re

from playwright.sync_api import sync_playwright, expect

ROOT = Path(__file__).resolve().parents[2]


@contextmanager
def local_worker():
    with Popen(["node", "cloud/feedback/local.mjs"], cwd=ROOT, stdin=PIPE, stdout=PIPE, text=True) as worker:
        try:
            url = urlparse(worker.stdout.readline().strip())
            assert url.hostname == "127.0.0.1" and url.port
            yield url.port
        finally:
            worker.stdin.close()
            worker.wait(timeout=10)


def match_response(page, answer, key, calls, width):
    # The organizer starts with the stored record, which may have a
    # different property order. No private key is given to the analyzer.
    [row] = json.loads(check_output([
        "node", "--input-type=module", "-e",
        """import { draft } from './experiments/feedback/analyze.mjs';
        import { readFileSync } from 'node:fs';
        const answer = JSON.parse(readFileSync(0, 'utf8'));
        console.log(JSON.stringify(draft([{receipt: 'web-1', answer}])));""",
    ], cwd=ROOT, input=json.dumps(answer, sort_keys=True), text=True))
    assert row["checkedRealUse"] is False and not row["person"]
    assert page.is_hidden("#withdrawCode") and page.is_visible("#showMatch")
    page.evaluate("""canCopy => {
        Object.defineProperty(navigator, 'clipboard', {value: {writeText: async text => {
            if (!canCopy) throw Error('No clipboard access');
            window.copied = text;
        }}});
    }""", width > 390)
    page.click("#showMatch")
    expect(page.locator("#matchTitle")).to_be_focused()
    assert page.input_value("#matchCode") == row["sha256"]
    assert row["sha256"] != calls[0][1]["proof"]
    for selector in ["#withdrawCode", "#payload", "#withdrawPanel", "#privateShare", "#survey"]:
        assert page.is_hidden(selector)
    assert page.evaluate("""() => [...document.querySelectorAll('input,textarea,select')]
        .filter(el => el.getClientRects().length).map(el => el.id)""") == ["matchCode"]
    assert not page.evaluate("window.copied") and len(calls) == 2
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    assert page.evaluate("e => e.clientHeight >= e.scrollHeight", page.query_selector("#matchCode"))
    page.click("#copyMatch")
    expect(page.locator("#matchStatus")).not_to_be_empty()
    if width > 390:
        assert page.evaluate("window.copied") == row["sha256"]
    else:
        expect(page.locator("#matchCode")).to_be_focused()
        assert page.evaluate("e => e.selectionStart === 0 && e.selectionEnd === 64", page.query_selector("#matchCode"))
    page.click("#language")
    assert page.input_value("#matchCode") == row["sha256"] and page.is_hidden("#payload")
    assert key not in page.inner_text("body") and key not in page.url and row["sha256"] not in page.url
    page.click("#language")
    page.click("#backToResponse")
    expect(page.locator("#showMatch")).to_be_focused()
    assert page.input_value("#matchCode") == "" and page.is_hidden("#withdrawCode")
    assert len(calls) == 2 and page.evaluate("!localStorage.length && !sessionStorage.length")
    page.click("#revealCode")
    assert page.is_visible("#withdrawCode") and page.input_value("#withdrawCode") == key
    page.click("#revealCode")
    assert page.is_hidden("#withdrawCode")


def run(page, port, lang, width):
    calls, errors = [], []
    rejected = []
    page.on("pageerror", lambda e: errors.append(str(e)))

    def intercept(route, request):
        url = urlparse(request.url)
        if url.hostname == "aixlarity.com" and url.path in (
            "/feedback/index.html", "/feedback/feedback.css", "/feedback/feedback.js", "/feedback/online.js",
        ):
            return route.fulfill(path=str(ROOT / "docs" / url.path[1:]))
        if url.hostname != "feedback.aixlarity.com" or url.query or url.path not in (
            "/v1/responses", "/v1/withdrawals",
        ) or request.method != "POST":
            errors.append("Unexpected network request")
            return route.abort()
        assert not request.headers.get("cookie") and not request.headers.get("referer")
        headers = {"Origin": request.header_value("origin"), "Content-Type": request.header_value("content-type")}
        assert headers["Origin"] == "https://aixlarity.com"
        if not rejected:
            # A release may reach the website before an older relay recognizes
            # its build. A refusal must preserve the exact answer locally.
            rejected.append(json.loads(request.post_data)["answer"])
            return route.fulfill(status=400, body="{}", headers={
                "access-control-allow-origin": headers["Origin"], "content-type": "application/json",
            })
        conn = HTTPConnection("127.0.0.1", port, timeout=4)
        conn.request("POST", url.path, request.post_data, headers)
        result = conn.getresponse()
        data = result.read()
        conn.close()
        calls.append((url.path, json.loads(request.post_data), result.status))
        # Lose the initial acknowledgment after the real local write.
        if len(calls) == 1:
            return route.abort()
        return route.fulfill(status=result.status, body=data, headers={
            name: value for name, value in result.getheaders() if name.lower() in
            ("access-control-allow-origin", "content-type", "cache-control")
        })

    page.route("**/*", intercept)
    page.set_default_timeout(5000)
    url = "https://aixlarity.com/feedback/index.html?lang=" + lang
    page.goto(url + "#surface=desktop&build=app-v0.23.0&confirmSend=on&withdraw=on")
    assert not page.locator("#confirmSend").is_checked()
    assert not page.locator("#confirmWithdrawal").is_checked()
    answers = dict(source="simulation", domain="web", task="monitor", progress="partial", action="yes",
                   blocker="status", outcome="stopped", satisfaction="2", alternative="muse",
                   otherSatisfaction="4", choice="alternative")
    for name, value in answers.items():
        page.locator(f"select[name={name}]").select_option(value)
    page.check("input[name=consent]")
    page.click("button[type=submit]")
    assert page.locator("#online").is_hidden()
    assert page.is_hidden("#showMatch") and page.is_hidden("#matchView")
    page.click("#edit")
    page.select_option("[name=source]", "real")
    page.click("button[type=submit]")
    assert page.locator("#online").is_visible() and page.locator("#send").is_disabled()
    first = page.input_value("#withdrawCode")
    assert not rejected and page.is_hidden("#saveInstead")
    page.check("#confirmSend")
    page.click("#send")
    expect(page.locator("#saveOriginal")).to_be_visible()
    assert page.is_hidden("#showMatch")
    with page.expect_download() as event:
        page.click("#saveOriginal")
    copy = json.loads(event.value.path().read_text())
    assert rejected == [copy] and copy == json.loads(page.input_value("#payload"))
    assert copy["build"] == "app-v0.23.0" and first not in json.dumps(copy)
    assert not calls and page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    page.click("#edit")
    page.click("button[type=submit]")
    assert page.is_hidden("#saveInstead") and page.get_attribute("#saveOriginal", "href") is None
    assert not page.is_checked("#confirmSend")
    key = page.input_value("#withdrawCode")
    assert re.fullmatch("ax1-[0-9a-f]{32}", key) and key != first
    answer = json.loads(page.input_value("#payload"))
    assert key not in page.input_value("#payload")
    with page.expect_download() as event:
        page.click("#saveCode")
    receipt = event.value.path().read_text()
    assert key in receipt and answer["id"] not in receipt
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    assert calls == []
    page.check("#confirmSend")
    page.click("#send")
    expect(page.locator("#sendStatus")).to_contain_text("無法確認" if lang == "zh-TW" else "unconfirmed")
    assert page.is_hidden("#saveInstead")
    assert page.is_hidden("#edit") and page.is_hidden("#share")
    assert page.is_hidden("#showMatch")
    page.click("#send")
    expect(page.locator("#sendStatus")).to_contain_text("已收到" if lang == "zh-TW" else "Received")
    assert len(calls) == 2 and calls[0][2] == 201 and calls[1][2] == 200
    assert calls[0][1] == calls[1][1] == {
        "permission": "private-90d-v1", "answer": answer,
        "proof": hashlib.sha256(key.encode()).hexdigest()
    }
    assert page.is_hidden("#send") and page.is_hidden("#previewTitle")
    match_response(page, answer, key, calls, width)
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    page.click("#language")
    assert ("Received" if lang == "zh-TW" else "已收到") in page.inner_text("#sendStatus")
    assert page.input_value("#withdrawCode") == key
    assert page.evaluate("!localStorage.length && !sessionStorage.length")
    page.click("#useCode")
    assert page.input_value("#withdrawInput") == key and page.is_disabled("#withdraw")
    if width <= 390:
        page.goto(url + "#withdraw")
        page.reload()
        assert page.input_value("#withdrawInput") == ""
        assert page.is_visible("#withdrawInput")
        page.fill("#withdrawInput", key)
    page.check("#confirmWithdrawal")
    page.fill("#withdrawInput", "typo")
    assert not page.is_checked("#confirmWithdrawal")
    page.check("#confirmWithdrawal")
    page.click("#withdraw")
    assert len(calls) == 2
    page.fill("#withdrawInput", key.upper())
    page.check("#confirmWithdrawal")
    page.click("#withdraw")
    expect(page.locator("#withdrawStatus")).to_have_text(re.compile("已撤回|Withdrawn"))
    assert page.is_hidden("#showMatch") and page.is_hidden("#matchView")
    assert len(calls) == 3 and calls[-1] == ("/v1/withdrawals", {"key": key}, 204)
    assert key not in page.url and not errors, errors
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    page.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    engine = parser.parse_args().browser
    with local_worker() as port, sync_playwright() as pw:
        channel = "chrome" if engine == "chromium" and not Path(pw.chromium.executable_path).is_file() else None
        browser = getattr(pw, engine).launch(channel=channel, headless=True)
        for lang in ("zh-TW", "en"):
            for width, theme in ((320, "light"), (1280, "dark")):
                run(browser.new_page(viewport={"width": width, "height": 860}, color_scheme=theme,
                                     service_workers="block"), port, lang, width)
                print(lang, width, theme, "consent · lost reply · retry · private matching · withdrawal OK")
        browser.close()
