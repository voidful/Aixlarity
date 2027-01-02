"""Deliberately interrupt real composer operations. Never connect to a provider.

Use --idle-seconds 600 for the full idle pass. Only IDs and counts, never
request text, recorded credentials, device paths or response bodies are logged.
"""

import argparse
import asyncio
import threading
import time
from pathlib import Path

from lab import Lab, ThreadingHTTPServer, response
from playwright.async_api import Error as BrowserError
from playwright.async_api import async_playwright

UI = Path(__file__).resolve().parents[2] / "crates/aixlarity-cli/ui"
PROMPT = ".wish textarea[name=text]"
SEND = ".wish button[type=submit]"
TEXT = "新增問卷搜尋，補上測試。<b>字面</b> 📌 e\u0301\nKeep login intact. "


async def trial(browser, base, case, idle):
    context = await browser.new_context(
        viewport=(
            {"width": 320, "height": 540}
            if case == "touch-keys"
            else {"width": 1050, "height": 710}
        ),
        has_touch=case == "touch-keys",
        locale="zh-TW",
        color_scheme="dark",
    )
    page = await context.new_page()
    page.set_default_timeout(10000)
    calls, errors, checks = [], [], []
    old_quota = True

    async def rpc(route):
        payload = route.request.post_data_json
        method, params = payload["method"], payload.get("params") or {}
        if method == "goals/plan":
            calls.append(params)
            if case == "offline" and len(calls) == 1:
                return await route.abort("internetdisconnected")
            if case in ("double-100", "double-1000"):
                await asyncio.sleep(1.6)
            return await route.fulfill(json={"error": "Test only"})
        if method == "goals/executors":
            checks.append(params.get("funding"))
        result = response(method, params, spent=not old_quota)
        if case == "large" and method == "goals/list":
            result["goals"] = [
                {
                    "id": f"goal-{i:04}",
                    "title": "很多測試資料 " + str(i) + "計畫" * 45,
                    "updated_at": int(time.time() * 1000),
                    "state": "draft",
                    "needs": [],
                    "counts": {"total": 3, "integrated": 1},
                }
                for i in range(800)
            ]
        await route.fulfill(json={"result": result, "at": int(time.time() * 1000)})

    await page.route("**/api/call", rpc)

    def failure(err):
        errors.append(type(err).__name__)
        print("client", str(err.stack).splitlines()[:3], flush=True)

    page.on("pageerror", failure)

    async def ready():
        await page.locator(PROMPT).wait_for()
        await page.locator(".inspector .tools").wait_for()

    try:
        await page.goto(base + "/#project=/work/Recipe")
        await ready()
        text = TEXT * 600 if case == "large" else TEXT
        editor = page.locator(PROMPT)
        send = page.locator(SEND)
        if case == "touch-keys":
            # A touch screen may also have a hardware keyboard. On entry
            # it must not raise the virtual keyboard or switch who pays.
            assert await page.evaluate("document.activeElement===document.body")
            await page.keyboard.press("Shift+Tab")
            source = page.locator(".funding button").last
            assert await source.evaluate("e=>e===document.activeElement")
            assert await source.get_attribute("aria-pressed") == "false"
            assert not calls and "api" not in checks
            await page.keyboard.press("Enter")
            await ready()
            assert await editor.evaluate("e=>e===document.activeElement")
        else:
            await editor.focus()
        await page.keyboard.insert_text(text)
        await page.wait_for_timeout(140)
        assert await editor.input_value() == text and not calls
        assert not await page.locator(".draft b", has_text="字面").count()
        print(case, "entered", flush=True)
        if case == "touch-keys":
            await page.keyboard.press("Control+Enter")
            await page.wait_for_timeout(350)
            assert len(calls) == 1 and calls[0]["funding"] == "api"
            assert calls[0]["text"] == text and 0 < calls[0]["budget_usd"] <= 5
        elif case == "steppers":
            await page.locator(".funding button").last.click()
            await ready()
            await page.locator(".api-cap").click()
            budget = page.locator("[name=budget]")
            before = float(await budget.input_value())
            await budget.press("ArrowDown")
            await page.wait_for_timeout(100)
            assert float(await budget.input_value()) == before - 1, (
                await budget.input_value()
            )
            await budget.fill("")
            await page.wait_for_timeout(100)
            assert not await budget.input_value()
            await budget.press("Tab")
            await page.wait_for_timeout(100)
            assert float(await budget.input_value()) == before
            assert not calls
        elif case == "reprice":
            # Simulate a last-moment team update and Tab to budget in one
            # event loop turn. Typing must replace the refreshed suggestion.
            await page.locator(".advanced > summary").click()
            budget = page.locator("[name=budget]")
            old = await budget.input_value()
            await editor.evaluate("""input => {
                input.value = 'Update UI, API, docs, iOS and tests';
                input.dispatchEvent(new Event('input', {bubbles: true}));
                input.form.elements.namedItem('budget').focus();
            }""")
            await page.wait_for_function(
                "old=>document.querySelector('[name=budget]').value!==old", arg=old
            )
            await page.keyboard.insert_text("8")
            assert await budget.input_value() == "8", await budget.input_value()
            await send.click()
            await page.wait_for_timeout(350)
            assert len(calls) == 1 and calls[0]["budget_usd"] == 8
        elif case == "replace":
            # Pointer focus differs from Tab focus in the macOS web view.
            # Use a real click and typing, never a scripted .fill or selectAll.
            await page.locator(".funding button").last.click()
            await ready()
            await page.locator(".advanced > summary").click()
            budget = page.locator("[name=budget]")
            await budget.click()
            await page.keyboard.insert_text("1.25")
            assert await budget.input_value() == "1.25"
            await page.locator("[name=parallel]").click()
            await page.keyboard.type("2")
            await send.click()
            await page.wait_for_timeout(350)
            assert (
                len(calls) == 1
                and calls[0]["budget_usd"] == 1.25
                and calls[0]["workers"] == 2
            ), calls
        elif case == "type-limit":
            await page.keyboard.press("Tab")
            assert await page.locator("[name=review-first]").evaluate(
                "e=>e===document.activeElement"
            )
            await page.keyboard.press("Shift+Tab")
            assert await editor.evaluate("e=>e===document.activeElement")
            await page.keyboard.press("Shift+Tab")
            jump = page.locator("[data-type-limit]")
            assert await jump.evaluate("e=>e===document.activeElement")
            await jump.dispatch_event("keydown", {"key": "4", "isComposing": True})
            assert not await page.locator("[name=budget]").is_visible()
            await page.keyboard.type("1.25")
            assert await page.locator("[name=budget]").input_value() == "1.25"
            await page.keyboard.press("Tab")
            await page.keyboard.type("2")
            await page.keyboard.press("Control+Enter")
            await page.wait_for_timeout(350)
            assert (
                len(calls) == 1
                and calls[0]["budget_usd"] == 1.25
                and calls[0]["workers"] == 2
            )
        elif case == "skip":
            press = page.keyboard.press
            await press("Shift+Tab")
            assert await page.locator(".skip-setting").first.evaluate(
                "e=>e===document.activeElement"
            )
            await press("Enter")
            assert await page.locator("[name=budget]").evaluate(
                "e=>e===document.activeElement"
            )
            await page.keyboard.insert_text("1.25")
            await press("Tab")
            assert await page.locator("[name=parallel]").evaluate(
                "e=>e===document.activeElement"
            )
            await page.keyboard.insert_text("2")
            await press("Tab")
            await press("Enter")
            assert not calls and await send.evaluate("e=>e===document.activeElement")
            await press("Enter")
            await page.wait_for_timeout(400)
            assert (
                len(calls) == 1
                and calls[0]["budget_usd"] == 1.25
                and calls[0]["workers"] == 2
            )
        elif case == "project":
            await editor.fill("")
            await page.wait_for_timeout(70)
            await page.set_viewport_size({"width": 320, "height": 540})
            await page.locator(".switch-project").click()
            await page.locator(".welcome .draft textarea").fill(TEXT)
            await page.locator(".recent .goals li button").first.click()
            await ready()
            assert await page.evaluate("window.scrollY==0")
            assert await page.input_value(PROMPT) == text
        elif case == "shortcuts":
            press = page.keyboard.press

            async def jump(choice, destination):
                await press("Control+k")
                await page.locator("dialog.jump-list[open]").wait_for()
                await press(choice)
                assert await page.locator(destination).evaluate(
                    "e=>e===document.activeElement"
                )

            await editor.dispatch_event(
                "keydown", {"key": "k", "ctrlKey": True, "isComposing": True}
            )
            assert not await page.locator(".jump-list").is_visible()
            await press("Control+k")
            await page.locator(".jump-list").wait_for()
            await press("ArrowUp")
            assert await page.locator("[data-jump=V]").evaluate(
                "e=>e===document.activeElement"
            )
            await press("Escape")
            await page.locator(".jump-list").wait_for(state="hidden")
            assert await editor.evaluate("e=>e===document.activeElement")
            await jump("b", "[name=budget]")
            await page.keyboard.insert_text("1.25")
            await jump("n", "[name=parallel]")
            await page.keyboard.insert_text("2")
            await jump("q", ".funding [aria-pressed=true]")
            await jump("e", PROMPT)
            assert (await page.input_value("[name=budget]")) == "1.25"
            assert (await page.input_value("[name=parallel]")) == "2"
            assert (
                await editor.input_value() == text
                and not calls
                and checks == ["client"]
            )
        elif case in ("idle", "expired"):
            # The old quota expires after two minutes. Exercise a virtual
            # time jump on each engine and also a separate real 10-minute
            # background pass. Headless Chromium keeps both tabs visible
            # unless explicitly moved out of the active lifecycle.
            session = None
            if case == "expired":
                await page.clock.install()
                await page.clock.fast_forward(601000)
            elif browser.browser_type.name == "chromium":
                session = await context.new_cdp_session(page)
                await session.send("Page.setWebLifecycleState", {"state": "frozen"})
            old_quota = False
            start = time.monotonic()
            tab = await context.new_page()
            await tab.bring_to_front()
            if case == "idle":
                await asyncio.sleep(idle)
            if session:
                await session.send("Page.setWebLifecycleState", {"state": "active"})
                await session.detach()
            hidden = await page.evaluate("document.hidden")
            await page.bring_to_front()
            await tab.close()
            print(
                "elapsed",
                round(time.monotonic() - start),
                "lifecycle",
                "frozen" if session else "visible" if not hidden else "hidden",
                flush=True,
            )
            assert not calls and await editor.input_value() == text
            print(
                "visible planner",
                await page.input_value("[name=executor]"),
                "checks",
                len(checks),
                flush=True,
            )
            await send.click()
            if case == "expired" or idle >= 61:
                await page.wait_for_timeout(400)
                print(
                    "after refresh",
                    await page.input_value("[name=executor]"),
                    "checks",
                    len(checks),
                    "starts",
                    len(calls),
                    flush=True,
                )
                assert not calls
                await page.locator(".draft [role=alert]").wait_for()
                assert (
                    not calls
                    and checks == ["client", "client"]
                    and await editor.input_value() == text
                )
                assert await page.input_value("[name=executor]") == "claude"
                await send.click()
                await page.wait_for_timeout(300)
                assert len(calls) == 1 and calls[0]["executor"] == "claude"
        elif case == "reload":
            await page.locator(".funding button").last.click()
            await page.locator(".tools").wait_for()
            await page.reload()
            await ready()
            assert await editor.input_value() == text and not calls
            assert await page.is_checked("[name=review-first]")
            assert (
                await page.locator(".funding button").first.get_attribute(
                    "aria-pressed"
                )
                == "true"
            )
        elif case == "back":
            await page.locator("button.switch-project").click()
            await page.locator(".welcome").wait_for()
            await page.go_back()
            await ready()
            assert await editor.input_value() == text and not calls
        elif case == "offline":
            await send.click()
            await page.wait_for_timeout(450)
            assert len(calls) == 1 and await editor.input_value() == text
            await send.click()
            await page.wait_for_timeout(420)
            assert len(calls) == 2 and calls[0]["submission"] == calls[1]["submission"]
        elif case.startswith("double-"):
            area = await send.bounding_box()
            x, y = area["x"] + area["width"] / 2, area["y"] + area["height"] / 2
            await page.mouse.click(x, y)
            await page.wait_for_timeout(int(case.split("-")[1]))
            await page.mouse.click(x, y)
            await page.wait_for_timeout(1850)
            assert len(calls) == 1
        elif case == "ime":
            await editor.dispatch_event(
                "keydown",
                {"key": "Enter", "ctrlKey": True, "isComposing": True, "bubbles": True},
            )
            await page.wait_for_timeout(100)
            assert not calls
            await editor.press("Enter")
            assert (await editor.input_value()).endswith("\n") and not calls
            await editor.press("Control+Enter")
            await page.wait_for_timeout(280)
            assert len(calls) == 1
        elif case == "large":
            assert await page.locator(".rail-history li").count() <= 10
            await page.locator("button.nav-row").nth(1).click()
            await page.locator(".history li").last.wait_for(state="attached")
            assert await page.locator(".history ul.goals > li").count() == 800
            await page.locator("button.nav-row").first.click()
            await editor.wait_for()
            assert await editor.input_value() == text
            assert await page.evaluate("document.body.scrollWidth<=window.innerWidth")
            await send.click()
            await page.wait_for_timeout(350)
            assert len(calls) == 1 and calls[0]["text"] == text
        assert not errors, errors
        print(
            case, "PASS", len(calls), "requests", len(checks), "preflights", flush=True
        )
    finally:
        await context.close()


