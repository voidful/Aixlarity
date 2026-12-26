# 自願回饋服務 · Private feedback

正式表單在 [aixlarity.com](https://aixlarity.com/feedback/index.html?lang=zh-TW)。本機版仍可完全離線使用。網站載入、預覽、複製、下載都不會送出任何回答。只有在官網預覽實際使用經驗、另行同意並按下送出後，才會呼叫這個獨立的 Worker。手機帳號、連線和訂閱服務使用不同的資料庫與 Worker。

## 驗證與部署

在 `cloud` 目錄執行。不要將這些指令的設定檔換成手機服務的設定檔。

```sh
npm ci --ignore-scripts
node --test feedback/*.test.mjs
node ../docs/build.mjs
python3 -B ../experiments/feedback/test_online.py
```

瀏覽器測試需要 Python Playwright 和 Chrome。它會攔截所有請求，只使用回送位址和暫存的 D1。測試資料不會寫進正式研究資料庫。正式環境更新前，核對 Worker 名稱為 `aixlarity-feedback`，資料庫也為 `aixlarity-feedback`。只在需要更新時執行下方指令。

```sh
./node_modules/.bin/wrangler d1 migrations apply DB --remote -c feedback/wrangler.jsonc
./node_modules/.bin/wrangler deploy -c feedback/wrangler.jsonc
```

請用 [分析工具](../../experiments/feedback/README.md) 的 `--online` 參數讀取有效回覆。只用於已獲同意的產品改善與彙整統計。請勿匯出資料庫、開啟請求紀錄、上傳回覆明細或將未經核對的回覆列成真人結果。若須復原資料庫，請先比對撤回及到期情況，再重新開放分析。

## Handling and retention

- The production page adds one explicit consent step. Only `POST /v1/responses` and `POST /v1/withdrawals` accept data. There is no public read, identity or admin API. Cross-origin requests are restricted to the official site. Origin checks and submission limits reduce accidental sharing and abuse. They do not authenticate participants.
- The Worker rejects demos, simulations, duplicate keys, unsupported fields and inconsistent answers before storage. The app does not log requests or store IP, email, account, project or chat details. Like other web requests, network traffic goes through the hosting provider. Store one normalized answer per random response ID, a one-way proof of a separate private withdrawal code, expiry and a non-reused internal sequence. The daily cap keeps only an aggregate counter.
- Responses expire after 90 days. `current_responses` excludes expired rows on every query. A private [SQLite-backed Durable Object](https://developers.cloudflare.com/durable-objects/platform/pricing/) sets a [cleanup alarm](https://developers.cloudflare.com/durable-objects/api/alarms/) before accepting data. It deletes expired rows, schedules the next cleanup and retries transient failures. It stores only a day boundary and an alarm time. The database uses the free [D1 recovery window](https://developers.cloudflare.com/d1/platform/limits/) of up to seven days. Never restore withdrawn responses to analysis.
- A successful withdrawal physically deletes the matching live row. Published aggregates and copies distributed separately by the participant are outside this service. Anyone with the withdrawal code can delete its response. Never ask someone for this code.
- Keep the public questionnaire, analyzer and Worker on the same schema. Publish the Worker first when adding a release to the accepted builds. Run the isolated tests before deployment. Check CORS and rejection of non-real data against production without sending a fabricated participant response.
