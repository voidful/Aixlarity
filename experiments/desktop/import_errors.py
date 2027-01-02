"""Compare file, paste and ticket-edit diagnostics in real desktop sessions.

No agent executes. Trust is limited to each temporary project, the server
sees an isolated home, and the browser accepts only loopback requests.
"""

import argparse
import json
import re
import shutil
import subprocess
import tempfile
from copy import deepcopy
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from panel import address, expect, project, require, sync_playwright, workspace_panel
from recap import DesktopTab, desktop, environment, fixtures


def invalid(goal):
    # Use a narrow set of local examples. Never use a participant's draft.
    yield "blank", " "
    yield "unfinished", "{"
    yield "comma", '{"executor":"fake",}'
    yield "missing", "{}"
    yield "extra", json.dumps(goal, ensure_ascii=False) + " {}"
    yield "list", "[7]"
    yield "key", '{executor:"fake"}'
    yield "type", '{"executor":"fake","tickets":false}'
    yield "twice", '{"executor":"fake","executor":"fake"}'
    yield "negative", '{"executor":"fake","limits":{"tries":-1}}'
    yield "quoted", '{"at line 27 column 8": "🙂"}'
    yield "interrupted", '{"executor":"fake",\n' + "\n" * 80 + '  "title" "測試📍選取整行"\n' + "\n" * 80 + "}"
    yield "multibyte", '{"title":"規劃 🙂",\r\n  "tickets": ["第一行🪴", {"title": ERROR}]\r\n}'
    yield "escape", r'{"title":"\q"}'
    yield "multi", '{"title":"模式\n接續"}'
    yield "end", '{"executor":"fake",\n'
    for name, field, value in (
        ("id", "id", "a b"),
        ("title", "title", ""),
        ("checks", "checks", []),
        ("unknown", "depends_on", ["nogate"]),
        ("cycle", "depends_on", [goal["tickets"][0]["id"]]),
        ("instructions", "instructions", ""),
        ("duplicate", "id", goal["tickets"][1]["id"]),
        ("scope", "mandate", {"write": ["../oops"]}),
        ("write", "mandate", {"write": []}),
        ("write-type", "mandate", {"write": False}),
        ("ticket-key", "execut0r", "fake"),
        ("check", "checks", [{"name": "check"}]),
    ):
        bad = deepcopy(goal)
        bad["tickets"][0][field] = value
        yield name, json.dumps(bad, ensure_ascii=False, indent=2)
    for name, field, value in (
        ("tickets", "tickets", []),
        ("workers", "limits", {"workers": 0}),
        ("tries", "limits", {"tries": 0}),
        ("goal", "title", ""),
        ("typo", "limitz", {}),
        ("budget", "limits", {"budget_usd": -1}),
        ("limit", "limits", {"sandbox": "other"}),
    ):
        yield name, json.dumps({**goal, field: value}, ensure_ascii=False, indent=2)


def file_error(binary, env, folder, contents, locale):
    path = folder / "範例.json"
    path.write_text(contents, encoding="utf-8")
    run = subprocess.run(
        [binary, "goal", "run", path.name], cwd=folder, input="n\n", timeout=15,
        env={**env, "AIXLARITY_LANG": locale, "NO_COLOR": "1"}, text=True, capture_output=True,
    )
    prefix = "錯誤：" if locale == "zh-TW" else "error: "
    require(run.returncode == 1 and run.stderr.startswith(prefix), repr(run.stderr[:200]))
    return run.stderr[len(prefix):].strip()