async def main(options):
    server = ThreadingHTTPServer(("127.0.0.1", 0), Lab)
    server.ui = UI
    server.recovered = False
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        async with async_playwright() as pw:
            launch = (
                {"firefox_user_prefs": {"accessibility.tabfocus": 7}}
                if options.engine == "firefox"
                else {}
            )
            browser = await getattr(pw, options.engine).launch(**launch)

            async def exercise(case):
                await trial(
                    browser,
                    f"http://127.0.0.1:{server.server_port}",
                    case,
                    options.idle_seconds,
                )

            failures = []
            for case in options.cases or [
                "touch-keys",
                "steppers",
                "reprice",
                "replace",
                "type-limit",
                "skip",
                "project",
                "expired",
                "shortcuts",
                "ime",
                "reload",
                "back",
                "offline",
                "double-100",
                "double-1000",
                "large",
            ]:
                if case not in {
                    "touch-keys",
                    "steppers",
                    "reprice",
                    "replace",
                    "type-limit",
                    "skip",
                    "project",
                    "expired",
                    "shortcuts",
                    "ime",
                    "reload",
                    "back",
                    "offline",
                    "double-100",
                    "double-1000",
                    "large",
                    "idle",
                }:
                    raise ValueError("Unknown case: " + case)
                try:
                    await exercise(case)
                except (BrowserError, AssertionError, ValueError, TimeoutError) as err:
                    print(
                        case,
                        "FAIL",
                        type(err).__name__,
                        str(err).splitlines()[:1],
                        flush=True,
                    )
                    failures.append(case)
            await browser.close()
            if failures:
                raise SystemExit("Failed: " + ", ".join(failures))
    finally:
        server.shutdown()
        server.server_close()


if __name__ == "__main__":
    args = argparse.ArgumentParser()
    args.add_argument(
        "cases",
        nargs="*",
        help="touch-keys steppers reprice replace type-limit skip project expired shortcuts ime reload back offline double-100 double-1000 large idle",
    )

    args.add_argument(
        "--engine", choices=["chromium", "webkit", "firefox"], default="chromium"
    )
    args.add_argument("--idle-seconds", type=int, default=600)
    asyncio.run(main(args.parse_args()))
