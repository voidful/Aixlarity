"""A repeatable desktop usability simulation. No vendor requests or real projects.

Use the packaged helper with --binary to include the shipped HTML, CSS and JS.
Only provider availability and model answers are scripted. Exercise the real app
service, Git snapshots, permission cards, scheduler, result viewer and rollback.
Each participant gets a fresh browser profile. Each cohort has a throwaway home.
"""

import argparse
import json
import shutil
import subprocess
import tempfile
import time
from pathlib import Path
from urllib.parse import quote

from playwright.sync_api import Error, TimeoutError as PlaywrightTimeout, expect, sync_playwright

ROLES = [
    ("First project", "welcome"),
    ("Returning maintainer", "changelog"),
    ("Frontend developer", "navbar"),
    ("Backend developer", "orders"),
    ("Student", "sorting"),
    ("Teacher", "examples"),
    ("Test engineer", "regression"),
    ("Data analyst", "metrics"),
    ("UX writer", "copy"),
    ("Accessibility specialist", "labels"),
    ("Solo founder", "signup"),
    ("Open source contributor", "docs"),
    ("Release manager", "version"),
    ("Library maintainer", "exports"),
    ("Researcher", "scoring"),
    ("Bilingual author", "翻譯"),
    ("Platform engineer", "health"),
    ("Design engineer", "palette"),
    ("Technical lead", "contract"),
    ("Part-time developer", "小工具"),
]
# Human actions include clicks, keyboard activations, selections and filled
# fields. Waiting for Git, browser startup and fixture creation is not a click.
JOURNEYS = [
    ("trust and plan with all three", 7),
    ("keyboard pair with a reviewer", 8),
    ("recover from a missing sign-in", 8),
    ("prevent self-review then correct it", 9),
    ("select an author's tickets and reassign", 10),
    ("find a ticket by agent and inspect terms", 9),
    ("record a scoped plan correction", 9),
    ("decline a command with guidance", 5),
    ("inspect the full source and cite a line", 8),
    ("apply, verify and undo without losing local edits", 5),
]
NAMES = {"claude": "Claude", "codex": "Codex", "antigravity": "Antigravity"}
AGENTS = list(NAMES)
# Older helpers had two views and no data-view attribute.
LIST_VIEW = ".views button[data-view=list], .views .group:last-child button:nth-child(2):not([data-view])"
# A very satisfied simulation needs all task assertions, the interaction
# budget, unobstructed controls, no JS faults, and responsive local actions.
MAX_INTERACTION_MS = 2500
MAX_JOURNEY_MS = 15000


def failure_location(error):
    """Keep the failing local check, never Playwright's URL, DOM text or call log."""
    if isinstance(error, PlaywrightTimeout):
        kind = "browser timeout"
    elif isinstance(error, AssertionError):
        kind = "assertion failed"
    elif isinstance(error, OSError):
        kind = "system error"
    else:
        kind = "browser or helper error"
    # Even the first line may contain the one-time desktop link. Only report
    # locations in known test files, including the caller of require().
    frame = error.__traceback__
    locations = []
    while frame:
        code = frame.tb_frame.f_code
        name = Path(code.co_filename).name
        if name in ("panel.py", "collaboration_500.py") and code.co_name != "require":
            locations.append(f"{name}:{frame.tb_lineno}")
        frame = frame.tb_next
    return " at ".join([kind, *locations[-2:]])


def require(condition, reason):
    if not condition:
        raise AssertionError(reason)


def workspace_panel(page, section):
    """Use the navigation that a person sees. Older releases have one page."""
    page.locator("main.setup, .start .wish, .start .paste, .setup .overview").first.wait_for(state="attached")
    bar = page.locator(".setup .rail")
    if bar.count():
        row = bar.locator("button.nav-row").nth(("compose", "history", "import").index(section))
        if row.get_attribute("aria-current") != "page":
            if not row.is_visible():
                bar.locator(".nav-more").click()
            row.click()
        expect(row).to_have_attribute("aria-current", "page")
    if section == "import":
        if not page.locator(".paste textarea").is_visible():
            page.locator(".paste > summary").click()
        expect(page.locator(".paste textarea")).to_be_visible()


def advanced(page):
    """Reveal manual overrides only in tests that explicitly specify them."""
    workspace_panel(page, "compose")
    page.wait_for_selector(".members", state="attached", timeout=10000)
    details = page.locator(".wish .advanced")
    if details.count() and not details.evaluate("e => e.open"):
        details.locator("summary").first.click()


