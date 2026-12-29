"""Replay two local desktop goals and verify Catch up through a server restart.

Run from the project root with Python, Playwright, Node and Chromium:
    python3 experiments/desktop/recap.py --binary target/debug/aixlarity

Headless Chromium often keeps every tab visible. In that case only the Page
Visibility signal is simulated. Both tabs still use the real local server,
event stream, fake executor, sandboxed checks and saved goal history.
"""

import argparse
import errno
import io
import json
import shutil
import socket
import subprocess
import sys
import tempfile
from contextlib import contextmanager
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from panel import address, expect, local_service, project, require, sync_playwright

# Reuse the exercises' restrictive command and path checks before allowing a run.
TRY = Path(__file__).resolve().parents[1] / "try"
sys.path.insert(0, str(TRY))
from verify import environment, read_cases

RECAP = "goals/recap"
SEEN = "goals/recap_seen"
OPEN = "#recap-open"
BOX = "#recap"
SHARE_ORIGIN = "https://recap.invalid"


def fixtures():
    result = subprocess.run(["node", TRY / "scenarios.mjs"], capture_output=True, check=True, timeout=20)
    return {(case["id"], case["lang"]): case["goal"] for case in read_cases(io.BytesIO(result.stdout))}


@contextmanager
def desktop(binary, env, root, previous_port=None):
    # The helper prefers port 4767. Occupy the former port only on loopback so
    # no browser storage keyed by the old origin can possibly restore the mark.
    with socket.socket() as reserved:
        if previous_port is not None:
            reserved.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            try:
                reserved.bind(("127.0.0.1", previous_port))
                reserved.listen()
            except OSError as error:
                if error.errno != errno.EADDRINUSE:
                    raise
        service = local_service(binary, env, root)
        try:
            yield service
        finally:
            service.stdin.close()
            service.wait(timeout=20)


