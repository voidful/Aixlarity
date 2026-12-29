# 官網使用障礙與改善需求

這份報表用來決定下一輪要檢查哪個步驟，以及找哪一類使用者了解原因。分析對象是同意分享且瀏覽器成功傳送事件的官網訪客。一次瀏覽、一筆需求回覆和一名可核對的試用者是三種不同的計數單位。[實際任務比較](../feedback/README.md)另行處理。

## 每週怎麼看

1. 先看**哪一步卡住**。對每種操作，第一次出現可判斷的結果就計一次嘗試。卡關率是曾遇到問題的瀏覽次數除以嘗試次數。重試成功率是同頁遇到問題後又成功的次數除以卡關次數。沒有下一筆事件時，無法判斷對方是否放棄。
2. 再看**使用者想先改善什麼**。只統計按下「確認送出」的兩個選項。用組合表確認同一份回覆提到的問題和需求。例如，卡在等待階段的人可能想知道下一步，也可能只想在需要核准時收到通知。先分開看再決定改哪一項。
3. 最後看**有哪些線索可以驗證**。查看配對說明或開啟 Google Play 只代表有興趣。實際加入封測的人數以 Play 管理中心為準。向商店核對購買結果，向自願參與的人了解實際專案經驗。這三種來源不串接個人資料。

比較改版前後時採用同樣長度的完整日期區間，先分語言和頁面看分母。小樣本以次數為主。篩選條件、未同意的訪客、內容阻擋器、快速離開或切換頁面，都會影響可觀察的結果。沒有資料不代表沒有問題。請勿用 GA4 的使用者數推估 500 人研究的樣本數或滿意度。

## 匯入一份檔案

在專案根目錄執行下列指令，開啟產生的 HTML 檔。檔案可單獨使用，瀏覽器在本機分析資料，沒有網路請求、資料庫或登入程序。

```sh
mkdir -p dist/analytics
node experiments/analytics/build.mjs > dist/analytics/Aixlarity-GA4.html
```

在 GA4 依序選擇「探索」和「任意形式」。選擇七個完整日，關閉巢狀資料列，將下列五個維度拖到「列」。在「值」加入「事件計數」，篩選 `ax_surface` 完全符合 `site`。保留「未設定」的資料列，因為頁面瀏覽與開啟問卷沒有步驟代碼。確認列數足夠，再匯出 CSV。若觸及顯示上限，請縮短期間或改用彙整 API。

| 列 | 用途 |
| --- | --- |
| 事件名稱 | 區分瀏覽、操作、卡關、重試和主動回覆 |
| `ax_surface` | `site` 代表官網 |
| `ax_page` | 固定頁面代號，兩種語言共用 |
| `ax_lang` | `zh_tw` 或 `en`，表示頁面語言 |
| `ax_step` | 固定步驟代號。需要同時呈現問題和需求時使用 `need.問題代號.需求代號` |

