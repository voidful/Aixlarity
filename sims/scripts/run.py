"""Replay the locked goal panel against real UI files, using the loopback fixture.

One fresh browser context per case. The only RPC we record is the attempted
plan. This is a UI and wire contract test, not a successful AI generation.
"""

import argparse
import asyncio
import json
import os
import threading
import time
from collections import Counter
from pathlib import Path

from lab import Lab, ThreadingHTTPServer, response
from playwright.async_api import Error as BrowserError
from playwright.async_api import async_playwright

ROOT = Path(__file__).resolve().parents[1]
CURRENT = ROOT.parent / "crates/aixlarity-cli/ui"
PROMPT = "textarea[name=text]"
SEND = ".wish button.primary[type=submit]"
PRICES = ".wish .fields input[type=number]"
ADVANCE = ".inspector .advanced > summary"


def brief(person):
    tw = person["market"] == "zh-TW"
    one = (
        "新增問卷搜尋，依主題篩選，補上測試。"
        if tw
        else "Add survey search with a topic filter and tests."
    )
    plus = "\n保留登入流程。" if tw else "\nKeep sign-in unchanged."
    kind = person["brief"]
    if kind == "literal":
        return one + " <b>Survey</b> 📋「家」１２０％ e\u0301"
    if kind == "long":
        pieces = (
            "介面、伺服器、文件、手機版、測試。"
            if tw
            else "UI, backend, docs, mobile and tests."
        )
        return one + "".join(f"\n{i}. {pieces}" for i in range(1, 81)) + plus
    return one + (plus if kind == "multiline" else "")