class DesktopTab:
    def __init__(self, browser, link, locale, width, goal, *, touch=False):
        origin = urlsplit(link)
        require(origin.scheme == "http" and origin.hostname == "127.0.0.1", "Expected loopback")
        self.origin = origin.netloc
        self.port = origin.port
        self.goal = goal
        self.errors = []
        self.receipts = []
        self.drop_next_receipt = False
        self.streams = 0
        self.ctx = browser.new_context(
            locale=locale,
            viewport={"width": width, "height": 820},
            has_touch=touch,
            reduced_motion="reduce",
            color_scheme="dark" if width < 600 else "light",
        )
        self.ctx.route("**/*", self.route)
        self.page = self.ctx.new_page()
        self.page.on("pageerror", lambda error: self.errors.append(str(error)))
        self.page.set_default_timeout(10000)
        self.page.goto(link)
        expect(self.page.locator("html")).to_have_attribute(
            "lang", "zh-Hant" if locale == "zh-TW" else "en"
        )

    def route(self, route):
        request = route.request
        target = urlsplit(request.url)
        if target.scheme != "http" or target.netloc != self.origin:
            self.errors.append("Tried to leave the local server")
            return route.abort()
        if target.path == "/api/follow":
            self.streams += 1
        if target.path != "/api/call":
            return route.continue_()
        body = request.post_data_json
        method, params = body["method"], body["params"]
        if method == "goals/executors":
            return route.fulfill(json={"result": {"executors": [{"id": "fake", "models": []}]}})
        if method == SEEN:
            self.receipts.append(params)
            if self.drop_next_receipt:
                self.drop_next_receipt = False
                return route.abort()
        if method in {
            "projects/list",
            "goals/list",
            "goals/sizes",
            "goals/files",
            "goals/view",
            "goals/agents",
            "goals/dossier",
            "goals/ticket_diff",
            "share/state",
            RECAP,
            SEEN,
        }:
            return route.continue_()
        if method == "goals/create" and json.loads(params["json"]) == self.goal:
            return route.continue_()
        if method == "goals/command" and params["command"]["do"] in {"mode", "answer", "retry", "resolve_failures"}:
            return route.continue_()
        if method == "share/address" and params["address"] == SHARE_ORIGIN:
            return route.continue_()
        if method == "share/link" and params["guest"] is True:
            return route.continue_()
        self.errors.append(f"Unexpected method {method}")
        return route.abort()

    def close(self):
        self.ctx.close()
        require(not self.errors, str(self.errors))

    def start(self):
        p = self.page
        p.locator("details:has(textarea[name=json]) > summary").click()
        p.fill("textarea[name=json]", json.dumps(self.goal, ensure_ascii=False))
        p.click("form:has(textarea[name=json]) button")
        expect(p.locator(".head h1")).to_have_text(self.goal["title"])
        expect(p.locator(".buttons.last .primary")).to_be_enabled()
        expect(p.locator(OPEN)).to_have_count(0)
        p.click(".buttons.last .primary")
        expect(p.locator(".decision.approve")).to_contain_text("wc -l", timeout=30000)
        expect(p.locator(".decision.look")).to_contain_text(self.goal["tickets"][2]["title"], timeout=30000)
        self.progress(1)
        return parse_qs(urlsplit(p.url).fragment)["goal"][0]

    def progress(self, count):
        # Several dependent tickets may each run a check in a clean Git copy.
        expect(self.page.locator(".legend button:has(.integrated) b")).to_have_text(
            str(count), timeout=30000
        )

    def advance(self, action, expected):
        if action == "retry":
            self.page.click(".decision.look button.primary")
        else:
            self.page.click(".decision.approve [data-key=n]")
            self.page.click(".decision.approve form button.primary")
        self.progress(expected)
        if expected == 5:
            expect(self.page.locator(".decision.accept")).to_be_visible()

    def key_to(self, selector):
        # Real tab order catches a missing focus target even if mouse clicks work.
        p = self.page
        expect(p.locator(selector)).to_be_visible()
        for _ in range(70):
            if p.locator(selector).evaluate("node => node === document.activeElement"):
                p.keyboard.press("Enter")
                return
            p.keyboard.press("Tab")
        raise AssertionError(f"Keyboard could not reach {selector}")

    def call(self, method, selector, keyboard=False):
        def matches(response):
            return (
                urlsplit(response.url).path == "/api/call"
                and response.request.post_data_json.get("method") == method
            )

        with self.page.expect_response(matches) as event:
            if keyboard:
                self.key_to(selector)
            else:
                self.page.click(selector)
        response = event.value
        data = response.json()
        require(response.ok and "result" in data, f"{method} did not succeed")
        return data["result"]

    def read(self, refresh=False, keyboard=False):
        summary = self.call(RECAP, "#recap-refresh" if refresh else OPEN, keyboard)
        dialog = self.page.locator(BOX)
        expect(dialog).to_be_visible()
        for key in ("after", "through"):
            expect(dialog).to_have_attribute("data-" + key, str(summary[key]))
        if summary["through"] > summary["after"]:
            expect(self.page.locator("#recap-seen")).to_be_enabled()
        else:
            expect(self.page.locator("#recap-seen")).to_have_count(0)
        require(
            dialog.evaluate("""el => {
          const rect = el.getBoundingClientRect();
          return rect.left >= -1 && rect.right <= innerWidth + 1
            && el.scrollWidth <= el.clientWidth + 1;
        }"""),
            "Recap extends beyond the window",
        )
        # A collision with the timeline marker once left these labels with a
        # zero-width box. Measure both the box and each wrapped line of text.
        tickets = dialog.locator("[data-recap-ticket]")
        expect(tickets).to_have_count(len(summary["tickets"]))
        broken = tickets.evaluate_all("""buttons => buttons.filter(button => {
          const label = button.querySelector('.recap-current');
          if (!label?.textContent.trim()) return true;
          const box = button.getBoundingClientRect();
          const within = r => r.left >= box.left - 1 && r.right <= box.right + 1
            && r.top >= box.top - 1 && r.bottom <= box.bottom + 1;
          const bounds = label.getBoundingClientRect();
          const text = document.createRange();
          text.selectNodeContents(label);
          const lines = Array.from(text.getClientRects());
          return bounds.width <= 80 || !within(bounds) || !lines.length || !lines.every(within)
            || bounds.top < button.querySelector('.dim').getBoundingClientRect().bottom - 1;
        }).map(button => button.dataset.recapTicket)""")
        require(not broken, f"Clipped or overlapping ticket status: {broken}")
        return summary

    def mark(self, goal_id, snapshot, keyboard=False):
        count = len(self.receipts)
        answer = self.call(SEEN, "#recap-seen", keyboard)
        expect(self.page.locator(BOX)).to_be_hidden()
        require(
            self.receipts[count:] == [{"goal": goal_id, "through": snapshot["through"]}],
            "Sent an acknowledgment beyond the displayed snapshot",
        )
        require(answer["after"] == snapshot["through"], "Incorrect saved receipt")

    def dismiss(self):
        self.page.keyboard.press("Escape")
        expect(self.page.locator(BOX)).to_be_hidden()
        expect(self.page.locator(OPEN)).to_be_focused()