def exercise(browser, binary, goal, locale, width, shots):
    tw = locale == "zh-TW"
    with tempfile.TemporaryDirectory(prefix="aix-import-") as temp, browser.new_context(
        locale=locale, viewport={"width": width, "height": 760}, reduced_motion="reduce",
        has_touch=tw, color_scheme="dark" if tw else "light",
    ) as ctx:
        root = Path(temp).resolve()
        env = environment(root)
        folder, command, _ = project(root, "Practice", binary, env)
        command(binary, "trust", "set", "trusted", folder)
        # A checked-in *goal.json is read independently of the paste form.
        # Check that it is disabled and explains the same error before any edit.
        saved = '{"title":"訂單📍",\n  "tickets":false\n}'
        saved_error = file_error(binary, env, folder, saved, locale)
        (folder / "範例.json").rename(folder / "shop-goal.json")
        command("git", "add", "shop-goal.json")
        command("git", "commit", "-qm", "Invalid goal fixture")
        errors = []
        with desktop(binary, env, root) as server:
            link = address(server, folder, None)
            origin = urlsplit(link)
            require(origin.hostname == "127.0.0.1", "Expected loopback")

            pending = []

            def route(request):
                url = urlsplit(request.request.url)
                if url.scheme != "http" or url.netloc != origin.netloc:
                    errors.append("Outside request")
                    return request.abort()
                if url.path == "/api/call":
                    body = request.request.post_data_json
                    if body["method"] == "goals/create" and body["params"].get("json") == "{":
                        pending.append(request)
                        return
                    if body["method"] == "goals/executors":
                        return request.fulfill(json={"result": {"executors": [{"id": "fake", "models": []}]}})
                    if body["method"] == "goals/command" and body["params"]["command"]["do"] not in {"edit", "revise"}:
                        errors.append("Unexpected action")
                        return request.abort()
                return request.continue_()

            ctx.route("**/*", route)
            page = ctx.new_page()
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.set_default_timeout(6000)
            page.goto(link)
            expect(page.locator("html")).to_have_attribute("lang", "zh-Hant" if tw else "en")
            workspace_panel(page, "import")
            listed = page.locator(".goals button").filter(has_text="shop-goal.json")
            expect(listed).to_be_disabled()
            expect(listed.locator(".dim")).to_have_text(saved_error)
            field = page.locator(".paste textarea")
            submit = page.locator(".paste button[type=submit]")
            location = page.locator(".import-problem button")
            alert = page.locator("#import-problem[role=alert]")
            count = lines = 0
            for key, value in invalid(goal):
                value = value.replace("\r\n", "\n")
                expected = file_error(binary, env, folder, value, locale)
                if tw:
                    require(re.search("[一-鿿]", expected), f"{key}: {expected}")
                field.fill(value)
                expect(alert).to_have_count(0)
                expect(field).not_to_have_attribute("aria-invalid", "true")
                submit.click()
                if key == "unfinished":
                    # Hold only the test request until the user can see it is pending.
                    status = page.locator(".paste [role=status]")
                    expect(status).to_contain_text("還沒開始執行" if tw else "have not started")
                    expect(submit).to_be_disabled()
                    expect(field).not_to_be_editable()
                    field.evaluate("e => e.form.requestSubmit()")
                    require(len(pending) == 1, "Duplicate import")
                    pending.pop().continue_()
                    expect(status).to_have_count(0)
                expect(alert, key).to_have_text(expected)
                expect(field).to_have_value(value)
                expect(field).to_have_attribute("aria-invalid", "true")
                expect(field).to_have_attribute("aria-describedby", "import-problem")
                match = re.search(r"^JSON 第 (\d+) 行" if tw else r" at line (\d+) column \d+$", expected)
                if match:
                    line = int(match[1])
                    expect(location).to_have_text(f"選取第 {line} 行" if tw else f"Select line {line}")
                    if tw:
                        require(location.bounding_box()["height"] >= 44, "Small touch target")
                        location.tap()
                    else:
                        location.focus()
                        location.press("Enter")
                    expect(field).to_be_focused()
                    start, stop, selected, visible = field.evaluate("""e => {
                        const {selectionStart: a, selectionEnd: b} = e;
                        const row = e.value.slice(0, a).split('\\n').length - 1;
                        const mid = (row + 0.5) * parseFloat(getComputedStyle(e).lineHeight) - e.scrollTop;
                        return [a, b, e.value.slice(a,b), mid >= 0 && mid <= e.clientHeight];
                    }""")
                    before = "".join(part + "\n" for part in value.split("\n")[:line-1])
                    require(start == len(before.encode("utf-16-le")) // 2, f"{key}: incorrect selection start")
                    require(selected == value.split("\n")[line-1] and visible, f"{key}: {line} {start}–{stop} {visible}")
                    if shots and key == "interrupted":
                        shots.mkdir(exist_ok=True, parents=True)
                        page.locator(".paste").screenshot(path=shots / f"paste-{locale}.png")
                    lines += 1
                else:
                    expect(location).to_have_count(0)
                require(page.evaluate("document.documentElement.scrollWidth <= innerWidth"), f"{key}: overflow")
                count += 1

            field.fill(json.dumps(goal, ensure_ascii=False))
            expect(alert).to_have_count(0)
            submit.click()
            expect(page.locator(".head h1")).to_have_text(goal["title"])
            page.locator('button.clip[data-index="0"]').first.click()
            page.locator(".acts").get_by_role("button", name="編輯" if tw else "Edit", exact=True).click()
            scope = page.locator('form.drawer [name="write"]')
            original = scope.input_value()
            scope.fill("../oops")
            page.click("form.drawer button[name=save]")
            expect(page.locator("form.drawer [role=alert]")).to_contain_text("相對路徑" if tw else "../oops")
            expect(scope).to_have_value("../oops")
            expect(scope).to_be_focused()
            expect(scope).to_have_attribute("aria-describedby", "ticket-problem")
            expect(scope).to_have_attribute("aria-invalid", "true")
            require(scope.evaluate("""e => {
                const a = e.getBoundingClientRect();
                const b = e.closest('.fields').getBoundingClientRect();
                return a.top >= b.top - 1 && a.bottom <= b.bottom + 1;
            }"""), "Error location is outside the visible form")
            require(page.locator("form.drawer footer").evaluate("""footer => {
                const save = footer.querySelector('[name=save]');
                const range = document.createRange();
                range.selectNodeContents(save);
                return range.getClientRects().length === 1 &&
                    footer.scrollWidth <= footer.clientWidth &&
                    footer.querySelector('[role=alert]').clientHeight > 0;
            }"""), "Action or validation message was clipped")
            if shots:
                page.locator("form.drawer").screenshot(path=shots / f"edit-{locale}.png")
            scope.fill(original)
            expect(page.locator("form.drawer [role=alert]")).to_have_count(0)
            expect(scope).not_to_have_attribute("aria-invalid", "true")
            host = page.locator('form.drawer [name="network"]')
            host.fill("https://example.invalid")
            page.click("form.drawer button[name=save]")
            expect(host).to_be_focused()
            expect(host).to_have_attribute("aria-invalid", "true")
            expect(page.locator("#ticket-problem")).to_contain_text("主機名稱" if tw else "host name")
            host.fill("")
            page.click("form.drawer button[name=save]")
            expect(page.locator("form.drawer")).to_have_count(0)
            expect(page.locator(".buttons.last .primary")).to_be_enabled()
            require(not errors, str(errors))
            print(f"OK {locale} · {width}px · {count} file/paste pairs · {lines} selections · edit and save", flush=True)


def same_title(browser, binary, goal, count=8):
    """Start drafts from independent windows, then check their identities after a restart."""
    with tempfile.TemporaryDirectory(prefix="aix-duplicate-") as temp:
        root = Path(temp).resolve()
        env = environment(root)
        folder, command, _ = project(root, "Library", binary, env)
        command(binary, "trust", "set", "trusted", folder)
        ids, requests, tabs = {}, [], []

        def hold(route):
            if route.request.post_data_json["method"] == "goals/create":
                requests.append(route)
                return
            route.fallback()

        with desktop(binary, env, root) as server:
            try:
                for index in range(count):
                    spec = deepcopy(goal)
                    spec["title"] = "核對口述歷史"
                    spec["tickets"][0]["title"] = f"館藏 {index+1}"
                    locale = "zh-TW" if index % 2 == 0 else "en-US"
                    tab = DesktopTab(browser, address(server, folder, None), locale, 1024, spec)
                    tabs.append(tab)
                    page = tab.page
                    page.route("**/api/call", hold)
                    workspace_panel(page, "import")
                    page.fill(".paste textarea", json.dumps(spec, ensure_ascii=False))
                    page.click(".paste button[type=submit]")
                    expect(page.locator(".paste [role=status]")).to_be_visible()
                require(len(requests) == count, "One import per window expected")
                for request in requests:
                    request.fallback()  # the usual fixture and loopback checks still apply
                for tab in tabs:
                    expect(tab.page.locator(".head h1")).to_have_text(tab.goal["title"], timeout=10000)
                    expect(tab.page.locator(".buttons.last .primary")).to_be_enabled()
                    key = parse_qs(urlsplit(tab.page.url).fragment)["goal"][0]
                    require(key not in ids, "A window reused another draft")
                    ids[key] = tab.goal
            finally:
                for tab in tabs:
                    tab.close()
        with desktop(binary, env, root) as server:
            for key, spec in ids.items():
                tab = DesktopTab(browser, address(server, folder, key), "zh-TW", 1024, spec)
                try:
                    expect(tab.page.locator(".head h1")).to_have_text(spec["title"])
                    expect(tab.page.locator('button.clip[data-index="0"]').first).to_have_attribute(
                        "aria-label", re.compile(re.escape(spec["tickets"][0]["title"]))
                    )
                    expect(tab.page.locator(".buttons.last .primary")).to_be_enabled()
                finally:
                    tab.close()
        require(command("git", "status", "--porcelain") == "", "A draft changed the workspace")
        print(f"OK {len(ids)} concurrent drafts · same title · distinct tickets after restart", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/aixlarity"))
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--same-title", action="store_true", help="also race eight independent imports")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    cases = fixtures()
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    executable = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    options = {"executable_path": executable} if args.browser == "chromium" and executable else {}
    with sync_playwright() as pw, getattr(pw, args.browser).launch(**options) as browser:
        exercise(browser, binary, cases["shop", "zh-Hant"], "zh-TW", 320, args.screenshots)
        exercise(browser, binary, cases["notes", "en"], "en-US", 1280, args.screenshots)
        if args.same_title:
            same_title(browser, binary, cases["archive", "zh-Hant"])


if __name__ == "__main__":
    main()