class Trial:
    def __init__(
        self, page, product, person, budget, shortcuts=False, reverse_entry=False
    ):
        self.person, self.p, self.goal = person, page, person["goal"]
        self.budget = budget
        self.keys = person["access"] == "keyboard"
        self.shortcuts = self.keys and shortcuts
        self.reverse_entry = self.keys and reverse_entry
        self.blocked = self.goal == "recover"
        self.checks = 0
        self.sent, self.errors, self.trace = [], [], []
        self.msg = brief(person)
        self.flags = []
        self.row = {
            "person": person["id"],
            "product": product,
            "evidence": "scripted",
            "flags": self.flags,
        }
        self.view = self.clear = self.started = self.draft = False
        self.old = False
        self.billing = False
        self.small = False

    async def receive(self, route):
        req = route.request.post_data_json
        method, args = req["method"], req.get("params") or {}
        if method == "goals/plan":
            self.sent.append(args)
            return await route.fulfill(json={"error": "Test only"})
        result = response(
            method, args, self.blocked and not self.checks, self.goal == "exhausted"
        )
        if method == "goals/executors":
            self.checks += 1
        await route.fulfill(json={"result": result, "at": int(time.time() * 1000)})

    async def paint(self):
        await self.p.evaluate(
            "() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => done(0))))"
        )

    async def press(self, symbol):
        self.trace.append(symbol)
        await self.p.keyboard.press(symbol)

    async def jump(self, key):
        # A separate, explicitly labelled run for people who use shortcuts.
        # Each chord and mnemonic counts as an action. Never hide the cost
        # of the default Tab-only path in the main comparison.
        if self.shortcuts and not self.old:
            await self.press("Control+k")
            await self.p.locator("dialog.jump-list[open]").wait_for()
            await self.press(key)
            await self.p.locator("dialog.jump-list").wait_for(state="hidden")

    async def focus(self, node):
        # Only Tab/Shift+Tab traverse the interface for keyboard participants.
        if not self.keys:
            await node.click()
            self.trace.append("tap")
        else:
            traversal = None
            for _ in range(55):
                pos = await node.evaluate("""el => {
                    if (el === document.activeElement) return 'here';
                    const keys = [...document.querySelectorAll('input,textarea,button,select,summary,a[href],[tabindex]')]
                      .filter(n => !n.disabled && n.getClientRects().length && (n.tabIndex >= 0 || n.tagName === 'SUMMARY'));
                    const from = keys.indexOf(document.activeElement), to = keys.indexOf(el);
                    const n = keys.length + 1;
                    return (to-from+n)%n <= n/2 ? 'Tab' : 'Shift+Tab';
                }""")
                if pos == "here":
                    return
                # Native controls are not tab stops on every platform.
                # Reversing on each key can trap the test between two stops.
                if traversal is None and await self.p.evaluate(
                    "()=>document.activeElement===document.body"
                ):
                    # On touch devices the first Tab enters the page. Decide
                    # which direction to go once there is an actual focus.
                    await self.press("Tab")
                    continue
                traversal = traversal or pos
                await self.press(traversal)
            raise ValueError("unreachable by keyboard")

    async def use(self, selector, value=None):
        node = self.p.locator(selector).first
        await node.wait_for(state="visible")
        focused = await node.evaluate("e=>e===document.activeElement")
        size = await node.bounding_box()
        if not self.keys and size and min(size["width"], size["height"]) < 24:
            self.small |= await node.evaluate("""e=>{
              const r=(e.closest('label')||e).getBoundingClientRect();
              return Math.min(r.width,r.height)<24;
            }""")
        if (
            value is not None
            and not self.keys
            and await node.evaluate('e=>e.tagName==="SELECT"')
        ):
            await node.select_option(value)
            self.trace.append("select")
        else:
            if self.keys or value is None or not focused:
                await self.focus(node)
            if value is None:
                if self.keys:
                    await self.press(
                        "Space"
                        if await node.evaluate('e=>e.type==="checkbox"')
                        else "Enter"
                    )
            elif await node.evaluate('e=>e.tagName==="SELECT"'):
                # Type-ahead selects without opening a platform menu. Enter
                # on a native select can submit the form on other systems.
                for letter in value[:2]:
                    await self.press(letter)
                await self.paint()
                count = await node.evaluate(
                    "(e,v)=>[...e.options].findIndex(o=>o.value===v)-e.selectedIndex",
                    value,
                )
                for _ in range(abs(count)):
                    await self.press("ArrowUp" if count < 0 else "ArrowDown")
                if await node.input_value() != value:
                    raise ValueError("keyboard selection did not change")
            else:
                # An automatic limit selects its value on focus. Type
                # directly and verify the actual amount in the posted goal.
                if await node.input_value() and not await node.evaluate(
                    'e=>e.classList.contains("auto-limit")'
                ):
                    await self.press("Meta+a")
                await self.p.keyboard.insert_text(value)
                self.trace.append("type")
        await self.paint()

    async def observe(self):
        self.draft = await self.p.input_value(PROMPT) == self.msg
        self.view, self.clear, self.billing = await self.p.evaluate("""() => {
            const show = s=>[...document.querySelectorAll(s)].filter(e=>e.getClientRects().length);
            const words = s=>show(s).map(el=>el.innerText).join(' ');
            const c = document.documentElement;
            const visual = c.scrollWidth<=c.clientWidth+1 && !show('.wish button,.wish select,.wish input,.step b')
              .some(e=>e.scrollWidth>e.clientWidth+2 && !['file','checkbox','number'].includes(e.type));
            const api=show('.funding button:nth-child(2)[aria-pressed=true]').length>0;
            const clear = api ? /US\\$|\\$/.test(words('.api-cap')) :
                /Client quota|用戶端額度|Local inference|本機推論/.test(words('.strategy,.source-info'));
            const bill = api ? /account|帳戶|帳號/i.test(words('.strategy,.billing-info,.source-info')) :
                /No switch|不會.*API|不轉用|不改用|無須 API|本機推論/.test(words('.strategy,.source-info'));
            return [visual,clear,bill];
        }""")

    async def test(self, where):
        p, goal = self.p, self.goal
        await p.route("**/api/call", self.receive)
        p.on("pageerror", lambda err: self.errors.append(type(err).__name__))

        def record_failure(request):
            if request.resource_type in ("script", "document", "stylesheet"):
                self.errors.append(f"{request.resource_type} {request.failure}")

        p.on("requestfailed", record_failure)
        await p.goto(where + ("" if goal == "draft" else "#project=/work/Recipe"))
        await p.locator(
            ".start .wish" if goal != "draft" else ".start .recent"
        ).first.wait_for()
        if self.person["access"] == "large-type":
            # One and a half times the text, keeping the physical viewport.
            await p.add_style_tag(
                content="body,body :is(p,button,span,b,summary,small,select,textarea,input,label,li){font-size: 150% !important} body * :is(p,button,span,b,summary,small,select,textarea,input,label,li){font-size: 1.5rem !important}"
            )
        self.old = not await p.locator(".draft").count()
        if not await p.locator(PROMPT).count():
            return "no composer before choosing a project"
        if goal != "draft":
            await p.wait_for_selector(".wish .members input", state="attached")
        if goal == "api":
            if not await p.locator(".funding").count():
                return "no explicit API mode"
            await self.jump("q")
            if self.reverse_entry:
                # A separate replay of the guide's Shift+Tab entry path.
                # Record every keystroke. Just focusing a paid source must
                # leave the selected source unchanged until explicit consent.
                await self.press("Shift+Tab")
                api = p.locator(".funding button:nth-child(2)")
                if not await api.evaluate("e=>e===document.activeElement"):
                    raise ValueError("Shift+Tab did not reach the funding source")
                if await api.get_attribute("aria-pressed") != "false":
                    raise ValueError("moving focus changed the funding source")
            await self.use(".funding button:nth-child(2)")
            await p.wait_for_selector(".tools")
        await self.use(PROMPT, self.msg)
        self.started = True
        if goal == "draft":
            await self.jump("1")
            recent = ".rail-history .goals li button:first-child"
            if (
                self.keys
                and not self.shortcuts
                and await p.locator(".recent-project").count()
            ):
                await self.use(".recent-project")
            else:
                await self.use(
                    recent
                    if self.keys
                    and not self.shortcuts
                    and await p.locator(recent).first.is_visible()
                    else ".recent .goals li button:first-child"
                )
            await p.wait_for_selector(".wish .members input", state="attached")
        if goal == "recover":
            if not await p.locator(SEND).is_disabled():
                return "can send before recovery"
            await self.jump("r")
            skip = (
                self.keys
                and not self.shortcuts
                and not self.old
                and await p.locator(".skip-setting").count()
            )
            await self.use(
                ".obstacle button"
                if self.old
                else ".skip-setting"
                if skip
                else ".inspector .refresh"
            )
            await p.wait_for_selector(".obstacle", state="hidden")
        settings = goal in ("budget", "team") or (goal == "review" and not self.old)
        typed_limit = False
        if settings and not self.old:
            target = {
                "budget": "[name=budget]",
                "review": "[name=review-first]",
                "team": "[name=executor]",
            }[goal]
            if goal in ("budget", "team"):
                await self.jump("b" if goal == "budget" else "t")
            if not await p.locator(target).is_visible():
                skips = p.locator(".skip-setting")
                # Use the real skip links with Tab + Enter, as seen in the
                # second interview round. Do not bypass native focus order.
                if (
                    self.keys
                    and goal == "budget"
                    and await p.locator("[data-type-limit]").count()
                ):
                    # The focused jump explicitly offers dollar entry. Type
                    # real digits into it and count the amount as one field
                    # just like every other text/number entry in this run.
                    await self.focus(p.locator("[data-type-limit]"))
                    await p.keyboard.type("1.25", delay=35)
                    self.trace.append("type")
                    await self.paint()
                    typed_limit = True
                elif (
                    self.keys
                    and goal in ("team", "budget")
                    and await skips.count() == 2
                ):
                    await self.use(
                        ".skip-setting:first-of-type"
                        if goal == "budget"
                        else ".skip-setting.choose-team"
                    )
                elif (
                    goal == "budget"
                    and await p.locator(".inspector .limit-readout span").is_visible()
                ):
                    await self.use(".inspector .limit-readout")
                else:
                    await self.use(ADVANCE)
        if self.old and goal != "budget":
            await self.use(PRICES, "3")
        if goal == "budget":
            if not typed_limit:
                await self.use(PRICES, "1.25")
            if not await p.is_checked("[name=goal-mode]"):
                await self.use("[name=goal-mode]")
            await self.use("[name=parallel]", "2")
        if goal == "review" and not self.old:
            await self.use("[name=review-first]")
        if goal == "team":
            direct = ".pair-team[data-lead=claude][data-pair=codex]"
            if (
                not self.old
                and not await p.locator(direct).is_visible()
                and await p.input_value("[name=executor]") != "claude"
            ):
                await self.use("[name=executor]", "claude")
            # Both the manual and the one-click route must post the
            # requested author AND the reviewer. The shortcut also opts in
            # to independent supervision, so verify that extra assertion.
            pair = ".pair-team[data-pair=codex]"
            if await p.locator(pair).is_visible():
                await self.use(pair)
                if not await p.is_checked("[name=supervise]"):
                    return "supervision not set"
            else:
                await self.jump("c")
                await self.use(".member input[value=codex]")
                await self.jump("v")
                await self.use("select[data-reviewer]", "codex")
        if (
            goal == "exhausted"
            and self.old
            and await p.locator(".wish .fields select").first.input_value() == "codex"
        ):
            await self.use(".wish .fields select", "claude")
        await self.observe()
        if self.person["access"] == "large-type":
            conflict = await p.locator(
                ".step b"
            ).evaluate_all("""els=>els.some(e=>e.clientWidth &&
                e.clientWidth<parseFloat(getComputedStyle(e).fontSize)*3 && e.offsetHeight > parseFloat(getComputedStyle(e).fontSize)*1.8)""")
            self.view &= not conflict
        if goal == "draft":
            return (
                ""
                if self.draft and not self.sent
                else "lost draft or sent before confirmation"
            )
        if not await p.locator(SEND).is_enabled():
            return "unexplained disabled action"
        if (
            self.keys
            and await p.evaluate('()=>!!document.activeElement.closest(".wish")')
            and await p.locator(SEND).get_attribute("aria-keyshortcuts")
            and (
                await p.locator(PROMPT).evaluate("e=>e===document.activeElement")
                or await p.locator(".wish[aria-keyshortcuts]").count()
            )
        ):
            await self.press("Control+Enter")
        else:
            await self.use(SEND)
        for _ in range(20):
            if self.sent:
                break
            await p.wait_for_timeout(25)
        if len(self.sent) != 1:
            return "request count " + str(len(self.sent))
        q = self.sent[0]
        if q["text"] != self.msg:
            return "changed text"
        funds, lead = q.get("funding"), q["executor"]
        price, workers = q.get("budget_usd"), q.get("workers")
        if not price or not 0 < price <= 15:
            return "invalid budget"
        if goal == "review":
            return "" if not q.get("run") else "work before approval"
        if goal == "team":
            return (
                ""
                if lead == "claude"
                and "codex" in q["team"]
                and (q["reviewer"] or {}).get("executor") == "codex"
                else "lost team"
            )
        if goal == "budget":
            ok = (
                price == 1.25
                and workers == 2
                and q.get("quotas")
                and all(
                    0 < v["usd"] <= price and 0 < v["workers"] <= 2
                    for v in q["quotas"].values()
                )
            )
            return "" if ok else "wrong cap"
        if goal == "api":
            return (
                ""
                if funds == "api" and lead == "gemini" and self.clear and q.get("run")
                else "API route or limit unclear"
            )
        if goal == "recover":
            return "" if self.checks >= 2 and self.draft else "no recovery"
        if goal == "exhausted":
            return (
                ""
                if lead in ["claude", "antigravity"] and funds != "api"
                else "invalid or spent source"
            )
        if not funds or not q.get("run"):
            return "no client-only automatic run"
        return (
            ""
            if funds == "client" and lead == "codex" and workers and 1 <= workers <= 6
            else "unsafe or wrong allocation"
        )

    async def run(self, where):
        try:
            note = await self.test(where)
        except (BrowserError, AssertionError, ValueError, TimeoutError) as err:
            note = type(err).__name__ + ": " + str(err).partition("\n")[0][:100]
            self.flags.append("error")
        steps = len(self.trace)
        if self.errors:
            note = ",".join(self.errors)
        ok = not note
        if self.started and not self.view and not note:
            self.flags.append("hidden_control")
        if self.small:
            self.flags.append("small_target")
        if self.clear and not self.billing:
            self.flags.append("unclear_text")
        if not ok and not self.flags:
            self.flags.append("dead_end")
        result = {
            "保留草稿": int(self.draft),
            "結果正確": int(ok),
            "畫面可讀": int(self.view),
            "容易開始": 1
            if self.started and steps <= self.budget
            else 0.5
            if self.started
            else 0,
            "不誤扣費": 1 if self.clear and self.billing else 0.5 if self.clear else 0,
            "處理順暢": 1 if ok and steps <= self.budget + 2 else 0.5 if ok else 0,
        }
        self.row.update(
            done=ok,
            note=note,
            steps=steps,
            needs={name: result[name] for name in self.person["needs"]},
        )
        return self.row