def project(root, label, binary, env):
    folder = root / label
    folder.mkdir()

    def command(*args, allow_wait=False):
        run = subprocess.run(
            args,
            cwd=folder,
            env=env,
            text=True,
            capture_output=True,
            timeout=45,
            check=False,
        )
        if not allow_wait:
            require(run.returncode == 0, f"{args[1]} failed: {run.stderr[:120]}")
        return run.stdout

    command("git", "init", "-q")
    (folder / "README.md").write_text("Local sample\n")
    command("git", "add", "README.md")
    command(
        "git",
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-qm",
        "Sample",
    )

    def seed(asking):
        tickets = []
        for i, part in enumerate(["lib", "doc", "test"]):
            path = f"{part}/{label}.txt"
            text = f"write {path} {label}-{part}"
            if asking and i == 0:
                # FakeExecutor treats ask as a question only. No command runs.
                text = "ask rm -rf build\n" + text
            tickets.append(
                {
                    "id": part,
                    "title": f"{label} / {part}",
                    "instructions": text,
                    "mandate": {"write": [part]},
                    "checks": [{"name": "nonempty", "run": f"test -s {path}"}],
                }
            )
        goal_file = root / "sample.json"
        goal_file.write_text(
            json.dumps(
                {
                    "title": label + (" question" if asking else " complete"),
                    "tickets": tickets,
                    "executor": "fake",
                }
            )
        )
        goal = json.loads(
            command(
                binary, "goal", "run", goal_file, "--yes", "--json", allow_wait=asking
            )
        )
        require(
            goal["counts"]["blocked" if asking else "integrated"]
            == (1 if asking else 3),
            "bad fixture",
        )
        return goal["id"]

    return folder, command, seed


