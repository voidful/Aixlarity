# 驗證官網的互動練習

官網重播的是本機執行結果。六個情境各有繁體中文與英文版。每個版本都實際跑過四種操作順序，分別是先允許、先拒絕、先重試再允許、先重試再拒絕。前兩種都在回答權限問題後重試。每條路徑記錄開始時及兩次操作後的任務狀態，共 48 條路徑、144 次狀態快照。

## 重現結果

在專案根目錄執行下列指令。需要 Node.js、Python 3.9 以上版本、Git、grep、Aixlarity 支援的檢查沙箱，以及已打包的 0.26.2 執行檔。Python 只用標準函式庫。預設使用 `dist/app-v0.26.2/Aixlarity.app/Contents/Helpers/aixlarity`。其他安裝位置可加上 `--binary /path/to/aixlarity`，請指定可信任的執行檔。

```sh
node experiments/try/scenarios.mjs | python3 experiments/try/verify.py --check
```

`--check` 會重跑全部路徑並比對 `runs.json`，不寫入結果。修改練習後，移除 `--check` 重新產生紀錄。所有檢查通過後才會一次換掉舊檔。接著重建官網並驗證下載檔與重播內容一致。

```sh
node experiments/try/scenarios.mjs | python3 experiments/try/verify.py
node docs/build.mjs
node docs/validate.mjs
```

## 查核範圍

- 驗證器先檢查整批輸入。只接受指定的五項任務、相依關係、`fake` 執行器、各自的文字檔，以及符合格式的指令。其他執行器、額外欄位、跨目錄寫入、任意 shell 指令與關閉沙箱的設定都會被拒絕。
- 每條路徑使用獨立的暫存家目錄和 Git 專案，只信任當次的測試專案。執行環境不沿用帳號、金鑰或 Git 個人設定。驗證器只會在暫存專案嘗試套用過期的成果，不會推送專案。
- `goal run` 必須同時出現一項等待授權的任務，以及一項因第一版內容錯誤而未通過檢查的任務。`tries` 設為 1，手動執行 `goal retry check` 後才會用 `[again]` 寫入修正版。每次決策後都執行 `goal resume`。
- 每個時間點會核對事件紀錄、CLI 顯示的待處理事項、整合分支的檔案與完整內容，以及原始專案的 HEAD、索引與工作目錄。拒絕和允許都必須對應到同一個待答請求，後續任務必須等相依任務整合後才能開始。
- 每個時間點也會執行 `goal waits --json`。針對每個來源，再加上 `--source TASK_ID` 比對直接等待、間接等待與同時等多個來源的任務。剛開始有兩項任務在等，其中一項同時等兩個來源。若先重試失敗的檢查，兩項任務仍在等，來源則只剩一個。
- 每項範例任務只會新增一個檔案。驗證器會用 `goal diff --json` 核對完整成果，再用 `--since` 逐一比對所有先前版本的檔名與內容。與目前版本比較時，差異應為空。每個先前版本也都用 `goal accept --partial --revision` 試一次，共 144 次，必須因版本已變更而停止。事後檢查事件序號、待處理事項與原始專案都沒變。
- 每個時間點也用 `goal explain --require-checks --json` 核對任務狀態、檔案與單獨檢查，並逐筆比對整合順序和事件紀錄裡的檢查結果。前兩個時間點的結束碼必須是 3，最後一次是 0。`teamReport` 只收錄整合順序和整合時重跑檢查的範例任務 ID。官網建置時會檢查後續選擇不影響先前的畫面。
- `runs.json` 另含版本、情境代號、語言、目標 JSON 的 SHA-256、操作順序、各任務的狀態、變更檔案數、等待路徑，以及下方回顧所用的步驟和統計數字。`resultCounts` 每列先記錄全部檔案數，再依序列出相較於各先前版本新增的檔案數，不含 Git 版本識別碼。`waits` 只記錄範例裡的任務 ID，從來源查到等待中的任務和下一項要等的任務。雜湊輸入為 `JSON.stringify(goal)` 的 UTF-8 位元組，不含結尾換行。官網建置時會核對每份下載檔的目標內容。