[任意形式探索](https://support.google.com/analytics/answer/9327972?hl=zh-Hant)的列最多有五個維度。因此確認送出時也會將兩個選項組合成一個步驟代號。想直接看交叉表時，把 `ax_pain` 放到列、`ax_need` 放到欄，在值選事件計數，篩選事件名稱完全符合 `ax_need_submit`。

若已有具備 `analytics.readonly` 權限的短期 OAuth 存取權杖，可透過環境變數 `GA4_ACCESS_TOKEN` 讀取最近七天的彙整資料。指令參數使用數字資源編號。這項選用功能透過 [Analytics Data API](https://developers.google.com/analytics/devguides/reporting/data/v1/rest/v1beta/properties/runReport) 讀取截至昨天的七個完整日，拒收抽樣、缺列或合併為「其他」的報表。請勿將憑證寫入檔案、指令參數或儲存庫。

```sh
node experiments/analytics/export.mjs "$GA4_PROPERTY_ID" > dist/analytics/week.json
```

## 如何判讀事件

| 事件 | 條件與限制 |
| --- | --- |
| `page_view` | 同意後瀏覽公開頁面。頁名與網址由允許的代號重建 |
| `ax_attempt` | `search` 搜尋、`copy` 複製安裝指令、`repo` 送出儲存庫名稱 |
| `ax_obstacle` | `search_miss` 搜尋無結果後按 Enter 或離開搜尋框、`copy_manual` 需要手動複製、`repo_invalid` 格式不符 |
| `ax_recovery` | 同一次瀏覽先卡關，之後選到章節、自動複製成功或送出格式正確的名稱。儲存庫名稱通過格式檢查仍可能無法開啟 |
| `ax_search` | 在已篩選的章節中選擇一項。搜尋字詞留在瀏覽器 |
| `ax_interest` | 開啟說明或切換畫面示範。跨頁說明抵達時才記錄，同頁重複選擇只計一次 |
| `ax_try` | 點選練習連結。練習頁不載入 GA4 |
| `ax_install` | 點選下載、查看版本、複製指令成功或送出格式正確的儲存庫名稱，無法判斷安裝結果 |
| `ax_android_link` | 開啟測試群組、Play 測試頁或商店連結 |
| `ax_need_open`、`ax_need_cancel` | 問卷開啟或按取消，沒有選項內容。取消後仍可再打開 |
| `ax_need_submit` | 確認送出兩個有效選項，同一頁最多一次。可分別選擇「目前都很順利」和「目前沒有想改善的項目」 |

## 部署與隱私界線

- `docs/usage.mjs` 定義可用的頁面、事件和選項。`docs/usage-site.mjs` 等到官網訪客明確同意才載入獨立的 `usage.aixlarity.com` 頁框。不同意和開啟瀏覽器隱私訊號時都不載入。頁框只接受官網父頁傳來的專用訊息通道。直接造訪頁框不會載入 Google 標籤。
- `cloud/usage` 僅提供靜態檔案，沒有手機與回饋服務的儲存空間、憑證或權限。初始化時拒絕廣告相關用途，Google 標籤僅可使用分析子網域的工作階段 Cookie。頁面不傳送來源網址、搜尋字詞、儲存庫、提示詞、帳號、原始網址參數或自由輸入內容。Google 可取得一般網路連線和瀏覽器資訊。
- 測試與正式環境分開。只有 `https://aixlarity.com` 的頂層公開頁面會啟用設定。`/try/`、`/en/try/` 和 `/feedback/` 維持獨立。關閉時停止後續分析，清除分頁代碼，並通知同來源的其他分頁。已送出的統計資料無法逐筆撤回。
- 部署時使用獨立的 GA4 網站串流，關閉加強型評估，避免自動收集搜尋、表單、網址與連結點選紀錄。將 `ax_surface`、`ax_page`、`ax_lang`、`ax_step`、`ax_pain`、`ax_need` 建為同名的[事件範圍自訂維度](https://support.google.com/analytics/answer/14239696?hl=zh-Hant)。在 `docs/build.mjs` 的 `MEASUREMENT` 設定公開評估 ID，再建置官網。ID 留白時不會收集資料。無須建立 Measurement Protocol 金鑰。

## 驗證

```sh
node docs/build.mjs
node docs/validate.mjs
node --test experiments/analytics/*.test.mjs
node experiments/locale/taiwan.mjs
(cd cloud && ./node_modules/.bin/wrangler deploy --dry-run -c usage/wrangler.jsonc)
```

使用與 `experiments/try` 相同的 Python Playwright 環境。三種引擎均在全新的測試環境中執行，所有網站、頁框和標籤請求都在本機攔截。若要另外檢查 Google 標籤實際產生的請求，可將使用測試 ID `G-TESTONLY00` 的公開標籤檔存放在儲存庫外，傳入 `--tag-script`。這項測試無法證明正式 GA4 資源已收到事件。

```sh
python3 -B experiments/analytics/test_site.py chromium
python3 -B experiments/analytics/test_site.py webkit
python3 -B experiments/analytics/test_site.py firefox
```
