"""Exercise a large draft in the packaged app. No agent is dispatched.

Keep this separate from the 500 scenarios. A wide dependency graph tests
navigation and pagination, not how well a person understands the results.
"""

import argparse
import shutil
import tempfile
import time
from pathlib import Path

from collaboration_500 import AGENTS, TEAM, Replay
from panel import address, expect, local_service, project, require, sync_playwright


def check(page, binary, size, root):
    home = root / "home"
    home.mkdir()
    env = dict(HOME=str(home), SHELL="/bin/sh", TMPDIR=str(root),
               PATH="/usr/bin:/bin:/usr/sbin:/sbin", LANG="en_US.UTF-8")
    folder, command, _ = project(root, "handoffs", binary, env)
    command(binary, "trust", "set", "trusted", folder)
    server = local_service(binary, env, root)
    try:
        # Reuse the draft-only allowlist. Skip the small fixture's assertions
        # so this test can check a tree with many levels of dependencies.
        replay = Replay(page, 0, 0, folder, True)
        replay.zh = False
        page.set_default_timeout(45000)
        replay.spec["tickets"] = [
            dict(id=f"part{i}", title=f"Source record {i}",
                 depends_on=[] if i == 0 else [f"part{(i - 1) // 3}"],
                 mandate={"write": [f"records/{i}.txt"]},
                 instructions=f"Check input {i}",
                 checks=[dict(name="delivery", run=f"test -s records/{i}.txt")],
                 executor=AGENTS[i % len(AGENTS)])
            for i in range(size)
        ]
        replay.begin(address(server, folder, None), "en-US")
        page.click(TEAM)
        cards = page.locator(".coordination .handoff")
        expect(cards).to_have_count(24)
        expect(cards.first).to_have_attribute("data-index", "0")
        expect(cards.first.locator(".downstream")).to_contain_text(f"{size - 1:,} downstream")
        # Search runs across the whole goal, even with only the first twelve
        # rows in the dialog. Enter focuses the route, never a control action.
        begin = time.perf_counter()
        page.locator(".wait-overview").click()
        box = page.locator("dialog.waits")
        expect(box.locator(".wait-target")).to_contain_text(f"{size - 1:,}")
        expect(box.locator(".wait-target")).to_contain_text("Dispatch preview")
        box.locator(".wait-expand").click()
        expect(box.locator(".wait-child")).to_have_count(12)
        opened = time.perf_counter()
        lookup = box.get_by_role("searchbox", name="Find a waiting ticket")
        lookup.fill("no match on this board")
        expect(box.locator(".wait-child")).to_have_count(0)
        lookup.fill(f"PART{size - 1}")
        expect(box.locator(".wait-child")).to_have_count(1)
        lookup.press("Enter")
        expect(box.locator(".wait-route")).to_be_focused()
        page.keyboard.press("Enter")
        route = []
        i = size - 1
        while i > 0:
            route.append(f"part{i}")
            i = (i - 1) // 3
        route.append("part0")
        expect(box.locator(".wait-path code")).to_have_text(route)
        found = time.perf_counter()
        require(box.evaluate("el => el.querySelector('.wait-body').scrollWidth <= el.clientWidth + 1"),
                "Overview overflow")
        lookup.focus()
        lookup.press("Escape")
        expect(lookup).to_have_value("")
        expect(box.locator(".wait-child")).to_have_count(12)
        lookup.press("Escape")
        expect(box).to_have_count(0)
        expect(page.locator(".wait-overview")).to_be_focused()
        print(f"{size:,} tickets · open and expand {(opened - begin)*1000:.0f} ms · "
              f"two searches and open path {(found - opened)*1000:.0f} ms")
        cards.first.locator(".downstream").click()
        expect(cards.first.locator(".dependents button:not(.link)")).to_have_count(24)
        page.locator(".filter").fill(f"part{size - 1}")
        expect(cards).to_have_count(1)
        page.locator(".inspect").click()
        expect(page.locator(".drawer h2")).to_have_text(f"Source record {size - 1}")
        require(not replay.errors and not replay.commands, str(replay.errors or replay.commands))
        print(f"{size} tickets, {size - 1} downstream, last ticket opened")
    finally:
        server.stdin.close()
        server.wait(15)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    binary = parser.parse_args().binary.resolve(strict=True)
    mac = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    chrome = mac if mac.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    expect.set_options(timeout=40000)
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=chrome)
        for size in (1000, 5000):
            with tempfile.TemporaryDirectory(prefix="aix-graph-") as directory:
                page = browser.new_page(locale="en-US", viewport={"width": 1280, "height": 860})
                check(page, binary, size, Path(directory).resolve())
                page.close()
        browser.close()


if __name__ == "__main__":
    main()
