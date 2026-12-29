# 官網與桌面版的使用障礙和改善需求

這份報表用來決定下一輪要檢查哪個步驟，以及找哪一類使用者了解原因。官網與桌面版各自取得同意，分開統計。每個數字都只涵蓋成功傳送的事件。一次瀏覽、一個同意分享的視窗、一筆需求回覆和一名可核對的試用者各有不同意義。[實際任務比較](../feedback/README.md)另行處理。

## 每週怎麼看

1. 先看**哪一步卡住**。官網在同一次頁面瀏覽中，每種操作只要曾遇到問題就算卡關一次。桌面版則看同意分享後，每種操作的第一次結果。卡關率是卡關次數除以嘗試次數，重試成功率是之後同類操作成功的次數除以卡關次數。沒有下一筆事件時，無法判斷對方是否放棄。
2. 再看**使用者想先改善什麼**。在「依遇到的問題查看需求」選一項，看看回報這個問題的人選了哪些需求。例如，等候中的人可能想知道下一步，也可能只想在需要核准時收到通知。這裡只統計同一筆回覆中按下「確認送出」的兩個選項，不會連結操作紀錄。
3. 最後看**有哪些線索可以驗證**。查看配對說明或開啟 Google Play 只代表有興趣。實際加入封測的人數以 Play 管理中心為準。向商店核對購買結果，向自願參與的人了解實際專案經驗。這三種來源不串接個人資料。

比較改版前後時採用同樣長度的完整日期區間，先分語言和頁面看分母。小樣本以次數為主。篩選條件、未同意的訪客、內容阻擋器、快速離開或切換頁面，都會影響可觀察的結果。沒有資料不代表沒有問題。請勿用 GA4 的使用者數推估 500 人研究的樣本數或滿意度。

## 匯入一份檔案

在專案根目錄執行下列指令，開啟產生的 HTML 檔。檔案可單獨使用，瀏覽器在本機分析資料，沒有網路請求、資料庫或登入程序。

```sh
mkdir -p dist/analytics
node experiments/analytics/build.mjs > dist/analytics/Aixlarity-GA4.html
```

在 GA4 依序選擇「探索」和「任意形式」。選擇七個完整日，關閉巢狀資料列，將下列五個維度拖到「列」。在「值」加入「事件計數」，篩選 `ax_surface` 與規則運算式 `^(site|desktop)$` 相符。保留「未設定」的資料列，因為頁面瀏覽與開啟問卷沒有步驟代碼。確認列數足夠，再匯出 CSV。若觸及顯示上限，請縮短期間或改用彙整 API。

當 CSV 的事件總數與各列加總不符，或沒有總數且已達 500 列時，報表會提醒你重新匯出，暫時只顯示次數。即使沒有警示，也請確認匯出的篩選條件與日期範圍符合需求。

| 列 | 用途 |
| --- | --- |
| 事件名稱 | 區分瀏覽、操作、卡關、重試和主動回覆 |
| `ax_surface` | `site` 代表官網，`desktop` 代表桌面版 |
| `ax_page` | 固定頁面代號，兩種語言共用。桌面版一律為 `workspace` |
| `ax_lang` | `zh_tw` 或 `en`，表示介面語言 |
| `ax_step` | 固定步驟代號。需要同時呈現問題和需求時使用 `need.問題代號.需求代號` |

