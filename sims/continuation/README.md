# 重現 2027 年 1 月 2 日的操作結果

這份資料保留三種不同的證據。先看[圖文報告](../report-2027-01-02.md)，再依問題選擇要重跑的項目。所有派工與付款案例都使用模擬資料。請使用可信任的專案副本。

| 想確認的事 | 對照資料 | 如何解讀 |
| --- | --- | --- |
| 哪個畫面讓人停下來 | [第 7 輪](round7) | 3 位 AI 模擬使用者自行探索。每次操作對應一張畫面，另存開始與結束事件。兩人的介面語言和預期不同。 |
| 同一個輸入改版後是否能順利操作 | [專項修改前](before)、[專項修改後](after)、[新情境](fresh) | 前後各重播一次，另測快速鍵。各情境用新的瀏覽器環境，送出時攔下要求並核對參數。這些腳本沒有真的請服務商產生計畫。 |
| 程式是否真的停在計畫、有沒有改到原專案 | [操作對照表](../../experiments/verification/README.md)、[本輪紀錄](evidence/receipt.json) | 使用本機執行程式、模擬模型和臨時專案。記錄呼叫、目標狀態、檔案和版本。配對額外使用測試用訂閱及本機中繼服務。 |

## 用測試包核對結果

指令從專案根目錄執行。`target/local-preview` 是這次建置的本機資料夾，不會隨 Git 提交。沒有這個資料夾時，可略過本節，直接重跑對應的操作。

```sh
(cd target/local-preview && shasum -a 256 -c SHA256SUMS)
python3 -B experiments/verification/verify.py --audit target/local-preview/verification
(cd target/local-preview/study && shasum -a 256 -c ../../../sims/continuation/evidence/ui-snapshots.sha256)
```

`--audit` 需要完整的測試輸出，不能只靠複製出來的 `receipt.json`。它核對已登錄的檔案與各操作應產生的結果，不會重跑測試。整個目錄的來源、歷次編輯和發行狀態不在這項核對範圍內。

[檢查摘要](checks.json)分開記錄建置版本、測試項目和重跑結果。從專案根目錄執行 `shasum -a 256 -c sims/continuation/revision.sha256`，可核對[這份清單](revision.sha256)列出的檔案。這份清單鎖定送交發布前的測試快照 `136bf65c`，從 `83394d191014` 開始累積的修改和新增檔案都在這個快照。請切到該提交的獨立工作目錄再核對。沒有列入清單本身、未修改的檔案、已刪除的檔案與 Git 忽略的產物。清單只能比對內容，無法驗證作者或發行狀態。

## 比較新的 200 個情境

