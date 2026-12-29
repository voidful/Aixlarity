"""Build the offline report, then try mixed, partial and invalid local exports."""

import argparse
import json
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[2]
HEADER = "事件名稱,ax_surface,ax_page,ax_lang,ax_step,事件計數\n"
SITE = """page_view,site,home,en,(not set),100
ax_attempt,site,home,en,copy,24
ax_obstacle,site,home,en,copy_manual,7
ax_recovery,site,home,en,copy_recovered,3
ax_need_open,site,home,en,(not set),12
ax_need_submit,site,home,en,need.waiting.progress,4
ax_need_submit,site,home,en,need.waiting.alerts,2
ax_need_submit,site,home,en,need.quota.progress,1
page_view,site,android,zh_tw,(未設定),9
ax_need_open,site,android,zh_tw,(未設定),5
ax_need_submit,site,android,zh_tw,need.mobile.price,3
"""
DESKTOP = """ax_desktop_start,desktop,workspace,zh_tw,,13
ax_attempt,desktop,workspace,zh_tw,plan,9
ax_obstacle,desktop,workspace,zh_tw,plan_blocked,4
ax_recovery,desktop,workspace,zh_tw,plan_recovered,2
ax_success,desktop,workspace,zh_tw,plan_done,7
ax_attempt,desktop,workspace,zh_tw,report,10
ax_success,desktop,workspace,zh_tw,report_done,10
ax_need_open,desktop,workspace,zh_tw,,5
ax_need_submit,desktop,workspace,zh_tw,need.repo.handoff,3
ax_need_submit,desktop,workspace,zh_tw,need.approval.review,1
"""


def check(page, url):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda req: errors.append("network") if req.url != url else None)
    page.goto(url)

    def field(name):
        return page.locator("#" + name)

    def load(data):
        field("source").set_input_files({
            "name": "test.csv", "mimeType": "text/csv", "buffer": data.encode(),
        })

    def check_widths():
        for width in (320, 390, 768, 914, 1100, 1440):
            page.set_viewport_size({"width": width, "height": 860})
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), width

    expect(field("results")).to_be_hidden()
    load(HEADER + SITE + DESKTOP + "ax_attempt,desktop,workspace,zh_tw,unrecognized,5\n")
    expect(field("answers")).to_have_text("10")
    expect(field("notice")).to_contain_text("排除 1 列")
    expect(field("pairs")).not_to_contain_text("unrecognized")
    field("pair-filter").select_option("waiting")
    expect(field("pair-count")).to_contain_text("共 10 筆回覆，其中 6 筆")
    expect(field("pairs").locator("strong")).to_have_text(["4", "2"])
    expect(field("pairs")).to_contain_text("需要我處理時再通知")
    expect(field("problems")).to_contain_text("嘗試 24 次")
    check_widths()
    field("page").select_option("home")
    expect(field("pair-filter")).to_have_value("")
    expect(field("answers")).to_have_text("7")
    field("lang").select_option("zh_tw")
    expect(field("answers")).to_have_text("0")
    expect(field("pair-filter")).to_be_disabled()
    expect(field("pairs")).to_contain_text("沒有可用")

    field("surface").select_option("desktop")
    expect(field("unit")).to_contain_text("桌面視窗")
    expect(field("views")).to_have_text("13")
    expect(field("page")).to_be_disabled()
    expect(field("answers")).to_have_text("4")
    expect(field("pairs")).to_contain_text("開啟專案 → 看懂分工與交接過程")
    expect(field("actions")).to_contain_text("查看協作說明")
    field("pair-filter").select_option("repo")
    expect(field("pair-count")).to_contain_text("共 4 筆回覆，其中 3 筆")
    expect(field("pairs").locator("strong")).to_have_text(["3"])
    expect(field("problems")).to_contain_text("重試成功 2 次（50.0%）")
    check_widths()
    field("surface").select_option("site")
    expect(field("page")).to_be_enabled()
    expect(field("page")).to_have_value("")
    expect(field("pair-filter")).to_have_value("")
    expect(field("views")).to_have_text("9")

    load(HEADER + ",,,,,120\n" + DESKTOP)
    expect(field("surface")).to_have_value("desktop")
    expect(field("notice")).to_contain_text("匯出資料可能不完整")
    expect(field("problems")).not_to_contain_text("%")
    expect(field("problems")).to_contain_text("重試成功 2 次")
    load(HEADER + DESKTOP.replace("plan_done,7", "plan_done,5"))
    expect(field("problems")).to_contain_text("事件數量不一致")
    expect(field("problems").locator(".issue").filter(has_text="送出規劃要求")).not_to_contain_text("%")
    expect(field("problems").locator(".issue").filter(has_text="查看協作說明")).to_contain_text("0.0%")
    load(json.dumps({
        "dimensionHeaders": [{"name": k} for k in ("eventName", "ax_surface", "ax_page", "ax_lang", "ax_step")],
        "metricHeaders": [{"name": "eventCount"}],
        "rowCount": 1,
        "rows": [{"dimensionValues": [{"value": v} for v in ("ax_attempt", "site", "home", "en", "copy")],
                  "metricValues": [{"value": "12"}]}],
        "metadata": {"subjectToThresholding": True},
    }))
    expect(field("notice")).to_contain_text("Google 可能已隱藏")
    expect(field("problems")).to_contain_text("嘗試 12 次")
    expect(field("problems")).not_to_contain_text("%")
    load("private,raw\ntext,</script>")
    expect(field("notice")).to_contain_text("無法讀取")
    expect(field("results")).to_be_hidden()
    load(HEADER)
    expect(field("notice")).to_contain_text("目前無法判斷")
    expect(field("results")).to_be_hidden()
    assert not errors, errors


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("browser", choices=("chromium", "webkit", "firefox"))
    args = parser.parse_args()
    with TemporaryDirectory() as folder, sync_playwright() as pw:
        report = Path(folder).resolve() / "report.html"
        report.write_bytes(subprocess.check_output(["node", "experiments/analytics/build.mjs"], cwd=ROOT))
        browser = getattr(pw, args.browser).launch()
        check(browser.new_page(), report.as_uri())
        browser.close()
        print("Offline report passed", args.browser)