[任意形式探索](https://support.google.com/analytics/answer/9327972?hl=zh-Hant)的列最多有五個維度。因此確認送出時也會將兩個選項組合成一個步驟代號。想直接看交叉表時，把 `ax_pain` 放到列、`ax_need` 放到欄，在值選事件計數，篩選事件名稱完全符合 `ax_need_submit`。

若已有具備 `analytics.readonly` 權限的短期 OAuth 存取權杖，可透過環境變數 `GA4_ACCESS_TOKEN` 讀取最近七天的彙整資料。指令參數使用數字資源編號。這項選用功能透過 [Analytics Data API](https://developers.google.com/analytics/devguides/reporting/data/v1/rest/v1beta/properties/runReport) 讀取截至昨天的七個完整日，拒收抽樣、缺列或合併為「其他」的報表。請勿將憑證寫入檔案、指令參數或儲存庫。

```sh
node experiments/analytics/export.mjs "$GA4_PROPERTY_ID" > dist/analytics/week.json
```

## 如何判讀桌面版事件

| 事件 | 何時記錄 |
| --- | --- |
| `ax_desktop_start` | 本機使用者選「只同意這個視窗」並成功連線 |
| `ax_attempt` | 同意後某一類操作首次收到可判斷的回覆 |
| `ax_obstacle` | 第一次回覆是錯誤，或所選資料夾無法當作 Git 專案 |
| `ax_success` | 同類操作第一次成功，包含重試成功 |
| `ax_recovery` | 第一次失敗後，同一視窗的同類操作後來成功 |
| `ax_need_open`、`ax_need_cancel` | 首次開啟或關閉未送出的回覆表單，沒有選項內容 |
| `ax_need_submit` | 使用者按「確認送出」後的兩個選項，每次同意最多一筆 |

報表會逐項核對桌面版的紀錄。第一次就成功的次數加上重試成功的次數，應與成功總次數相同。若有出入，該項暫不顯示比率。請確認匯出時有保留成功事件，並留意重試是否跨過報表日期。若 Google 提示可能隱藏未達門檻的資料，整份報表都只顯示次數。

同類操作可能發生在不同專案。以「查看變更」為例，兩次開啟的可能是不同工單。這些數字無法確認同一個問題是否解決，也無法判斷代理是否完成任務。分析不記錄自動更新、核准或拒絕指令的決定。請參閱[操作分類](../../crates/aixlarity-cli/ui/usage.js)和[固定代號](../../crates/aixlarity-cli/ui/usage-codes.js)。

## 如何判讀官網事件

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
- 部署時使用獨立的 GA4 網站串流，關閉加強型評估，避免自動收集搜尋、表單、網址與連結點選紀錄。將 `ax_surface`、`ax_page`、`ax_lang`、`ax_step`、`ax_pain`、`ax_need` 建為同名的[事件範圍自訂維度](https://support.google.com/analytics/answer/14239696?hl=zh-Hant)。在 `docs/build.mjs` 的 `MEASUREMENT` 設定公開評估 ID，再建置官網。ID 留白時不會收集資料。官網頁框無須使用 Measurement Protocol 金鑰。
- 桌面版僅在本機擁有者的 `aixlarity app` 視窗提供選項。重新載入、關閉視窗、超過 24 小時或無法確認傳送時，都會停止後續分享。瀏覽器版、訪客、遠端分享、Codespaces 和手機 App 不會啟用這項桌面分析。
- [桌面版轉送服務](../../cloud/desktop-usage/README.md)獨立部署。專用 Measurement Protocol 金鑰只放在 Cloudflare 加密 Secret。連線時 Cloudflare 會處理網路資訊。Worker 以固定欄位重建事件，不複製來自桌面程式的網址或連線標頭。

## 驗證

```sh
node docs/build.mjs
node docs/validate.mjs
node --test experiments/analytics/*.test.mjs
node experiments/locale/taiwan.mjs
(cd cloud && npm run check && npm test)
(cd crates/aixlarity-cli/ui && npm test)
cargo test -p aixlarity usage
```

[桌面操作模擬](../desktop/README.md)與下列官網測試都使用 `experiments/try` 的 Python Playwright 環境。三種引擎均在全新的測試環境中執行，所有網站、頁框和標籤請求都在本機攔截。若要另外檢查 Google 標籤實際產生的請求，可將使用測試 ID `G-TESTONLY00` 的公開標籤檔存放在儲存庫外，傳入 `--tag-script`。這項測試無法證明正式 GA4 資源已收到事件。

```sh
python3 -B experiments/analytics/test_site.py chromium
python3 -B experiments/analytics/test_site.py webkit
python3 -B experiments/analytics/test_site.py firefox
```

離線報表測試會重新產生單一 HTML 檔，匯入模擬的雙語資料，確認切換介面與篩選問題時不會混用資料。測試也會檢查缺列警示、小螢幕版面，以及有無對外連線。

```sh
python3 -B experiments/analytics/test_dashboard.py chromium
python3 -B experiments/analytics/test_dashboard.py webkit
python3 -B experiments/analytics/test_dashboard.py firefox
```