@contextmanager
def hidden(reader, other, long_absence):
    p = reader.page
    other.page.bring_to_front()
    simulated = not p.evaluate("document.hidden")
    if simulated:
        p.evaluate("""() => {
          for (const [key,value] of [['hidden',true],['visibilityState','hidden']])
            Object.defineProperty(document, key, {configurable:true,value});
          document.dispatchEvent(new Event('visibilitychange'));
        }""")
    require(p.evaluate("document.hidden"), "The reader was not hidden")
    try:
        # One case exercises the reconnect path after the 10 s foreground
        # stream grace period. The shorter case keeps the stream connected.
        if long_absence:
            p.wait_for_timeout(10500)
        yield "synthetic" if simulated else "browser"
    finally:
        p.bring_to_front()
        if simulated:
            p.evaluate("""() => {
              delete document.hidden;
              delete document.visibilityState;
              document.dispatchEvent(new Event('visibilitychange'));
            }""")
        require(not p.evaluate("document.hidden"), "Reader did not return to the foreground")


def guest_view(browser, owner, locale):
    # The temporary helper creates its own read-only link. No tunnel or DNS:
    # use its fragment only, on the loopback origin of the same process.
    p = owner.page
    p.click(".dial.share .opens")
    p.fill(".dial.share [name=address]", SHARE_ORIGIN)
    p.click(".dial.share .limit:has([name=address]) button")
    p.click(".dial.share .buttons button:last-child")
    fragment = urlsplit(p.locator(".dial.share .copied code").inner_text()).fragment
    guest = DesktopTab(browser, f"http://{owner.origin}/#{fragment}", locale, 390, owner.goal)
    try:
        expect(guest.page.locator(".head h1")).to_have_text(owner.goal["title"])
        expect(guest.page.locator(".side")).to_be_visible()
        expect(guest.page.locator(OPEN)).to_have_count(0)
        expect(guest.page.locator(".desk")).to_have_count(0)
        guest.page.click(".dial.help .opens")
        expect(guest.page.locator(".dial.help .popover")).to_be_visible()
        expect(guest.page.locator(".task-feedback")).to_have_count(0)
        guest.page.click(".dial.help .opens")
        zh = locale == "zh-TW"
        expect(guest.page.locator(".side h2")).to_have_text("唯讀檢視" if zh else "You look on")
        guest.page.click('.views button[data-view="team"]')
        expect(guest.page.locator(".explain-open")).to_have_count(0)
        guest.page.click(".wait-overview")
        dialog = guest.page.locator("dialog.waits")
        expect(dialog.locator(".wait-cause")).to_have_count(2)
        permission = dialog.locator('[data-root="permission"]')
        expect(permission).to_contain_text("等擁有者核准" if zh else "Waiting for the owner's approval")
        expect(dialog).not_to_contain_text("等你核准" if zh else "Needs your answer")
        expect(dialog).not_to_contain_text("等你處理" if zh else "Waiting for you")
        expect(dialog.locator("[data-key]")).to_have_count(0)
        guest.page.keyboard.press("y")
        guest.page.keyboard.press("n")
        permission.locator(".wait-ticket").click()
        expect(guest.page.locator(".drawer h2")).to_have_text(owner.goal["tickets"][1]["title"])
        expect(guest.page.locator(".decision, .desk, .waits, .drawer form")).to_have_count(0)
        require(not guest.receipts, "Guest acknowledged an owner's recap")
    finally:
        guest.close()
    p.keyboard.press("Escape")


