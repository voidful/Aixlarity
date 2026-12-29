# 桌面版使用分析

這個 Worker 只負責將桌面版的固定分類傳給 GA4。它和網站的分析頁框、手機連線、試用回饋各自獨立。用戶端須先取得使用者明確同意。瀏覽器不能直接呼叫，桌面程式不持有金鑰。公開端點無法證明送出者身分，因此次數只能當作改善產品的線索。

- 只收 `POST /v1/events`，要求 HTTPS、`application/json`、最多 512 位元組、固定格式及同意版本。使用者輸入、指令、檔案路徑、錯誤訊息、金額和目標內容都沒有對應欄位。
- 依據[允許的分類](../../crates/aixlarity-cli/ui/usage-codes.js)組成新事件。桌面程式每次同意時建立新的隨機代碼，和官網的分頁代碼分開。只統計使用次數，不估算操作時間。未啟用廣告用途。
- Cloudflare 會處理連線。Worker 不使用資料庫，不開啟請求記錄，不複製傳入的標頭。流量限制依服務據點共用，未使用 IP 位址或帳號作為計數依據。
- 請求未通過檢查、超過流量限制、缺少金鑰或傳送失敗時，不重送，也不回傳上游錯誤。HTTP 204 只代表上游已接收請求。事件是否顯示仍須核對 GA4 報表。

在 `cloud/` 執行以下離線檢查。

```sh
node --test desktop-usage/worker.test.mjs
./node_modules/.bin/wrangler deploy --dry-run -c desktop-usage/wrangler.jsonc
```

自行部署前，請設定自己的網域、Worker 名稱、流量限制編號和公開串流 ID，依照[使用分析說明](../../experiments/analytics/README.md)建立維度。在 GA4 的網站串流建立專用 Measurement Protocol 金鑰，透過 `wrangler secret put GA_API_SECRET -c desktop-usage/wrangler.jsonc` 的隱藏輸入設定。請勿把金鑰寫入設定檔、程式、網址紀錄或測試。用 [Google 驗證端點](https://developers.google.com/analytics/devguides/collection/protocol/ga4/validating-events)檢查事件格式，避免模擬填答進入正式報表。
