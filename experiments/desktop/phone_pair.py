"""Switch goals with a read-only QR open, then check the native app command.

Only temporary homes, the real desktop helper and placeholder goals. The
browser clipboard is a stub. No tunnel, personal project or account is used.
"""

import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from urllib.parse import parse_qs, urlsplit

from panel import address, expect, project, require, sync_playwright
from recap import DesktopTab, SHARE_ORIGIN, desktop, environment

MAC_APP = "/Applications/Aixlarity.app/Contents/Helpers/aixlarity"


def run(root, binary, browser, locale, width, shots):
    zh = locale == "zh-TW"
    env = {**environment(root), "AIXLARITY_LANG": locale}
    program = MAC_APP if str(binary) == MAC_APP else "aixlarity"
    if sys.platform == "darwin" and width == 390:
        # Same helper as the installer, under the disposable HOME. Keep
        # the system Applications folder and the user's own app untouched.
        installed = Path(env["HOME"]) / MAC_APP.lstrip("/")
        installed.parent.mkdir(parents=True)
        shutil.copyfile(binary, installed)
        installed.chmod(0o700)
        binary = installed
        program = "~" + MAC_APP
    folder, cli, seed = project(root, "recipes", binary, env)
    cli(binary, "trust", "set", "trusted", folder)
    first, second = seed(True), seed(False)

    def snapshot():
        return [json.loads(cli(binary, "goal", "status", goal, "--json"))["sequence"] for goal in (first, second)]

    before = snapshot()
    with desktop(binary, env, root) as server:
        owner = DesktopTab(browser, address(server, folder, first), locale, width, {}, touch=width < 600)
        page = owner.page
        dialog = page.locator(".dial.share .popover")
        toggle = page.locator(".dial.share .opens")
        code = dialog.locator(".mobile-pair code")
        command = dialog.get_by_role("button", name="複製配對指令" if zh else "Copy pairing command", exact=True)
        page.evaluate("""Object.defineProperty(navigator, 'clipboard', {
            configurable: true, value: {writeText: async text => {window.pairing = text}}
        })""")

        def check_command(goal):
            expected = f"{program} mobile {goal}"
            expect(code).to_have_text(expected)
            expect(dialog.locator(".mobile-pair a")).to_have_attribute(
                "href", "https://aixlarity.com/" + ("" if zh else "en/") + "many-agents/#mobile")
            expect(dialog.locator(".mobile-pair")).to_contain_text("Pro")
            require(dialog.evaluate("""d => {
                const b = d.getBoundingClientRect();
                return b.left >= -1 && b.right <= innerWidth + 1 && d.scrollWidth <= d.clientWidth + 1;
            }"""), "Share panel overflows")
            command.press("Enter")
            page.wait_for_function("text => window.pairing === text", arg=expected)
            expect(dialog.locator(".mobile-pair .copy-status")).to_have_text("已複製。" if zh else "Copied.")
            # Check the exact argument vector. No shell expansion or live pairing.
            # EOF at the first prompt must fail *before* the relay is contacted.
            reply = subprocess.run(
                [binary, *expected.split()[1:]], env=env, cwd=folder, input="", timeout=20,
                text=True, capture_output=True, check=False,
            )
            require(reply.returncode != 0 and ("10 碼配對碼" if zh else "10-character code") in reply.stderr,
                    "Pairing did not reach the local code prompt")

        try:
            expect(page.locator(".head h1")).to_have_text("recipes question")
            toggle.click()
            expect(dialog.locator("input[name=address]")).to_be_visible()
            if shots:
                shots.mkdir(exist_ok=True, parents=True)
                dialog.screenshot(path=shots / f"{locale}-{width}-pair.png")
            check_command(first)
            dialog.locator("input[name=address]").fill(SHARE_ORIGIN)
            dialog.locator(".limit:has([name=address]) button").click()
            expect(dialog.get_by_role("button", name="完整操作連結" if zh else "Full control link")).to_be_visible()
            dialog.get_by_role("button", name="唯讀分享連結" if zh else "Read-only link").click()
            expect(dialog.locator("img.qr")).to_be_in_viewport(ratio=0.99)
            fragment = urlsplit(dialog.locator(".copied code").inner_text()).fragment
            require(parse_qs(fragment).get("goal") == [first], "Guest link lost its original goal")
            toggle.click()
            page.evaluate("""id => {
                const params = new URLSearchParams(location.hash.slice(1));
                params.set('goal', id);
                location.hash = params.toString();
            }""", second)
            expect(page.locator(".head h1")).to_have_text("recipes complete")
            toggle.click()
            expect(dialog.locator(".buttons")).to_be_visible()
            expect(dialog.locator(".copied, img.qr")).to_have_count(0)
            if shots:
                dialog.screenshot(path=shots / f"{locale}-{width}-browser.png")
            check_command(second)
            page.evaluate("Object.defineProperty(navigator, 'clipboard', {value: undefined})")
            command.click()
            notice = dialog.locator(".mobile-pair .copy-status")
            expect(notice).to_have_text("已選取文字，請按「複製」。" if zh else "Selected. Use Copy to finish.")
            expect(notice).to_be_in_viewport(ratio=0.99)
            require(page.evaluate("getSelection().toString()") == code.text_content(), "Wrong manual copy selection")
            # Switching goals must neither reassign nor revoke a link already issued.
            guest = DesktopTab(browser, f"http://{owner.origin}/#{fragment}", locale, width, {})
            try:
                expect(guest.page.locator(".head h1")).to_have_text("recipes question")
                expect(guest.page.locator(".dial.share, .mobile-pair")).to_have_count(0)
            finally:
                guest.close()
        finally:
            owner.close()
    require(snapshot() == before, "Pairing instructions changed a goal")
    require(not cli("git", "status", "--porcelain"), "Project changed")
    print(locale, width, "two goals, two pairing commands, guest stayed read-only, no stale QR", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    parser.add_argument("--shots", type=Path)
    args = parser.parse_args()
    with sync_playwright() as pw, getattr(pw, args.browser).launch() as browser:
        for locale in ("zh-TW", "en-US"):
            for width in (320, 390, 1280):
                with tempfile.TemporaryDirectory(prefix="aix-pair-") as tmp:
                    run(Path(tmp).resolve(), args.binary.resolve(strict=True), browser, locale, width, args.shots)