def inspect_first(reader, locale):
    p = reader.page
    expect(p.locator(OPEN)).to_have_text("進度回顧" if locale == "zh-TW" else "Catch up")
    before = reader.read(keyboard=True)
    rows = {row["id"]: row for row in before["tickets"]}
    require(
        before["after"] == 0 and set(rows) == {"check", "source", "permission"}, "Unexpected first window"
    )
    require(
        rows["source"]["integrated"]
        and rows["check"]["failures"] == 1
        and rows["permission"]["asked"] == 1,
        "First recap omitted activity",
    )
    expect(p.locator("#recap [data-recap-ticket]")).to_have_count(3)
    # Modal shortcuts must not reach the actual permission and retry cards.
    p.keyboard.press("y")
    p.keyboard.press("n")
    p.keyboard.press("/")
    expect(p.locator("#recap :focus")).to_have_count(1)
    expect(p.locator(".decision.approve [data-key=n]")).to_be_visible()
    reader.dismiss()
    require(reader.read() == before, "Escape advanced the saved position")
    filters = p.locator("#recap .recap-filters button")
    expect(filters.nth(2)).to_be_disabled()  # permission is not a peer review
    filters.nth(1).click()
    expect(p.locator("#recap [data-recap-ticket]")).to_have_count(1)
    reader.key_to("#recap [data-recap-ticket=check]")
    expect(p.locator(".drawer h2")).to_have_text(reader.goal["tickets"][2]["title"])
    expect(p.locator(".drawer .proof .failed")).to_be_visible()
    expect(p.locator(BOX)).to_be_hidden()
    p.keyboard.press("Escape")
    expect(p.locator(".drawer")).to_have_count(0)
    require(reader.read() == before, "Inspection advanced the saved position")
    require(not reader.receipts, "Opening the dialog silently acknowledged events")
    return before


def integrated_since(reader, after, ids, *, refresh=False):
    data = reader.read(refresh=refresh)
    require(data["after"] == after and data["through"] > after, "Unexpected unread window")
    require({t["id"] for t in data["tickets"]} == set(ids), "Lost or duplicated ticket activity")
    for row in data["tickets"]:
        require(
            row["integrated"] and row["checked"] and row["failures"] == 0,
            "Activity before the saved position was counted again",
        )
        expect(reader.page.locator(f"#recap [data-recap-ticket='{row['id']}']")).to_be_visible()
    return data