def local_service(binary, env, root):
    return subprocess.Popen(
        [binary, "app", "--shell"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        cwd=root,
        env=env,
        text=True,
    )


def address(process, folder, goal):
    process.stdin.write("link\n")
    process.stdin.flush()
    while line := process.stdout.readline():
        if "link" in (entry := json.loads(line)):
            return (
                entry["link"]
                + "&project="
                + quote(str(folder))
                + (f"&goal={goal}" if goal else "")
            )
    raise RuntimeError("desktop helper ended")


class Visit:
    def __init__(self, page, role, journey, folder):
        self.page, self.role, self.journey = page, role, journey
        self.label = ROLES[role][1]
        self.tabs = 0
        self.completed = False
        self.layout_ok = True
        self.shift = None
        self.in_view = None
        self.folder = folder
        self.errors, self.actions, self.lags, self.sent = [], [], [], []
        page.on("pageerror", lambda e: self.errors.append(str(e)[:120]))
        page.set_default_timeout(3500)
        page.route("**/api/call", self.serve)
        self.lead = AGENTS[role % 3]
        self.peer = AGENTS[(role + 1) % 3]

    def serve(self, route):
        body = route.request.post_data_json
        method, params = body["method"], body["params"]
        if method == "goals/executors":
            offers = []
            for name in AGENTS:
                blocked = self.journey == 2 and name == self.peer
                problem = {"says": "Sign-in unavailable"} if blocked else None
                offers.append(
                    {
                        "id": name,
                        "models": ["small", "large"],
                        "problem": problem,
                        "version": "test",
                    }
                )
            offers.append({"id": "fake", "models": []})
            return route.fulfill(json={"result": {"executors": offers}})
        if method == "goals/plan":
            # The only planner here is this fixture. Feed its deterministic
            # proposal to the real service as a draft, never launch a vendor.
            self.sent.append(params)
            workers = [params["executor"], *params["team"]]
            tickets = []
            for i, name in enumerate(workers):
                tickets.append(
                    {
                        "id": f"step{i}",
                        "title": f"{self.label} / task {i}",
                        "instructions": f"Check {self.label} in module {i}",
                        "executor": name if i else None,
                        "mandate": {"write": [f"module{i}"]},
                        "checks": [{"name": "format", "run": "true"}],
                    }
                )
            spec = {
                "title": params["text"],
                "executor": workers[0],
                "team": workers[1:],
                "model": params["model"],
                "reviewer": params.get("reviewer"),
                "tickets": tickets,
                "limits": {
                    key: params[key]
                    for key in ("budget_usd", "quotas", "workers") if key in params
                },
            }
            body.update(method="goals/create", params={"json": json.dumps(spec)})
            return route.continue_(post_data=json.dumps(body))
        if method == "goals/command":
            if params["command"]["do"] in ("mode", "request"):
                self.errors.append("unexpected paid operation")
                return route.abort()
        elif method not in {
            "projects/list",
            "goals/list",
            "goals/files",
            "goals/sizes",
            "goals/view",
            "goals/preview_quotas",
            "goals/agents",
            "goals/specs",
            "goals/dossier",
            "goals/ticket_diff",
            "goals/accept",
            "goals/undo",
            "goals/diff",
            "goals/instruction_issues",
            "goals/changed_text",
            "goals/folders",
            "goals/findings",
            "goals/trust",
        }:
            self.errors.append("unexpected service: " + method)
            return route.abort()
        route.continue_()

    def use(self, locator, action="click", value=None):
        loc = self.page.locator(locator) if isinstance(locator, str) else locator
        start = time.monotonic()
        expect(loc).to_be_visible(timeout=3500)
        if action == "press":
            # Reuse the visible-on-focus jumps instead of tabbing through
            # every example and every provider. Both paths still require
            # native Tab and Enter. Never call focus() on the destination.
            if loc.evaluate("el=>!!el.closest('.member')") and self.page.locator(".skip-setting.choose-team").count():
                if self.page.locator(".draft textarea").evaluate("e=>e===document.activeElement"):
                    self.use(".skip-setting.choose-team", "press", "Enter")
            if loc.evaluate("el=>el.matches('.wish button[type=submit]')") and self.page.locator(".back-to-request").is_visible():
                if self.page.evaluate("()=>!!document.activeElement.closest('.inspector')"):
                    self.use(".back-to-request", "press", "Enter")
            # Use the real focus order. Direct focus() hides keyboard traps.
            for _ in range(18):
                if loc.evaluate("el => el === document.activeElement"):
                    break
                reverse = loc.evaluate(
                    "el => !!(document.activeElement.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_PRECEDING)"
                )
                self.page.keyboard.press("Shift+Tab" if reverse else "Tab")
                self.tabs += 1
            expect(loc).to_be_focused(timeout=500)
        if value is None:
            getattr(loc, action)()
        else:
            getattr(loc, action)(value)
        self.actions.append(action)
        self.lags.append(round((time.monotonic() - start) * 1000))

    def layout(self):
        bad = self.page.evaluate("""() => {
          const clipped = [...document.querySelectorAll('.member,.assignment,.quota-card,.quota-fields,.quota-editor,.fields button,.fields select,.source-tabs button')]
            .filter(el => el.clientWidth && el.scrollWidth > el.clientWidth + 2).map(el=>el.className);
          if(document.documentElement.scrollWidth>innerWidth+1)clipped.push('window');
          if(document.querySelector('.strip.bad'))clipped.push('app error');
          return clipped;
        }""")
        self.layout_ok &= not bad
        require(not bad, f"layout or service fault: {bad}")

    def plan(self):
        j, use, page = self.journey, self.use, self.page
        page.wait_for_selector(".members", state="attached")
        submit = page.locator("form.wish button.primary[type=submit]")
        if j == 0:
            expect(submit).to_be_disabled()
            use(".trust button")
            # Wait for the service to confirm trust before measuring the form.
            expect(page.locator(".trust button")).to_have_count(0)
        self.layout()
        # A template row that vanishes on the first keystroke moves every
        # control below it. Compare form-relative positions, not page scroll.
        def controls():
            return page.evaluate("""async () => {
              await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
              const form = document.querySelector('form.wish');
              const submit = form.querySelector('button.primary[type=submit]').getBoundingClientRect();
              return [submit.top - form.getBoundingClientRect().top, submit.bottom <= innerHeight && submit.top >= 0];
            }""")

        before, self.in_view = controls()
        title = f"{self.label} change {j}"
        use("textarea[name=text]", "fill", title)
        after, _ = controls()
        self.shift = round(abs(after - before))
        advanced(page)
        fields = page.locator("form.wish .fields select")
        if self.lead != "claude":
            use(fields.nth(0), "select_option", self.lead)
        member = f'.member input[value="{self.peer}"]'
        if j == 1:
            use(member, "press", "Space")
            use(fields.nth(3), "select_option", self.peer)
        elif j == 2:
            if not page.locator(member).is_visible():
                use(".local-team details > summary")
            use(member)
            expect(submit).to_be_disabled()
            expect(page.locator(".obstacle")).to_contain_text("Sign-in unavailable")
            use(member)
            use(f'.member input[value="{AGENTS[(self.role + 2) % 3]}"]')
        elif j == 3:
            use(fields.nth(3), "select_option", self.lead)
            use(fields.nth(1), "select_option", "small")
            use(fields.nth(4), "select_option", "small")
            expect(submit).to_be_disabled()
            expect(page.locator(".peer [role=alert]")).to_be_visible()
            use(fields.nth(4), "select_option", "large")
            use(member)
        else:
            use(".team-summary button")
        budget = self.role + 2
        use(".wish .fields input[type=number]", "fill", str(budget))
        expect(submit).to_be_enabled()
        self.layout()
        use(submit, "press", "Enter") if j == 1 else use(submit)
        page.wait_for_selector(".assignment")
        require(len(self.sent) == 1, "request lost or duplicated")
        data = self.sent[0]
        expected = (
            [x for x in AGENTS if x != self.lead]
            if j not in (1, 2, 3)
            else [self.peer if j != 2 else AGENTS[(self.role + 2) % 3]]
        )
        require(
            data["executor"] == self.lead and data["team"] == expected, "wrong team"
        )
        require(data["text"] == title and data["budget_usd"] == budget, "wrong terms")
        if j == 1:
            require(data["reviewer"]["executor"] == self.peer, "wrong reviewer")
        elif j == 3:
            require(
                data["reviewer"] == {"executor": self.lead, "model": "large"},
                "wrong model",
            )
        else:
            require(not data["reviewer"], "unexpected reviewer")
        expect(page.locator(".assignment:enabled")).to_have_count(len(expected) + 1)
        for name in [self.lead, *expected]:
            expect(page.locator(".assignments")).to_contain_text(NAMES[name])
        if j == 4:
            use(page.locator(".assignment").filter(has_text=NAMES[self.peer]))
            use(page.locator(".acts .opens").last)
            use(
                page.locator(".popover .models button").filter(
                    has_text=NAMES[self.lead]
                )
            )
            use(".popover .primary")
            expect(
                page.locator(".assignment").filter(has_text=NAMES[self.peer])
            ).to_be_disabled()
        if j == 5:
            use("input.filter", "fill", self.peer)
            use(".views button.link")
            expect(page.locator(".acts .who")).to_contain_text(self.label)
            use(LIST_VIEW)
            use(".line.selected .what button")
            expect(page.locator(".drawer .terms")).to_contain_text("format")
        if j == 6:
            use(page.locator(".assignment").filter(has_text=NAMES[self.peer]))
            use(".box textarea", "fill", f"Keep {self.label} compatible.")
            use(page.locator(".box button[type=submit]").first)
            use(".speak .opens")
            expect(page.locator(".popover")).to_contain_text(
                f"Keep {self.label} compatible."
            )
            require(len(self.sent) == 1, "draft sent without confirmation")

    def existing(self):
        use, page = self.use, self.page
        if self.journey == 7:
            expect(page.locator(".decision.approve")).to_contain_text("rm -rf build")
            use("button[data-key=n]")
            use(".decision.approve input[name=note]", "fill", f"Preserve {self.label}")
            use(".decision.approve form button.primary")
            expect(page.locator(".decision.accept")).to_be_visible(timeout=6000)
            require(not (self.folder / "lib").exists(), "approval changed the project")
            return
        use(".decision.accept .buttons button.primary")
        page.wait_for_selector(".result nav .file")
        name = f"lib/{self.label}.txt"
        if self.journey == 8:
            use(".result nav input", "fill", self.label + ".txt")
            expect(page.locator(".result nav button")).to_have_count(3)
            use(page.locator(".result nav button").filter(has_text=name))
            expect(page.locator(".result .diff")).to_contain_text(f"{self.label}-lib")
            use(".source-tabs button:last-of-type")
            expect(page.locator(".source")).to_contain_text(f"{self.label}-lib")
            use(".source .at button")
            expect(page.locator(".desk textarea")).to_have_value(name + ":1 ")
            expect(page.locator(".desk textarea")).to_be_focused()
        else:
            touch = self.folder / "README.md"
            touch.write_text(f"Pending edit {self.role}")
            use(".decision.accept .buttons .primary")
            undo = page.locator("aside.side > div > .buttons button").first
            expect(undo).to_be_visible()
            require(
                (self.folder / name).read_text().strip() == self.label + "-lib",
                "result missing",
            )
            use(undo)
            expect(page.locator(".decision.accept")).to_be_visible()
            require(
                not (self.folder / name).exists()
                and touch.read_text() == f"Pending edit {self.role}",
                "unsafe undo",
            )

    def run(self, link):
        self.page.goto(link)
        self.plan() if self.journey < 7 else self.existing()
        self.layout()
        expected = (
            "zh-Hant" if self.page.evaluate("navigator.language") == "zh-TW" else "en"
        )
        expect(self.page.locator("html")).to_have_attribute("lang", expected)
        self.completed = True
        require(not self.errors, f"runtime: {self.errors}")
        require(len(self.actions) <= JOURNEYS[self.journey][1], "too many gestures")
        require(max(self.lags) <= MAX_INTERACTION_MS, "slow interaction")


def cohort(browser, args, number, report):
    with tempfile.TemporaryDirectory(prefix="aix-desktop-") as directory:
        root = Path(directory).resolve()
        home = root / "home"
        home.mkdir()
        env = {
            "HOME": str(home),
            "SHELL": "/bin/sh",
            "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
            "LANG": "en_US.UTF-8",
            "TMPDIR": str(root),
        }
        folder, command, seed = project(root, ROLES[number][1], args.binary, env)
        process = local_service(args.binary, env, root)
        try:
            for j, (task, budget) in enumerate(JOURNEYS):
                if j == 1:
                    command(args.binary, "trust", "set", "trusted", folder)
                if j == 7:
                    question = seed(True)
                if j == 8:
                    done = seed(False)
                goal = None if j < 7 else question if j == 7 else done
                locale = ["zh-TW", "en-US"][(number + j) % 2]
                width = [1024, 1280, 1440, 1600, 1152][(number + 3 * j) % 5]
                height = [720, 854, 900, 768][(number + j) % 4]
                theme = ["dark", "light"][(number // 2 + j) % 2]
                context = browser.new_context(
                    viewport={"width": width, "height": height},
                    locale=locale,
                    color_scheme=theme,
                    reduced_motion="reduce" if number % 3 == 0 else "no-preference",
                )
                page = context.new_page()
                visit = Visit(page, number, j, folder)
                failure = None
                start = time.monotonic()
                try:
                    visit.run(address(process, folder, goal))
                    require(
                        (time.monotonic() - start) * 1000 <= MAX_JOURNEY_MS,
                        "slow journey",
                    )
                except (AssertionError, Error, OSError, RuntimeError) as e:
                    failure = failure_location(e)
                    print(f"{number:02}/{j} {failure}", flush=True)
                    if args.diagnostics:
                        args.diagnostics.mkdir(exist_ok=True, parents=True)
                        page.screenshot(
                            path=args.diagnostics / f"failed-{number}-{j}.png"
                        )
                finally:
                    elapsed = round((time.monotonic() - start) * 1000)
                    checks = {
                        "task": visit.completed,
                        "layout": visit.layout_ok and (visit.shift or 0) <= 2 and visit.in_view is not False,
                        "runtime": not visit.errors,
                        "effort": len(visit.actions) <= budget,
                        "responsiveness": max(visit.lags, default=0)
                        <= MAX_INTERACTION_MS
                        and elapsed <= MAX_JOURNEY_MS,
                    }
                    report.append(
                        {
                            "id": f"P{number * 10 + j + 1:03}",
                            "role": ROLES[number][0],
                            "task": task,
                            "language": locale,
                            "screen": [width, height],
                            "theme": theme,
                            "lead": visit.lead if j < 7 else "fake",
                            "reduced_motion": number % 3 == 0,
                            "plan_shift_px": visit.shift,
                            "plan_in_view": visit.in_view,
                            "actions": len(visit.actions),
                            "focus_tabs": visit.tabs,
                            "allowed": budget,
                            "worst_ms": max(visit.lags, default=0),
                            "elapsed_ms": elapsed,
                            "criteria_met": sum(checks.values()),
                            "missed": [k for k, v in checks.items() if not v],
                            "issue": failure,
                        }
                    )
                    context.close()
        finally:
            process.stdin.close()
            process.wait(15)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--binary", type=Path, default=Path("target/debug/aixlarity"))
    p.add_argument("--output", type=Path, required=True)
    p.add_argument("--diagnostics", type=Path)
    p.add_argument("--smoke", action="store_true")
    args = p.parse_args()
    args.binary = args.binary.resolve(strict=True)
    chrome = shutil.which("chromium") or shutil.which("google-chrome")
    if Path("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome").is_file():
        chrome = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    report = []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=chrome, headless=True)
        for n in range(1 if args.smoke else len(ROLES)):
            cohort(browser, args, n, report)
            count = sum(x["issue"] is None and x["criteria_met"] == 5 for x in report)
            print(f"{count}/{len(report)} met all criteria", flush=True)
            args.output.write_text(
                "[\n"
                + ",\n".join(json.dumps(x, ensure_ascii=False) for x in report)
                + "\n]\n"
            )
        browser.close()
    raise SystemExit(int(count != len(report)))


if __name__ == "__main__":
    main()
