"""Compare two live requests and keep a stale summary from selecting a new one.

The four goals use the site's offline exercises in separate temporary Git
projects. The screenshot, when requested, is the actual desktop dialog.
"""
import argparse
import json
import re
import tempfile
import time
from pathlib import Path

from overview import PANEL, POLL_TIMEOUT, SWITCH, Visit, snapshot
from panel import address, expect, project, require, sync_playwright
from recap import desktop, environment, fixtures


def prepare(root, binary, env, zh):
    examples = fixtures()
    cases = [
        ("notes", "行動筆記" if zh else "Field notes", "look"),
        ("transit", "大眾運輸" if zh else "Transit", "approve"),
        ("archive", "相片典藏" if zh else "Photo archive", "accept"),
        ("shop", "茶飲訂單" if zh else "Tea orders", "both"),
    ]
    projects, names, keys = [], [], []
    for case, label, reason in cases:
        folder, cli, seed = project(root, label, binary, env)
        projects.append((folder, cli, seed))
        cli(binary, "trust", "set", "trusted", folder)
        goal = examples[case, "zh-Hant" if zh else "en"]
        names.append(goal["title"])
        # Use the same paths and checks. Drop an optional question or
        # supply the correct draft on the first try to isolate each cause.
        for ticket in goal["tickets"]:
            steps = ticket["instructions"].splitlines()
            if ticket["id"] == "permission" and reason not in ("both", "approve"):
                steps = [s for s in steps if not s.startswith("ask ")]
            if ticket["id"] == "check" and reason not in ("both", "look"):
                steps = [s.removeprefix("[again] ") for s in steps if not s.startswith("write ")]
            ticket["instructions"] = "\n".join(steps)
        plan = root / f"{case}.json"
        plan.write_text(json.dumps(goal), encoding="utf-8")
        view = json.loads(cli(binary, "goal", "run", plan, "--yes", "--json", allow_wait=reason != "accept"))
        kinds = {need["kind"] for need in view["needs"]}
        require(kinds == ({"approve", "look"} if reason == "both" else {reason}), str(kinds))
        keys.append(view["id"])
    trusted, = (root / "home").rglob("trusted-folders.txt")
    trusted.with_name("recent-projects.txt").write_text(
        "".join(f"{folder}\n" for folder, _, _ in projects), encoding="utf-8")
    return projects, names, keys


def group(root, binary, browser, service, projects, locale):
    # Request eight appears below the initial six checkboxes in the spec.
    # It alone holds up a successor. The other requests must stay unchecked.
    folder, cli, _ = projects[0]
    tickets = []
    for i in range(1, 10):
        path = f"items/{i}"
        tickets.append({
            "id": f"item-{i}", "title": f"Item {i}", "mandate": {"write": [path]},
            "depends_on": ["item-8"] if i == 9 else [],
            "instructions": (f"ask wc -l request-{i}\n" if i < 9 else "") + f"write {path} ok",
            "checks": [{"name": "verify", "run": f"grep ok {path}"}],
        })
    path = root / "group.json"
    path.write_text(json.dumps({"title": "Grouped approvals", "executor": "fake",
                                "tickets": tickets}), encoding="utf-8")
    view = json.loads(cli(binary, "goal", "run", path, "--yes", "--json", allow_wait=True))
    need, = view["needs"]
    expected = sorted(need["items"], key=lambda x: (-x["holds_up"], x["since"]))
    require(len(expected) == 8 and expected[0]["ticket"] == "item-8", "Unexpected approval order")
    before = snapshot(binary, projects)
    with browser.new_context(locale=locale, viewport={"width": 320, "height": 820},
                             reduced_motion="reduce", service_workers="block") as ctx:
        link = address(service, folder, None).split("&project=", 1)[0]
        tab = Visit(ctx, link, locale)
        p = tab.page
        panel = p.locator(".welcome .overview")
        panel.get_by_role("searchbox").fill(view["id"])
        panel.locator(".activity-row").filter(has_text=view["title"]).press("Enter")
        decision = p.locator(".decision.approve")
        expect(decision).to_be_focused()
        expect(decision.locator(".which").first).to_have_attribute("data-ticket", "item-8")
        expect(decision.get_by_role("checkbox")).to_have_count(6)
        expect(decision.locator("input:checked")).to_have_count(1)
        expect(decision.locator('[data-ticket="item-8"] input')).to_be_checked()
        decision.locator("ol.tickets li:last-child > button").click()
        expect(decision.get_by_role("checkbox")).to_have_count(8)
        expect(decision.locator("input:checked")).to_have_count(1)
        tab.location(folder, view["id"])
        tab.fits(decision)
        require(not tab.errors, str(tab.errors))
    require(before == snapshot(binary, projects), "Revealing tickets changed a decision")
    print(locale, 320, "only the request with a successor is selected out of eight")


