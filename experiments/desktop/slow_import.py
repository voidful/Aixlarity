"""What can a user do while waiting for a saved plan to appear?

Use two drafts that missed the heading check in collaboration_500.py. Hold
a real response *after* the helper has stored the plan, when a second request
would make a duplicate. This is a separate correctness check. The timing and
result of the original replay are never changed.
"""
import argparse
import json
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

from collaboration_500 import PRODUCTS, Replay
from panel import Error, address, expect, failure_location, project, require, sync_playwright, workspace_panel
from recap import desktop, environment


class Pending(Replay):
    def serve(self, route):
        if urlsplit(route.request.url).netloc != self.host:
            self.errors.append("outside request")
            return route.abort()
        call = route.request.post_data_json
        if call["method"] == "goals/create":
            self.pending.append(route)
            return
        return super().serve(route)


def exercise(browser, binary, number, case, locale):
    with tempfile.TemporaryDirectory(prefix="aix-import-delay-") as tmp, browser.new_context(
        locale=locale, viewport={"width": 1152, "height": 768}, reduced_motion="reduce",
    ) as ctx:
        root = Path(tmp).resolve()
        env = environment(root)
        folder, cli, _ = project(root, PRODUCTS[number][0], binary, env)
        cli(binary, "trust", "set", "trusted", folder)

        def stored():
            return json.loads(cli(binary, "goal", "list", "--json"))

        with desktop(binary, env, root) as server:
            link = address(server, folder, None)
            origin = urlsplit(link)
            require(origin.scheme == "http" and origin.hostname == "127.0.0.1", "Expected local helper")
            page = ctx.new_page()
            session = Pending(page, number, case, folder, False)
            session.pending = []
            session.host = origin.netloc

            def local(route):
                url = urlsplit(route.request.url)
                if (url.scheme, url.netloc) == (origin.scheme, origin.netloc):
                    return route.continue_()
                session.errors.append("outside request")
                return route.abort()

            ctx.route("**/*", local)
            page.goto(link)
            workspace_panel(page, "import")
            draft = json.dumps(session.spec, ensure_ascii=False)
            field = page.locator(".paste textarea")
            field.fill(draft)
            submit = page.locator(".paste button[type=submit]")
            status = page.locator(".paste [role=status]")
            require(stored() == [], "Expected an empty test project")
            submit.click()
            expect(status).to_contain_text("還沒開始執行" if locale == "zh-TW" else "have not started")
            first, = session.pending
            response = first.fetch(max_redirects=0)
            require(response.ok, "The helper must store the draft")
            saved, = stored()
            require(response.json()["result"]["goal"]["id"] == saved["id"], "Wrong goal")

            # Explicitly delay the reply past the original five-second heading
            # check. Try again on both sides of that deadline while it is held.
            start = page.evaluate("performance.now()")
            for elapsed in (0, 6000):
                if elapsed:
                    page.wait_for_function("t => performance.now() >= t", arg=start+elapsed, timeout=12000)
                expect(status).to_be_visible()
                expect(submit).to_be_disabled()
                expect(field).not_to_be_editable()
                expect(field).to_have_value(draft)
                field.evaluate("f => f.form.requestSubmit()")
            first.fulfill(response=response)
            expect(page.locator(".head h1")).to_have_text(session.title)
            expect(page.locator(".buttons.last .primary")).to_be_enabled()
            require(len(session.pending) == 1 and not session.errors, "Repeat request or page error")
            require(not session.commands and stored() == [saved], "Goal duplicated or changed")
            require(not cli("git", "status", "--porcelain"), "Project changed")
            return {"product_index": number, "case": case, "locale": locale, "held_ms": 6000,
                    "repeat_submits": 2, "create_requests": len(session.pending), "saved": 1,
                    "commands": 0, "project_unchanged": True}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    results = []
    with sync_playwright() as pw:
        for engine in ("chromium", "webkit", "firefox"):
            browser = getattr(pw, engine).launch()
            try:
                for number, case, locale in ((22, 9, "en-US"), (13, 10, "zh-TW")):
                    try:
                        result = exercise(browser, binary, number, case, locale)
                    except (AssertionError, Error, OSError, KeyError, ValueError) as error:
                        print(engine, number, case, failure_location(error))
                        return 1
                    results.append({"engine": engine, **result})
                    print(engine, number, case, "one saved plan, no execution", flush=True)
            finally:
                browser.close()
    args.output.write_text(json.dumps(results, indent=2)+"\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