async def main(args):
    panel = json.loads(args.panel.read_text())
    budgets = {g["id"]: g["budget"] for g in panel["goals"]}
    people = [
        r for r in panel["people"] if not args.only or r["id"] in args.only.split(",")
    ]
    server = ThreadingHTTPServer(("127.0.0.1", 0), Lab)
    server.ui = args.ui.resolve()
    server.recovered = False
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_port}/"
    rows = []
    try:
        async with async_playwright() as pw:

            async def group(engine):
                cases = [r for r in people if r["engine"] == engine]
                if not cases:
                    return
                # Firefox follows the Mac's system keyboard navigation switch.
                options = (
                    {"firefox_user_prefs": {"accessibility.tabfocus": 7}}
                    if engine == "firefox"
                    else {}
                )
                browser = await getattr(pw, engine).launch(**options)
                try:
                    for r in cases:
                        w, h = map(int, r["device"].split("x"))
                        context = await browser.new_context(
                            viewport={"width": w, "height": h},
                            locale=r["market"],
                            color_scheme=r["appearance"],
                            has_touch=(w <= 768),
                            timezone_id="Asia/Taipei"
                            if r["market"] == "zh-TW"
                            else "America/Los_Angeles",
                        )
                        try:
                            page = await context.new_page()
                            page.set_default_timeout(9000)
                            trial = Trial(
                                page,
                                args.product,
                                r,
                                budgets[r["goal"]],
                                getattr(args, "shortcuts", False),
                                getattr(args, "reverse_entry", False),
                            )
                            row = await trial.run(url)
                            rows.append(row)
                            if args.only or row["note"] or len(rows) % 25 == 0:
                                print(
                                    len(rows),
                                    r["id"],
                                    r["goal"],
                                    row["note"] or "ok",
                                    row["steps"],
                                    row["flags"],
                                    flush=True,
                                )
                                if args.only:
                                    print(row["needs"], trial.trace, flush=True)
                        finally:
                            await context.close()
                finally:
                    await browser.close()

            engines = ("chromium", "webkit", "firefox")
            # Keep the same panel and steps when a desktop also runs
            # native simulators. Only the number of active browsers changes.
            if os.environ.get("SIMS_SERIAL") == "1":
                for engine in engines:
                    await group(engine)
            else:
                await asyncio.gather(*(group(k) for k in engines))
    finally:
        server.shutdown()
        server.server_close()
    assert len(rows) == len(people) > 0
    print(Counter(r["note"] or "ok" for r in rows))
    args.output.write_text(
        "".join(
            json.dumps(r, ensure_ascii=False) + "\n"
            for r in sorted(rows, key=lambda r: r["person"])
        )
    )


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--panel", type=Path, default=ROOT / "panel.json")
    ap.add_argument("--product", required=True)
    ap.add_argument("--output", type=Path, required=True)
    ap.add_argument("--ui", type=Path, default=CURRENT)
    ap.add_argument("--only")
    entry = ap.add_mutually_exclusive_group()
    entry.add_argument(
        "--reverse-entry",
        action="store_true",
        help="Separate replay using Shift+Tab first for keyboard API requests",
    )
    entry.add_argument(
        "--shortcuts",
        action="store_true",
        help="Use the visible keyboard shortcuts in an additional run",
    )
    asyncio.run(main(ap.parse_args()))
