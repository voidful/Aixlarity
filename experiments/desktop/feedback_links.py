"""Follow owner feedback links into a local copy of the official form.

Run against a locally compiled binary or add --release for the GitHub artifact.
The CLI and both window types run for real. No web submission or external
connection is made, even if an unexpected resource appears in the form.
"""
import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import subprocess
import tempfile
from urllib.parse import urlsplit

from panel import address, expect, project, require, sync_playwright
from recap import DesktopTab, desktop, environment

DOCS = Path(__file__).resolve().parents[2] / "docs"
FORM = "https://aixlarity.com/feedback/index.html"
ASSETS = {"/feedback/" + path for path in ("index.html", "online.js", "feedback.js", "feedback.css")}


@contextmanager
def browser_link(binary, env, folder, goal):
    # Port zero asks the OS for an unused loopback port. This can't enter
    # an already running helper or connect to the user's own projects.
    with subprocess.Popen([binary, "ui", "--no-open", "--port", "0"], env=env, cwd=folder,
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as process:
        try:
            for line in process.stdout:
                if line.strip().startswith("http://127.0.0.1:"):
                    yield line.strip() + "&goal=" + goal
                    return
            raise RuntimeError("No browser link")
        finally:
            if process.poll() is None:
                process.terminate()
            process.wait(timeout=20)


class Owner(DesktopTab):
    def __init__(self, *args):
        self.loads = []
        super().__init__(*args)

    def route(self, route):
        request = route.request
        url = urlsplit(request.url)
        if url.scheme == "https" and url.netloc == "aixlarity.com" and url.path in ASSETS and request.method == "GET":
            if url.path.endswith("index.html"):
                if request.headers.get("referer") or request.headers.get("authorization") or url.query not in ("lang=en", "lang=zh-TW"):
                    self.errors.append("Unexpected data sent with feedback link")
                self.loads.append(url.path)
            return route.fulfill(path=str(DOCS / url.path[1:]))
        if url.scheme == "http" and url.netloc == self.origin and url.path == "/api/call" and (
            request.post_data_json["method"] in {"goals/command", "goals/recap_seen", "goals/create"}
        ):
            self.errors.append("Unexpected write")
            return route.abort()
        return super().route(route)


def check_form(page, address, surface, build):
    expect(page.locator("#survey")).to_be_visible()
    require(page.url == address, "Unexpected form URL")
    require(page.evaluate("document.referrer === '' && window.opener === null"), "Opener or referrer leaked")
    expect(page.locator("select[name=surface]")).to_have_value(surface)
    expect(page.locator("select[name=build]")).to_have_value(build)
    for field in ("source", "domain", "task", "satisfaction", "outcome", "alternative"):
        expect(page.locator(f"select[name={field}]")).to_have_value("")
    expect(page.locator("[name=consent]")).not_to_be_checked()
    expect(page.locator("#confirmSend")).not_to_be_checked()
    expect(page.locator("#send")).to_be_disabled()
    page.locator("#language").click()
    expect(page.locator("select[name=build]")).to_have_value(build)
    require(page.evaluate("document.documentElement.scrollWidth <= innerWidth + 1"), "Form overflow")


def run(root, binary, browser, locale, width, build):
    env = {**environment(root), "AIXLARITY_LANG": locale}
    folder, cli, seed = project(root, "private-project", binary, env)
    cli(binary, "trust", "set", "trusted", folder)
    lang = "zh-TW" if locale == "zh-TW" else "en"
    goal = seed(asking=(width == 390))
    before = cli(binary, "goal", "status", goal, "--json")

    def link(surface):
        return f"{FORM}?lang={lang}#surface={surface}&build={build}"

    line = json.loads(cli(binary, "feedback", "--json"))
    require(line == {"url": link("cli"), "surface": "cli", "build": build}, "Incorrect CLI suggestion")
    require(cli(binary, "feedback").strip().endswith(link("cli")), "Human-readable link differs from JSON")
    with desktop(binary, env, root) as service, browser_link(binary, env, folder, goal) as web:
        for surface, url in [("desktop", address(service, folder, goal)), ("browser", web)]:
            owner = Owner(browser, url, locale, width, {})
            try:
                page = owner.page
                expect(page.locator(".head h1")).to_contain_text("private-project")
                expect(page.locator(".side .task-feedback")).to_have_count(0)  # scripted exercise
                page.reload()
                page.locator(".dial.help .opens").click()
                action = page.locator(".help .task-feedback a")
                expect(action).to_have_attribute("href", link(surface))
                require(not owner.loads, "Showing a link contacted the website")
                with owner.ctx.expect_page() as created:
                    action.click()
                form = created.value
                check_form(form, link(surface), surface, build)
                form.close()
                if surface == "browser":
                    with owner.ctx.new_page() as terminal:
                        terminal.goto(line["url"])
                        check_form(terminal, link("cli"), "cli", build)
                require(len(owner.loads) == (2 if surface == "browser" else 1), "Unexpected page load")
            finally:
                owner.close()
    after = cli(binary, "goal", "status", goal, "--json")
    require(json.loads(before)["sequence"] == json.loads(after)["sequence"], "Opening the link changed the goal")
    require(not cli("git", "status", "--porcelain"), "Workspace changed")
    print(locale, width, build, "CLI, desktop and browser links passed without submission", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--release", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    version = subprocess.check_output([binary, "--version"], text=True).strip().split()[-1]
    expected = "app-v" + version if args.release else "source"
    with sync_playwright() as tools, getattr(tools, args.browser).launch() as browser:
        for locale, width in [("zh-TW", 390), ("en-US", 1280)]:
            with tempfile.TemporaryDirectory(prefix="aix-links-") as tmp:
                run(Path(tmp).resolve(), binary, browser, locale, width, expected)
