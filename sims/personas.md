# Aixlarity 模擬操作角色

這些是為了重測而設計的情境。任務來自多代理協作的使用需求。裝置、背景和放棄條件是測試假設。台灣商店留言只用來找常見問題，[分類統計](review_counts.json)保留來源、時間和關鍵字。沒有將留言作者對應到下列角色。

## 重測方式

只給操作的人看自己這一列的目標、語言和限制。英文情境請用英文交付。請他從第一個畫面開始，依平常的方式操作，留意看見的資訊、實際動作，以及預期和結果不同的地方。看不懂就說明卡在哪裡，同一步失敗兩次可放棄。無須猜按鈕名稱。不要提供程式碼、解法、分數或完成條件。使用測試資料，不連接正式模型或付款。

以下是依操作紀錄整理的重測提示。原始操作保留在 `shots/r1/人物編號/actions.jsonl` 和 `shots/r2/人物編號/actions.jsonl`。第二輪另有帶時間的 `events.jsonl`。每一列均為獨立操作。原始四項偏好、外觀、熟悉程度和文字種類以 [panel.json](panel.json) 為準。

| 輪次與角色 | 畫面與操作限制 | 交辦目標 |
|---|---|---|
| 1 · U050 | 320 × 540，放大文字 | Read the plan before anyone starts editing. |
| 1 · U034 | 1280 × 800 | 想用 API，但要先弄清楚可能花多少錢、由誰付費。 |
| 1 · U023 | 960 × 600，只用鍵盤 | Have Claude and Codex work together. Codex must review. |
| 1 · U072 | 393 × 852，只用鍵盤 | 輸入多段需求，先看計畫再決定是否開工。 |
| 1 · U089 | 1512 × 920 | Start work using an existing client, without API charges. |
| 1 · U080 | 1280 × 800，只用鍵盤 | 先寫需求再開啟專案，內容要保留，暫時不要送出。 |
| 1 · U065 | 393 × 852 | Draft a request before picking a project. Check that nothing was lost. |
| 1 · U121 | 768 × 820，放大文字 | 處理未登入狀態，能使用後繼續剛才的工作。 |
| 1 · U086 | 1512 × 920 | Limit the work to US$1.25 and two concurrent agents. |
| 1 · U020 | 1512 × 920 | 一個工具已經用完額度，請用其他可用工具繼續。 |
| 2 · U052 | 1280 × 800，只用鍵盤 | Use a fixed limit of US$1.25 and at most two agents. |
| 2 · U135 | 320 × 540 | 帶著剛輸入的內容切換到最近專案，確認文字完整。 |
| 2 · U132 | 1280 × 800 | Switch to API billing and check the estimate before submitting. |
| 2 · U079 | 1512 × 920，放大文字 | 讓 Claude 和 Codex 合作，由 Codex 審查這次的工作。 |
| 2 · U195 | 1512 × 920，放大文字 | 工具恢復後，用剛才寫好的需求繼續。 |
| 2 · U062 | 1512 × 920，只用鍵盤 | Set the budget and concurrency limits, then return to the draft. |

## 固定腳本

[設定](panel.config.json)和[評分規則](rubric.json)在重測前鎖定。桌面與瀏覽器測試使用相同的 8 類任務，操作由腳本執行。腳本知道控制項的位置，無法測量第一次看到畫面的人能不能找到它，也沒有模擬熟悉程度對操作的影響。換螢幕、換明暗模式沿用同一批人。另兩批用新的亂數種子產生，人物編號只在各自的檔案內有意義。

手機使用同一組編號、語言、外觀、文字和大字設定，另行分配 10 種手機任務與 5 個畫面尺寸。[手機測試](../mobile/integration/composer_panel_test.dart)每個情境都重新建立測試環境。手機與桌面的分數不可合併。