這批採用 [Sims](https://github.com/voidful/sims) 的 `09456ff36892` 版本產生名單，使用同一份[配分](fresh/rubric.json)，執行前[鎖定](fresh/rubric.json.lock)。種子為 `20270102`。主測試的 `v025` 對照指 Git 提交 `83394d191014`。本節的 `before` 指這一輪修改前的工作目錄，已包含先前的介面改善。請分開解讀。

需要安裝 Python Playwright 和 Chromium、Firefox、WebKit。重算分數須有相鄰的 `../sims` 專案。以下指令將結果寫到新的暫存目錄。只有這次本機測試包提供 `before` 畫面，`current` 也可改用 `crates/aixlarity-cli/ui` 測下一個版本。

```sh
trial=$(mktemp -d)
panel=sims/continuation/fresh
for version in before current
do
  SIMS_SERIAL=1 python3 -B sims/scripts/run.py --ui "target/local-preview/study/$version" \
    --panel "$panel/panel.json" --product "$version" --output "$trial/$version.jsonl"
done
cat "$trial/before.jsonl" "$trial/current.jsonl" > "$trial/results.jsonl"
python3 -B ../sims/scripts/score.py run "$panel/rubric.json" "$panel/panel.json" \
  "$trial/results.jsonl" --ours current --sensitivity
```

若要核對同樣輸入的另一種走法，另跑 `--reverse-entry`。只有用鍵盤選擇 API 的情境會改變走法。焦點抵達「API 計費」時，按鈕必須仍未選取。要看實際按鍵可加上 `--only U016`，這時只重播一個情境，不會得到整批分數。[兩次按鍵紀錄](evidence/keyboard.txt)

```sh
SIMS_SERIAL=1 python3 -B sims/scripts/run.py --ui target/local-preview/study/current \
  --panel "$panel/panel.json" --product current --reverse-entry --output "$trial/keyboard.jsonl"
python3 -B ../sims/scripts/score.py run "$panel/rubric.json" "$panel/panel.json" \
  "$trial/keyboard.jsonl" --ours current --sensitivity
```

## 重播桌面版與手機版

[原始的 500 個桌面情境](../../experiments/desktop/collaboration-500-recap.json)按專案、工單和語言逐一比對。第一次兩個程序分別執行第 0 至 12 組和第 13 至 24 組，4 次逾時。先[分開重跑](evidence/retried.json)，再用同一份 macOS 測試包依序執行。依序重測通過 499 項，[保留未通過的 1 項](evidence/serial.json)與單獨重跑結果。執行時間受電腦其他工作影響，無法用這份資料推算效能。

```sh
trial=$(mktemp -d)
helper='target/local-preview/Aixlarity Local.app/Contents/Helpers/aixlarity'
python3 -B experiments/desktop/collaboration_500.py --binary "$helper" \
  --output "$trial/collaboration.json" --recap --timings
python3 -B experiments/desktop/result_review.py --binary "$helper" \
  --browser all --all-sizes --large
```

若要單獨重播依序執行時出現的標題問題，請沿用相同的時限。另用 [延遲測試](../../experiments/desktop/slow_import.py)檢查等待時能否重複建立目標。這項測試在程式已經儲存計畫後，暫時攔住回應 6 秒。在同一份表單嘗試重送兩次，再把回應交給畫面。最後比對命令列的目標清單和 Git 狀態。這只檢查同一個視窗裡的表單。

```sh
python3 -B experiments/desktop/collaboration_500.py --binary "$helper" \
  --start 22 --end 23 --cases 9 --output "$trial/one.json" --recap --timings
python3 -B experiments/desktop/collaboration_500.py --binary "$helper" \
  --start 22 --end 23 --output "$trial/group.json" --recap --timings
python3 -B experiments/desktop/slow_import.py --binary "$helper" --output "$trial/slow.json"
```

另外的 [500 個協作說明](evidence/explanations.json)來自獨立的臨時專案。這組比較命令列和畫面是否正確說明各張工單，與桌面操作的 500 個情境無法合併計算。

iOS 和 Android 請依[手機本機測試步驟](../../experiments/mobile/README.md)逐一執行，避免共用連接埠。`AIXLARITY_TEST_PACKAGED=1` 使用現有測試包。保留的手機紀錄只列出模擬模型的呼叫順序及清理狀態。

在有圖形介面和 Xcode 工具的 Mac 上，可另測桌面版的授權視窗。測試使用模擬訊息，只會在測試視窗中確認或取消。

```sh
trial=$(mktemp -d)
xcrun swiftc packaging/macos/PhonePreview.swift experiments/mobile/mac/main.swift -o "$trial/approval"
"$trial/approval"
```

## 重建本機閱讀版

`sims/scripts/continuation.py` 需要 `markdown-it-py`。產出的 HTML 內嵌比較畫面和兩篇說明，原始檔連結指向這份專案。開啟報告不需連線。點選外部原文連結時才會連到該網站。

```sh
python3 -B sims/scripts/continuation.py
python3 -B sims/scripts/report_check.py
python3 -B ../sims/scripts/world.py audit sims/continuation/world.json sims/report-2027-01-02.md --strict
```
