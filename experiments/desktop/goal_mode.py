"""Exercise goal allocation in isolated desktops. The planner fixture never calls a model."""
import argparse
import json
import os
import shutil
import tempfile
from pathlib import Path

from panel import (
    AGENTS, NAMES, ROLES, Visit, address, advanced, expect, local_service, project, require,
    sync_playwright,
)

CASES = [
    "one program", "keyboard pair", "unavailable partner", "separate reviewer",
    "large team", "small budget", "pause one program", "raise the ceiling",
    "change planner", "reject invalid concurrency",
]


def run(page, folder, link, number, case):
    visit = Visit(page, number, case, folder)
    lead, peer = visit.lead, visit.peer
    third = next(name for name in AGENTS if name not in (lead, peer))
    page.goto(link)
    advanced(page)
    page.fill("textarea[name=text]", f"{visit.label} · {CASES[case]}")
    fields = page.locator(".wish .fields select")
    fields.first.select_option(lead)
    # The member grid follows on the next frame. A checkbox for the former
    # planner is still selected and disabled until that frame arrives.
    expect(page.locator(f'.member input[value="{lead}"]')).to_be_disabled()
    submit = page.locator(".wish button.primary[type=submit]")
    if case == 1:
        visit.use(f'.member input[value="{peer}"]', "press", "Space")
    elif case == 2:
        if not page.locator(f'.member input[value="{peer}"]').is_visible():
            page.click(".local-team details > summary")
        expect(page.locator(f'.member input[value="{peer}"]')).not_to_be_checked()
        page.check(f'.member input[value="{peer}"]')
        expect(page.locator(".obstacle")).to_contain_text("Sign-in unavailable")
        expect(submit).to_be_disabled()
        page.uncheck(f'.member input[value="{peer}"]')
        page.check(f'.member input[value="{third}"]')
    elif case == 3:
        fields.nth(3).select_option(peer)
    elif case != 0:
        page.click(".team-summary button")
    price = 0.75 if case == 5 else 10 + number
    page.fill(".wish .fields input[type=number]", str(price))
    page.check("input[name=goal-mode]")
    if case == 8:
        fields.first.select_option(peer)
        lead, peer = peer, lead
        expect(page.locator(f'.member input[value="{lead}"]')).to_be_disabled()
    if case == 9:
        page.fill("input[name=parallel]", "101")
        submit.click()
        require(not visit.sent, "accepted more than 100 workers")
    size = 100 if case == 4 else 2 + number
    page.fill("input[name=parallel]", str(size))
    page.fill(f"input[name=agents-{lead}]", "2")
    page.fill(f"input[name=usd-{lead}]", str(price / 2))
    visit.layout()
    if case == 1:
        visit.use(submit, "press", "Enter")
    else:
        submit.click()
    page.wait_for_selector(".quota-card", timeout=8000)
    require(len(visit.sent) == 1, "duplicate or missing plan")
    posted = visit.sent[0]
    ids = [{lead}, {lead, peer}, {lead, third}, {lead, peer}][case] if case < 4 else set(AGENTS)
    require(posted["workers"] == size and posted["executor"] == lead, "wrong global limit or lead")
    require(set(posted["quotas"]) == ids, "selected programs changed")
    require(posted["quotas"][lead] == {"usd": price / 2, "workers": 2}, "wrong planner limits")
    if case == 3:
        require(posted["reviewer"]["executor"] == peer and not posted["team"], "reviewer can write")
    expect(page.locator(".quota-card")).to_have_count(len(ids))
    page.click(".quota-editor summary")
    changed = 0 if case == 6 else price if case == 7 else price / 4
    page.fill(f".quota-editor [name=usd-{lead}]", str(changed))
    page.click(".quota-editor button[type=submit]")
    card = page.locator(".quota-card").filter(has_text=NAMES[lead])
    balance = card.locator("small").first
    expect(balance).to_contain_text(f"${changed:.2f}")
    if case == 6:
        # Do not match the zero already shown for spending or reservations.
        expect(card.locator(".warn")).to_be_visible()
        page.fill(f".quota-editor [name=usd-{lead}]", "7.5")
        page.click(".quota-editor button[type=submit]")
        expect(balance).to_contain_text("$7.50")
        expect(card.locator(".warn")).to_have_count(0)
    visit.layout()
    require(not visit.errors, str(visit.errors))
    return dict(lead=lead, workers=size, changed_usd=changed, providers=sorted(ids))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--smoke", action="store_true")
    parser.add_argument("--start", type=int, default=0)
    parser.add_argument("--end", type=int, default=len(ROLES))
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    chrome = shutil.which("chromium") or shutil.which("google-chrome")
    mac = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    results = []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=mac if os.path.isfile(mac) else chrome)
        for n in range(args.start, args.start + 1 if args.smoke else args.end):
            with tempfile.TemporaryDirectory(prefix="aix-goal-ui-") as tmp:
                root = Path(tmp).resolve()
                home = root / "home"
                home.mkdir()
                env = dict(HOME=str(home), SHELL="/bin/sh", TMPDIR=str(root),
                           PATH="/usr/bin:/bin:/usr/sbin:/sbin", LANG="en_US.UTF-8")
                folder, command, _ = project(root, ROLES[n][1], binary, env)
                command(binary, "trust", "set", "trusted", folder)
                process = local_service(binary, env, root)
                try:
                    for j, case in enumerate(CASES):
                        locale = ("zh-TW", "en-US")[(n+j) % 2]
                        theme = ("light", "dark")[(n//2+j) % 2]
                        width = (1024, 1152, 1280, 1440, 1600)[(n+j) % 5]
                        ctx = browser.new_context(locale=locale, color_scheme=theme,
                                                  viewport=dict(width=width, height=800))
                        try:
                            data = run(ctx.new_page(), folder, address(process, folder, None), n, j)
                            results.append(dict(role=ROLES[n][0], task=case, locale=locale,
                                                theme=theme, width=width, **data))
                        finally:
                            ctx.close()
                finally:
                    process.stdin.close()
                    process.wait(15)
            print(f"{len(results)} verified", flush=True)
            args.output.write_text(json.dumps(results, ensure_ascii=False, indent=2) + "\n")
        browser.close()


if __name__ == "__main__":
    main()