在[茶飲訂單](https://aixlarity.com/try/#shop)展開「協作說明」。先重試，小計是第 2 項整合的任務，整合檢查可沿用通過的結果。先處理授權，小計則是第 4 項。這時專案多了兩項任務的變更，需要重跑小計的檢查。這次測試的 24 條先重試路徑各重跑一項整合檢查，另外 24 條各重跑兩項。實際專案是否能沿用檢查結果，取決於檔案內容與檢查指令。

[跨專案回顧](https://aixlarity.com/try/#catch-up)挑選三個不同時點，中英文各驗證一次。網路商店先允許再重試，五項任務都已整合，尚未套用。公車提醒只重試驗收失敗的任務，另一項還在等核准。離線筆記已拒絕一次權限請求，驗收失敗的任務仍待重試。

`verify.py` 在各自的暫存專案執行 `goal list --unread` 和 `goal recap`，逐項核對回顧裡的失敗、授權請求及整合紀錄，再用 `--through` 指定畫面所見的最後一筆紀錄，執行 `--mark-read`。已讀後，清單應移除該目標，事件序號、任務統計、待處理事項與套用狀態都必須維持原樣。網頁只載入這些範例的統計數字與既有快照，重新整理即可清除已讀標記。

這是腳本代理的離線測試。Git 整合與 `grep -Fx` 驗收會實際執行。權限卡上的 `wc -l` 只供演練，兩種回答都會留下紀錄並繼續工作，兩者都不會真的執行該指令。測試無法評估付費模型、訂閱扣款或真人滿意度。

## Reproducing the website exercises

Run the first command above from the repository root to verify the checked-in data. Use a trusted packaged 0.26.2 CLI, Node.js, Python 3.9 or newer, Git, grep and a supported check sandbox. Pass `--binary /path/to/aixlarity` to select a different installation. The second command block regenerates the data and rebuilds the site.

Each of 12 bilingual fixtures has four independent runs. Answer the permission question before or after retrying the failed check, choosing either allow or deny. At all three checkpoints the verifier compares the event history, the CLI view, the integrated files and the unchanged original Git project. The versioned report contains the fixture digest, public identifiers, decisions, ticket states, changed file counts, wait paths and the selected recap counters.

Each sample ticket adds one file. The verifier checks paths and contents with `goal diff --json`, then uses `--since` for every earlier revision and for the current one, which must produce an empty diff. Each `resultCounts` row contains the total followed by counts since each earlier step. Git revisions stay local. All 144 attempts to apply earlier versions with `goal accept --partial --revision` must fail due to the changed result. The verifier checks the event sequence, pending decisions and original project again. It never pushes.

At each checkpoint, the verifier also runs `goal waits --json` and queries each source with `--source TICKET_ID`. It checks direct and shared counts against the event history. The public `waits` map contains only the sample ticket IDs, keyed by source and then by waiting ticket. Each value is the next ID toward the source.

The verifier compares all 144 `goal explain --require-checks --json` reports against the journal. The first two checkpoints on each path must exit with code 3 and the last with 0. The public `teamReport` stores only integration order and the IDs of tickets whose checks ran again on integration. Open Team report in the [tea order](https://aixlarity.com/en/try/#shop). Retrying first puts the subtotal second and reuses the passing check. Answering the request first puts it fourth, after the files have changed. Each of the 24 retry-first paths reran one integration check. Each of the other 24 reran two. Reuse depends on the files and command in the actual project.

[Catch up across projects](https://aixlarity.com/en/try/#catch-up) uses three checkpoints in each language. The shop integrated all five tickets without applying them. Bus alerts passed the retry with permission still pending. Offline notes denied the request and still needs a retry. The verifier checks `goal list --unread` and `goal recap` against individual tickets. Marking each recap as read through its last recorded event must clear that inbox entry while preserving the sequence number, goal state, ticket counts, pending decisions and acceptance state.

The built-in fake agent records both permission decisions. It never runs the optional line count. Git and the full-line grep checks run locally. The exercise measures the workflow with scripted inputs and cannot establish real model quality, subscription costs or user satisfaction.

## 免安裝試算 · Allocation exercise

[結帳範例](https://aixlarity.com/try/#allocation)採用同一份五項任務的草稿。規劃內容由測試程式提供，指定收據交給 Codex，四組額度都交由正式排程器試算。網頁只讀取事先產生的結果，切換選項不會送出資料或啟動任何代理。這項測試無法推論方案餘額、實際扣款、模型品質或真人偏好。

```sh
cargo test --locked --example quota_lesson
python3 -B experiments/try/test_browser.py --allocation-only
```

要更新資料，執行 `cargo run --locked --quiet --example quota_lesson > experiments/try/quotas.json` 後，核對四組派工與解說，再執行 `node docs/build.mjs` 和 `node docs/validate.mjs`。

The [checkout example](https://aixlarity.com/en/try/#allocation) uses a scripted plan of five tickets. One manual edit pins receipts to Codex. The production scheduler computes four allocations. The commands above compare those results with the recorded data and test the browser experience. No agents, model services or study participants are involved.

## 瀏覽器與桌面版操作 · Browser and desktop checks

需要 Python Playwright 和 Chromium 或 Google Chrome。先用 `node docs/build.mjs` 建置網頁，再執行下列指令。`test_desktop.py` 使用上面的桌面版執行檔，可加上 `--binary` 指定位置。

```sh
python3 -B experiments/try/test_browser.py
python3 -B experiments/try/test_recaps.py
python3 -B experiments/try/test_desktop.py
python3 -B experiments/try/test_guides.py
```

- `test_browser.py` 在本機提供靜態網頁。中英文各以窄螢幕觸控模擬與桌面鍵盤完成 12 條路徑，逐一核對「新增變更」和「全部變更」的檔名、內容與任務。也會測試淺色和深色畫面的文字對比、回到上一步、切換專案、草稿、重新載入、複製失敗、檔案下載與網路請求。切換情境會分別保留進度和草稿。網址只記錄情境，重開頁面會從頭開始。加上 `--base https://aixlarity.com` 可驗證正式站。
- 改寫自己的目標後，`test_browser.py` 會下載空白的離線試用紀錄表，逐位元組比對官網檔案，核對招募連結會另開分頁，並確認草稿沒有出現在網址、儲存空間或網路請求中。練習資料不會帶入實際試用回覆。
- `test_recaps.py` 測試中英文各三種寬度。用觸控模擬或鍵盤篩選目標、標示為已讀、找回待核准與驗收失敗的任務，並確認原本的草稿及操作紀錄不受影響。
- `test_desktop.py` 從 12 個新資料夾開始，在桌面版服務的頁面建立 Git 儲存庫，明確信任當次測試資料夾，貼上各語言版本的範例 JSON，再由「協作」檢視確認每次決策後的整合進度。測試停在等待套用的畫面。操作介面使用 Chrome，沒有走 macOS 原生的資料夾選取視窗。
- `test_guides.py` 依網站地圖逐頁測試 10 種寬度，檢查「回到頂端」是否遮住內文。在招募頁按下按鈕後，會確認鍵盤焦點回到文章。中英文招募頁各下載 4 次邀請單，逐一比對 PDF，並測試手動複製和切換語言。測試不會改寫剪貼簿或送出回饋。
- 網站測試 `test_browser.py`、`test_recaps.py` 和 `test_guides.py` 也可加上 `--browser firefox` 或 `--browser webkit`。請先安裝對應的 Playwright 瀏覽器。Firefox 用窄視窗模擬觸控操作。macOS 的 WebKit 用 Option + Tab 選取連結。要回到上一個控制項，可搭配 Shift 鍵反向移動。
- 以上測試都不會把草稿交給模型。自訂草稿是要貼到「這次想完成什麼？」的一般文字，與可以直接執行的模擬任務 JSON 分開。這些練習和測試都不列入真人滿意度統計。

Build the site first. The commands above need Python Playwright and Chromium or Google Chrome. The browser test checks touch emulation and desktop keyboard navigation, including scope changes, file contents, light and dark text contrast, going back a step, switching projects, downloads, private drafts and the clipboard fallback. Pass `--base https://aixlarity.com` to check the public site. The desktop test imports each of the 12 exercise files in a fresh folder through the helper’s web interface. It uses Git and the fake executor, checks progress after each decision and stops before applying changes. It does not exercise the native Mac folder picker. A customized draft is plain text for the planner and stays separate from the executable practice files. Neither test sends a draft to a model or counts towards user ratings.

With a private draft present, `test_browser.py` also compares the downloaded blank worksheet byte for byte with the site build. It checks that the invitation opens separately and keeps the draft out of storage, links and network requests.

`test_guides.py` checks every page in the sitemap at ten widths, then verifies focus, PDF downloads, language links and both clipboard outcomes on the invitation pages. It never sends feedback or writes to the system clipboard. `test_recaps.py` replays the three goals in both languages at three widths. It checks keyboard and touch input, open decisions after marking items as read, and draft isolation. All three website tests accept `--browser firefox` and `--browser webkit` with the corresponding Playwright browser installed. Firefox uses a narrow touch viewport. On macOS, WebKit uses Option-Tab to include links. These checks do not cover physical phones.