def visit(root, binary, browser, locale, output):
    env = environment(root)
    zh = locale == "zh-TW"
    started = time.monotonic()
    projects, names, keys = prepare(root, binary, env, zh)
    before = snapshot(binary, projects)
    with desktop(binary, env, root) as service:
        for width in (1280, 390):
            with browser.new_context(locale=locale, viewport={"width": width, "height": 820},
                                     color_scheme="light", reduced_motion="reduce",
                                     service_workers="block") as ctx:
                # A viewer can be ahead or behind the host. The four goals are
                # created here, so even the oldest wait cannot predate this run.
                skew = 12 if width == 1280 else -12
                ctx.add_init_script(f"const wall = Date.now; Date.now = () => wall() + ({skew})*60000")
                tab = Visit(ctx, address(service, projects[3][0], keys[3]), locale)
                p = tab.page
                switch = p.locator(SWITCH)
                expect(switch.locator(".number")).to_have_text("2", timeout=POLL_TIMEOUT)
                switch.click()
                box = p.locator(PANEL + " .overview")
                tab.rows(box, names[:3])
                box.locator('.overview-filters [data-group="attention"]').click()
                tab.rows(box, names[:2])
                first = box.locator(".activity-row").first
                expect(first).to_contain_text(names[1])
                box.locator("[data-priority]").select_option("oldest")
                expect(first).to_contain_text(names[0])
                pattern = r"最久已等候 (\d+) (秒|分)" if zh else r"Longest wait (\d+) (s|min)"
                ages = box.locator(".activity-row .activity-progress")
                expect(ages).to_have_count(2)
                for text in ages.all_inner_texts():
                    age = re.search(pattern, text)
                    require(age is not None, f"Missing wait on a viewer with {skew:+} min clock offset")
                    minutes = age[2] in ("分", "min")
                    elapsed = int(age[1]) * (60 if minutes else 1)
                    require(elapsed <= time.monotonic() - started + (31 if minutes else 1),
                            f"Wait predates all projects with {skew:+} min clock offset")
                tab.fits(box)
                if output:
                    output.mkdir(parents=True, exist_ok=True)
                    stem = "aixlarity-ui-" + ("zh-" if zh else "") + "overview"
                    p.mouse.move(1, 1)
                    p.evaluate("document.fonts.ready")
                    if width == 1280:
                        p.screenshot(path=output / f"{stem}.png")
                    else:
                        require(box.evaluate("e=>e.scrollHeight<=e.clientHeight+1"), "Clipped preview")
                        p.locator(PANEL).screenshot(path=output / f"{stem}-compact.png")
                box.locator("[data-reason]").select_option("approve")
                tab.rows(box, [names[1]])
                require(before == snapshot(binary, projects), "Viewing a request changed the journal")
                # Answer only in the CLI. The old row is still on screen
                # when the owner presses Enter. No second answer may follow.
                if width == 390:
                    tab.disconnect = True
                    projects[1][1](binary, "goal", "deny", "permission", "--goal", keys[1])
                    before = snapshot(binary, projects)
                first.press("Enter")
                expect(p.locator(".head h1")).to_have_text(names[1], timeout=POLL_TIMEOUT)
                tab.location(projects[1][0], keys[1])
                if width == 390:
                    expect(p.get_by_text("待辦內容已變動" if zh else "The request changed.")).to_be_visible()
                    expect(p.locator(".decision:focus")).to_have_count(0)
                else:
                    expect(p.locator(".decision.approve")).to_be_focused()
                require(not tab.errors, str(tab.errors))
                require(before == snapshot(binary, projects), "Navigation changed a decision")
                print(locale, width, f"host wait with {skew:+} min offset, impact, cause and", "changed request" if width == 390 else "focus", "passed")
        group(root, binary, browser, service, projects, locale)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--browser", choices=("chromium", "firefox", "webkit"), default="chromium")
    args = parser.parse_args()
    with sync_playwright() as pw, getattr(pw, args.browser).launch() as browser:
        for locale in ("zh-TW", "en-US"):
            with tempfile.TemporaryDirectory(prefix="aix-priority-") as tmp:
                visit(Path(tmp).resolve(), args.binary.resolve(strict=True), browser, locale, args.screenshots)