def exercise(browser, binary, goal, locale, width):
    retry_first = locale == "en-US"
    intermediate = {"check"} if retry_first else {"permission", "join"}
    count = len(intermediate) + 1
    with tempfile.TemporaryDirectory(prefix="aix-recap-") as temp:
        root = Path(temp).resolve()
        env = environment(root)
        folder, command, _ = project(root, "Practice", binary, env)
        command(binary, "trust", "set", "trusted", folder)
        with desktop(binary, env, root) as service:
            reader = DesktopTab(browser, address(service, folder, None), locale, width, goal)
            try:
                goal_id = reader.start()
                first = inspect_first(reader, locale)
                other = DesktopTab(browser, address(service, folder, goal_id), locale, 1280, goal)
                try:
                    other.progress(1)
                    if retry_first:
                        guest_view(browser, other, locale)
                    streams = reader.streams
                    with hidden(reader, other, long_absence=retry_first) as signal:
                        other.advance("retry" if retry_first else "deny", count)
                        # The same ticket can both fail and recover in a single window.
                        if retry_first:
                            history = other.read()
                            repaired = next(t for t in history["tickets"] if t["id"] == "check")
                            require(
                                repaired["failures"] == 1 and repaired["integrated"],
                                "Repair erased the earlier failure",
                            )
                            other.dismiss()
                    reader.progress(count)
                    if retry_first:
                        require(reader.streams > streams, "The background reader did not reconnect")
                    expect(reader.page.locator("#recap-refresh")).to_be_visible()
                    expect(reader.page.locator(BOX)).to_have_attribute(
                        "data-through", str(first["through"])
                    )
                    require(
                        not reader.receipts and not other.receipts, "Returning silently marked work as read"
                    )
                    reader.mark(goal_id, first, keyboard=True)
                    expect(reader.page.locator("#recap-open i")).to_be_visible()
                    pending = integrated_since(reader, first["through"], intermediate)
                finally:
                    other.close()
            finally:
                reader.close()

        # Discard both clients *and* the server. The next reader has neither
        # their browser storage nor access to the previous server's memory.
        with desktop(binary, env, root, previous_port=reader.port) as service:
            previous = reader.port
            reader = DesktopTab(browser, address(service, folder, goal_id), locale, width, goal)
            other = DesktopTab(browser, address(service, folder, goal_id), locale, 1280, goal)
            try:
                require(reader.port != previous, "The restart reused the same origin")
                reader.progress(count)
                require(
                    reader.read() == pending, "Restart lost the read position or acknowledged unseen events"
                )
                other.advance("deny" if retry_first else "retry", 5)
                reader.progress(5)
                expect(reader.page.locator("#recap-refresh")).to_be_visible()
                expect(reader.page.locator(BOX)).to_have_attribute("data-through", str(pending["through"]))
                final = integrated_since(
                    reader, first["through"], ["check", "permission", "join", "finish"], refresh=True
                )
                require(
                    final["through"] > pending["through"] and not reader.receipts,
                    "Refresh acknowledged unread events or failed to advance",
                )
                # Lose an outgoing receipt before it reaches the server. The
                # dialog must offer another try, with the same events still
                # unread for the other owner.
                reader.drop_next_receipt = True
                reader.page.click("#recap-seen")
                expect(reader.page.locator("#recap [role=alert]")).to_be_visible()
                expect(reader.page.locator("#recap-seen")).to_be_enabled()
                require(other.read() == final, "Failed save marked the recap as read")
                other.dismiss()
                reader.mark(goal_id, final)
                for tab in (reader, other):
                    empty = tab.read()
                    require(
                        empty["through"] == empty["after"] == final["through"] and not empty["tickets"],
                        "An acknowledged event reappeared",
                    )
                    expect(tab.page.locator("#recap-seen")).to_have_count(0)
                    expect(tab.page.locator("#recap-open i")).to_have_count(0)
                require(not other.receipts, "Passive client sent a receipt")
            finally:
                other.close()
                reader.close()
        require(
            not command("git", "status", "--porcelain", "--untracked-files=all"),
            "Reviewing a recap changed the project",
        )
        print(
            f"OK {locale} · {width}px · {signal} visibility · restart on new port · 5 tickets", flush=True
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/debug/aixlarity"))
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    cases = fixtures()
    chrome = Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    executable = chrome if chrome.is_file() else shutil.which("chromium") or shutil.which("google-chrome")
    with sync_playwright() as pw, pw.chromium.launch(executable_path=executable) as browser:
        exercise(browser, binary, cases["shop", "zh-Hant"], "zh-TW", 390)
        exercise(browser, binary, cases["notes", "en"], "en-US", 1280)


if __name__ == "__main__":
    main()
