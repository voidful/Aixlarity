"""Build the local study from observed results. No network or external image URLs."""
import base64
import hashlib
import json
from html import escape
from pathlib import Path

from summary import ROOT, OUT, render

STUDY = ROOT / "continuation"
METHODS = ROOT.parent / "experiments/verification/methods.md"
REPORT = ROOT / "report-2027-01-02.md"
OUTPUT = OUT / "Aixlarity-驗證報告.html"

# Each pair is the same situation and dimensions. Keep the functional checks
# apart from usability ratings. A case with six assertions is not six people.
EXAMPLES = [
    ("intent", "先等我確認", "需求已經寫明要等，畫面卻還是準備直接執行。",
     "「先看計畫」已自動勾選。即使用戶端仍要求執行，電腦也會停在計畫。"),
    ("focus", "調整代理數", "分工預覽上的人數無法直接調整，還得往下找。",
     "按人數就移到代理數上限。調整後仍使用原先選的額度來源。"),
    ("expiry", "額度已過期", "有讀值但超過有效時間，畫面和從未取得額度時相同。",
     "畫面區分已過期和未知。舊讀值不會變成可用額度。"),
    ("billing", "辨認金鑰", "切換 API 時看得到金額上限，無法辨別金鑰是工作還是私人用途。",
     "使用者可以自己標記用途。這項標記不代表服務商已確認扣款帳戶。"),
    ("shortcut", "太早按送出", "檢查還沒結束就按快速鍵，回到輸入畫面後看不出是否已送出。",
     "提示需求尚未送出，保留文字與焦點。再送一次，才建立一個目標。"),
    ("result-1180", "追查驗證紀錄", "看得到有幾張工單，但要另外找出這個檔案的驗證紀錄。",
     "從變更內容直接查看這個檔案的紀錄，再查最後修改的工單。"),
]
METRICS = [
    ("consent", "尊重等待指示", "6 種需求，每種核對三個瀏覽器與執行程式"),
    ("routing", "調整分工與額度", "3 種瀏覽器，各核對 13 個操作結果"),
    ("billing", "辨識與更換金鑰", "兩個視窗，核對 11 個狀態"),
    ("verification", "辨認無效的驗收", "14 個模擬規劃結果，包含能正常執行的反例"),
    ("history", "追查檔案修改", "命令列 6 項，畫面 36 項，另驗證原始資料不變"),
]


def snapshot(study=STUDY):
    """The historical report must not silently combine two different runs.

    Compare the five archived results to the receipt. The full output and
    verify.py --audit are still needed to check the remaining artifacts.
    """
    saved = study / "evidence"
    receipt = json.loads((saved / "receipt.json").read_text())
    flows = receipt["flows"]
    paths = {"start", "consent", "quota", "keys", "proof", "history", "compare",
             "handoff", "oversight", "apply", "site", "phone"}
    if (receipt["state"] != "passed" or receipt.get("changed") or flows.keys() != paths
            or any(row["state"] != "passed" or row["exit"] != 0 for row in flows.values())):
        raise ValueError("Incomplete historical verification run")
    if receipt["binary"]["sha256"] != json.loads((saved / "explanations.json").read_text())["sha256"]:
        raise ValueError("The CLI explanations used a different release binary")
    names = {"routing": "quota", "billing": "keys", "verification": "proof"}
    for name, _, _ in METRICS:
        file = study / "after" / f"{name}.json"
        expected = flows[names.get(name, name)]["artifacts"][file.name]
        if hashlib.sha256(file.read_bytes()).hexdigest() != expected:
            raise ValueError(f"Recorded output does not match {file.name}")
    return str(len(flows))


def flags(version, name):
    rows = json.loads((STUDY / version / (name+".json")).read_text())
    if isinstance(rows, list):
        return {(r.get("client"), r.get("id"), r.get("case")): r["ok"] for r in rows}
    if name == "history":
        if rows.pop("controls") != {"journal_unchanged": True, "original_project_unchanged": True}:
            raise ValueError("The report must not modify the journal or project")
    if name == "billing":
        return rows
    return {(k, key): passed for k, row in rows.items() for key, passed in row.items()}


def counts():
    result = []
    for name, label, detail in METRICS:
        before, after = (flags(version, name) for version in ("before", "after"))
        if not before or before.keys() != after.keys() or not all(type(x) is bool for x in [*before.values(), *after.values()]):
            raise ValueError(f"Mismatched result set for {name}")
        n = len(before)
        result.append(f'''<tr>
          <th scope="row">{label}<small>{detail}</small></th>
          <td>{sum(before.values())} / {n}</td><td><strong>{sum(after.values())} / {n}</strong></td>
        </tr>''')
    return "".join(result)


def image(file, alt):
    return (f'<img src="data:image/png;base64,{base64.b64encode(file.read_bytes()).decode()}" '
            f'alt="{escape(alt, quote=True)}" loading="lazy">')


def gallery():
    for i, (key, label, left, right) in enumerate(EXAMPLES):
        other = "touch" if key == "focus" else key
        before = image(STUDY / "before" / (other+".png"), left)
        after = image(STUDY / "after" / (key+".png"), right)
        yield f'''<div class="pair" id="pair-{i}">
          <figure><figcaption><b>修改前</b>{left}</figcaption>
          <button type="button" class="zoom" aria-label="放大{label}修改前的畫面">{before}</button></figure>
          <figure><figcaption><b>修改後</b>{right}</figcaption>
          <button type="button" class="zoom" aria-label="放大{label}修改後的畫面">{after}</button></figure>
        </div>'''


def main():
    methods = METHODS.read_text().split("\n", 1)[1]
    report = REPORT.read_text().split("\n", 1)[1]
    # Keep the complete text below the overview; reading it requires no network.
    template = Path(__file__).with_suffix(".html").read_text()
    content = {
        "ROUTES": snapshot(), "ROWS": counts(), "EXAMPLES": "".join(gallery()),
        "CHOICES": "".join(f'<button type="button" aria-controls="pair-{i}">{label}</button>'
                          for i, (_, label, _, _) in enumerate(EXAMPLES)),
        "IOS": image(STUDY / "after/ios-preview.png", "iOS 離線說明檢查電腦、分工和驗收，還沒送出需求"),
        "PHONE": image(STUDY / "after/android-review.png", "Android 顯示計畫已備妥，提醒回電腦確認"),
        "METHODS": render(methods, base=METHODS.parent), "REPORT": render(report),
        "LOGO": base64.b64encode((ROOT.parent / "docs/assets/aixlarity-icon.svg").read_bytes()).decode(),
    }
    for key, value in content.items():
        token = "<!--" + key + "-->"
        if template.count(token) != 1:
            raise ValueError("Missing template slot: " + key)
        template = template.replace(token, value)
    OUT.mkdir(exist_ok=True, parents=True)
    OUTPUT.write_text(template)
    print(OUTPUT)


if __name__ == "__main__":
    main()
