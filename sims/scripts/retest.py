"""Build the offline retest viewer. Keep the first study and its scores intact."""

import base64
from html import escape

from summary import OUT, ROOT, render


def screenshot(name, label):
    path = ROOT / "retest" / name
    data = base64.b64encode(path.read_bytes()).decode()
    return f'<img src="data:image/png;base64,{data}" alt="{escape(label)}">'


def gallery():
    shots = [
        (
            "清單",
            "return.png",
            "從專案捷徑進入後，背景更新會讓目標消失。",
            "等清單更新後，原目標仍在。按 Enter 就能重開。",
        ),
        (
            "額度",
            "plan.png",
            "本機模型顯示美元預算，容易被誤認為收費。",
            "先顯示本機模型和工作量，展開上限才看得到估算方式。",
        ),
        (
            "工單",
            "verified.png",
            "工單已整合，明細仍顯示上個階段。",
            "檢查通過後，明細列出修改過的檔案和驗證結果。",
        ),
    ]
    buttons, figures = [], []
    for topic, file, before, after in shots:
        for key, state, caption in [("before", "前", before), ("after", "後", after)]:
            name = (
                "U041/007.png"
                if key == "before" and topic == "工單"
                else key + "/" + file
            )
            idx = len(buttons)
            checked = " checked" if idx == 1 else ""
            buttons.append(
                f'<input type="radio" name="shot" id="s{idx}"{checked}>'
                f'<label for="s{idx}">{topic} · 修正{state}</label>'
            )
            figures.append(
                f'<figure id="f{idx}">{screenshot(name, topic + "，" + caption)}'
                f"<figcaption>{caption}</figcaption></figure>"
            )
    rules = ",".join(f"#s{i}:checked ~ #f{i}" for i in range(len(figures)))
    return (
        "<style>"
        + rules
        + "{display:block}</style><fieldset><legend>操作畫面</legend>"
        + "".join(buttons + figures)
        + "</fieldset>"
    )


def mobile():
    shots = [
        ("ios-draft.png", "iOS 輸入需求"),
        ("ios-preview.png", "iOS 放大文字預覽"),
        ("android-done.png", "Android 交辦後的工作量"),
        ("android-review.png", "Android 等待確認計畫"),
    ]
    items = [
        f"<div>{screenshot('mobile/' + file, title)}<p>{title}</p></div>"
        for file, title in shots
        if (ROOT / "retest/mobile" / file).is_file()
    ]
    return '<div class="phones">' + "".join(items) + "</div>"


def main():
    note = (ROOT / "report-2026-12-30-2.md").read_text()
    intro, rest = note.split("## ", 1)
    page = """<!doctype html>
<html lang="zh-Hant-TW">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="referrer" content="no-referrer">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'">
<title>Aixlarity　從交辦到驗收</title>
<style>
:root{color-scheme:light dark;--bg:#f4f7f9;--panel:#fff;--ink:#13273b;--sub:#446077;--line:#cedce4;--accent:#006b65}
@media(prefers-color-scheme:dark){:root{--bg:#0b1926;--panel:#112436;--ink:#f1f8ff;--sub:#acc6d9;--line:#30485c;--accent:#61e2d1}}
*{box-sizing:border-box}
body{color:var(--ink);background:var(--bg);font:16px/1.75 -apple-system,BlinkMacSystemFont,"PingFang TC",sans-serif;margin:0}
main{max-width:940px;margin:auto;padding:28px clamp(16px,4vw,52px) 68px}
header{display:flex;justify-content:space-between;align-items:center;color:var(--sub);border-bottom:1px solid var(--line);font-size:14px;padding-bottom:12px}
header b{display:flex;align-items:center;gap:10px;font-size:19px;color:var(--ink)}
i{width:20px;height:20px;display:block;border:3px solid var(--accent);border-radius:50%;position:relative}
i:after{content:"";position:absolute;top:6px;left:-6px;width:26px;border-top:2px solid var(--accent)}
h1{line-height:1.3;font-size:clamp(25px,4vw,36px);margin:32px 0 12px}
h2,legend{font-size:21px;font-weight:650;margin:32px 0 6px}
p{margin:10px 0;max-width:47em}li{margin-bottom:12px}
a{color:var(--accent);text-underline-offset:3px}
blockquote{margin:12px 0;color:var(--sub);font-size:14px}
fieldset{margin:28px 0;padding:0;border:0;min-width:0}
legend{padding:0}
input{height:1px;width:1px;opacity:0;position:absolute}
input:focus-visible + label{outline:3px solid var(--accent);outline-offset:2px}
label{display:inline-block;padding:7px 10px;margin:3px 4px 4px 0;border:1px solid var(--line);border-radius:7px;background:var(--panel);font-size:14px;cursor:pointer}
input:checked + label{color:var(--bg);background:var(--accent);border-color:var(--accent);font-weight:600}
figure,.scroll{background:var(--panel);border:1px solid var(--line);border-radius:12px;overflow:hidden;margin:12px 0}
figure{display:none}
img{display:block;width:100%;height:auto}
figcaption{border-top:1px solid var(--line);padding:12px 16px;color:var(--sub)}
.scroll{overflow-x:auto}
table{min-width:560px;width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums;font-size:15px}
td,th{padding:11px;text-align:left;border-bottom:1px solid var(--line);vertical-align:top}
th{color:var(--sub)}tr:last-child td{border:0}
.phones{display:grid;grid-template-columns:repeat(auto-fit,minmax(210px,1fr));gap:14px;padding-top:14px}
.phones p{margin:6px 0;text-align:center;font-size:14px;color:var(--sub)}
.phones img{object-fit:contain;max-height:530px;border-radius:16px}
code{overflow-wrap:anywhere}pre{overflow:auto;padding:16px;background:var(--panel)}
</style>
<main><header><b><i></i>Aixlarity</b>本機複測　2026.12.30</header>"""
    details = render("## " + rest)
    heading = "<h2>從手機交辦</h2>"
    page += (
        render(intro)
        + gallery()
        + details.replace(heading, heading + mobile())
        + "</main>"
    )
    OUT.mkdir(exist_ok=True, parents=True)
    (OUT / "從交辦到驗收.html").write_text(page)


if __name__ == "__main__":
    main()
