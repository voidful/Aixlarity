"""Import the site's goals into the desktop helper, starting from an empty folder."""

import argparse
import json
import subprocess
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

from verify import HERE, PACKAGE, environment, read_cases, require


def exercise(browser, binary, case, i):
    edition = "en" if case["lang"] == "en" else ""
    example = HERE.parents[1] / "docs" / edition / "try" / "goals" / (case["id"] + ".json")
    goal = example.read_text(encoding="utf-8")
    require(json.loads(goal) == case["goal"], "Downloaded goal differs from the verified exercise")
    with tempfile.TemporaryDirectory(prefix="practice-ui-") as tmp:
        root = Path(tmp).resolve()
        env = environment(root)
        folder = root / "home" / "Practice"
        folder.mkdir()
        with subprocess.Popen(
            [binary, "app", "--shell"], env=env, cwd=root, stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True,
        ) as server:
            ctx = browser.new_context(locale="en" if edition else "zh-TW", viewport={"width": 1280, "height": 900})
            try:
                server.stdin.write("link\n")
                server.stdin.flush()
                link = next(obj["link"] for obj in map(json.loads, server.stdout) if "link" in obj)
                require(urlsplit(link).hostname == "127.0.0.1", "Expected a local link")
                errors = []
                origin = urlsplit(link).netloc

                def local_only(route):
                    if urlsplit(route.request.url).netloc != origin:
                        errors.append("Outside request")
                        return route.abort()
                    return route.continue_()

                ctx.route("**/*", local_only)
                page = ctx.new_page()
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.set_default_timeout(10000)
                page.goto(link)
                expect(page.locator("html")).to_have_attribute("lang", case["lang"])
                page.click("section.local button.primary")
                page.get_by_role("button", name="Practice", exact=True).click()
                page.locator(".folders header button").last.click()
                page.locator(".local .trust button").first.click()
                page.click(".setup .trust button")
                page.locator("details:has(textarea[name=json]) > summary").click()
                page.fill("textarea[name=json]", goal)
                page.click("form:has(textarea[name=json]) button")
                expect(page.locator(".head h1")).to_have_text(case["goal"]["title"])
                page.click(".buttons.last .primary")
                page.click('.views [data-view="team"]')
                approve = page.locator(".decision.approve")
                failed = page.locator(".decision.look")
                expect(approve).to_contain_text("wc -l demo/" + case["id"] + "/permission.txt")
                expect(failed).to_contain_text(case["goal"]["tickets"][2]["title"])
                expect(page.locator(".handoff .integrated")).to_have_count(1)
                expect(page.locator(".handoff .waiting")).to_have_count(2)
                if i % 2:
                    failed.locator("button.primary").click()
                    expect(page.locator(".handoff .integrated")).to_have_count(2)
                    approve.locator("[data-key=y]").click()
                else:
                    approve.locator("[data-key=n]").click()
                    approve.locator("form button.primary").click()
                    expect(page.locator(".handoff .integrated")).to_have_count(3)
                    failed.locator("button.primary").click()
                expect(page.locator(".decision.accept")).to_be_visible()
                expect(page.locator(".handoff .integrated")).to_have_count(5)
                require(not errors, str(errors))
                require({file.name for file in folder.iterdir()} == {".git"}, "Original folder changed")
                print("OK", case["lang"], case["id"], flush=True)
            finally:
                ctx.close()
                server.stdin.close()
                server.wait(timeout=15)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=PACKAGE)
    args = parser.parse_args()
    with subprocess.Popen(["node", HERE / "scenarios.mjs"], stdout=subprocess.PIPE) as generator:
        cases = read_cases(generator.stdout)
    require(generator.returncode == 0, "Goal generation failed")
    with sync_playwright() as pw:
        channel = None if Path(pw.chromium.executable_path).is_file() else "chrome"
        with pw.chromium.launch(channel=channel) as browser:
            for i, case in enumerate(cases):
                exercise(browser, args.binary.resolve(strict=True), case, i)


if __name__ == "__main__":
    main()
