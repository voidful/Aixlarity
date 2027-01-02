# Aixlarity 手機連線服務 · Mobile relay

[手機操作與建置 · App guide](../mobile/README.md) · [訂閱與成本 · Plans and costs](BUSINESS.md) · [連線服務 · Service](https://mobile.aixlarity.com/)

手機透過 Cloudflare Worker 與 D1 連到 macOS 或 Linux 電腦上的前景程式。只有主動配對才會分享進度。桌面介面仍在本機，連線服務無法代為執行任意指令。電腦端請使用 CLI 0.7.0 以上，自行架設時請先更新 Worker，舊版無法接收派工統計。

A Cloudflare Worker and D1 database connect a [Flutter client](../mobile) to the Rust [foreground bridge](../crates/aixlarity-cli/src/mobile.rs) on macOS or Linux. The regular desktop UI remains local. This is a separate, opt-in relay with no general-purpose command endpoint. Use CLI 0.7.0 or later. For self-hosted installations update the Worker first. Older Workers reject the new counters.

## 本機測試 · Local checks

準備 Node 22.22 以上、npm、OpenSSL、Python 3、Git 與 Rust 工具鏈。本機測試使用 SQLite、本機 D1、模擬帳號與商店回應，無須模型金鑰或商店憑證。

Use Node 22.22 or newer with npm, OpenSSL, Python 3, Git and the Rust toolchain. After dependency installation the test suite uses in-memory SQLite, local D1, synthetic accounts and store responses. No AI keys or store credentials are needed.

`npm test` 會以 Miniflare 啟動實際的 workerd，檢查 Apple 驗單與排程續驗。測試攔截所有商店請求，僅在記憶體中的測試版本使用臨時根憑證指紋。若只要離線執行這項檢查，在 `cloud` 目錄執行 `node --experimental-strip-types --test --test-name-pattern workerd tests/billing.test.ts`。

The workerd test runs under Miniflare as part of `npm test`. It intercepts store requests and pins an ephemeral test root only in its in-memory bundle. It covers Apple verification and scheduled rechecks, including certificate chains, signatures, account binding and rejection of redirects. Run the command above from `cloud` to repeat it offline. A passing test verifies runtime compatibility with the fixture. Live store access requires separate testing.

```sh
cargo build --locked -p aixlarity
cd cloud
npm ci
npm run check
npm test
npm run migrate
npm run dev -- --ip 127.0.0.1 --port 8787
```

讓 Worker 保持執行。在另一個終端機切到專案根目錄，用免費帳號檢查配對、簡要進度、拒絕遠端操作及解除連線。測試只信任自行建立的暫存專案，最後會刪除測試帳號。

From another shell at the repository root, verify pairing, summary-only progress, rejection of remote commands and unlinking on the free plan. The test trusts only its temporary projects and deletes the test account.

```sh
python3 cloud/tests/bridge_smoke.py target/debug/aixlarity http://127.0.0.1:8787
```

以下測試共用同一個本機 Worker，並使用 Flutter App 的連線功能。第一項模擬電腦端，第二項在獨立的家目錄和 Git 專案中啟動本機 CLI。可將 `AIXLARITY_TEST_BINARY` 設成要驗證的執行檔絕對路徑。

With the same local Worker running, exercise the real Flutter session and HTTP client against it. The first test uses a simulated desktop and an in-memory credential store.

```sh
cd mobile
flutter pub get
flutter test integration/relay_test.dart
flutter test integration/desktop_test.dart
```

The second test launches a real CLI in an isolated home and Git project with a fake executor. Set `AIXLARITY_TEST_BINARY` to test a packaged CLI.

在專案根目錄執行 `cargo build -p aixlarity` 和 `(cd cloud && node tests/mobile.mjs)`，測試免費版及 Pro 的配對與操作。測試會選擇可用的本機連接埠，攔下 Worker 的對外連線，僅在暫存 D1 建立測試用訂閱。無須商店或模型金鑰。

Run `cargo build -p aixlarity` and `(cd cloud && node tests/mobile.mjs)` from the root. The suite binds a random loopback port, intercepts outbound Worker requests and grants a temporary entitlement only in the disposable D1 database. It exercises both plans without store or model credentials.

## 專案交辦限本機測試 · Local project preview

[本機測試步驟](../experiments/mobile/README.md)另用連接埠 61979。正式設定不開啟 `ENABLE_PROJECT_REQUESTS`。`0002_goal_inbox.sql` 為每個連線增加一個交辦欄位組。一般配對無法交辦。Pro 必須重新配對，並在電腦核對完整帳號、專案和工具。配對碼前 10 碼交給服務，句點後的金鑰只留在兩端。6 碼連結代號供辨識裝置，無法用來授權。

手機用 AES-128-GCM 加密需求與「先看計畫」選項，綁定裝置、序號和期限。服務可讀取裝置、時間、密文長度與處理結果。手機端查詢連線時不會收到密文。期限為 30 秒，逾期即停止轉送。電腦回報、到期後再次同步或排程清理時會清除密文。中斷連線不會撤銷已送到電腦的工作。

[Local preview setup](../experiments/mobile/README.md#english) uses port 61979. Keep `ENABLE_PROJECT_REQUESTS` off in the public deployment. `0002_goal_inbox.sql` adds space for one pending request per link. A single-goal link cannot submit requests. A new Pro pairing requires local approval of the account, folder and tools. Only the ten-character pairing prefix goes to the relay. The suffix is the shared secret. A six-character link hint helps distinguish desktops with identical names.

AES-128-GCM protects the request and the review choice, binding the device, sequence and expiry. The relay sees metadata including device, timing, ciphertext size and status. Only the paired bridge receives the sealed payload. Delivery expires after 30 seconds. An acknowledgment, a subsequent sync after expiry or scheduled cleanup clears the stored payload. Unlinking leaves previously started desktop work in place.

## 第 7 版的連線與資料範圍 · What crosses the boundary in build 7

- 復原碼只顯示一次，任何拿到的人都能登入或刪除帳號，請存入密碼管理工具。登入期限為 30 天，配對碼為 10 碼、5 分鐘內限用一次。電腦端核對帳號並確認後才傳送進度。
- 連線採 HTTPS，未提供端對端加密。服務看得到裝置別名、最近一次進度、依階段與派工原因統計的任務數、預算、支出及最近一次指令與結果。專案名稱、程式碼、路徑、提示詞和授權決定留在電腦上。別名請避開機密資料。
- 電腦約每 10 秒更新一次，手機只在前景輪詢。超過 35 秒未更新就會禁止遠端操作。電腦會重新檢查信任狀態、進度序號和權限，觀察到狀態改變才回報成功。逾時或解除連線不會撤銷已交給引擎的要求。緊急停止請在電腦上確認。
- 電腦端 0.9.0 起，請同時更新執行目標與連線用的程式。連線的 `sequence` 表示控制指令適用的範圍。代理在同一輪交件、驗收和整合時，任務統計照常更新，暫停和收尾要求仍有效。電腦接手、下達其他指令或變更預算後，舊要求會失效。引擎讀取指令時會再次核對期限與執行狀態。繼續執行仍須核對完整進度序號。
- 免費版可連結一台電腦，查看連線狀態和一個目標的簡要進度，包括已整合的任務數、任務總數與百分比。Pro 最多可同時連結五台，提供任務狀態、派工與預算，也能要求「暫停」及「做完手邊工作再停」。若要遠端繼續執行，必須事先加上 `--allow-resume`，且目標曾執行、由使用者手動暫停、預算足夠並通過安全檢查。授權與審查留在電腦上。Pro 到期後，免費版會顯示最早連結的一台電腦。其他連線仍可解除，恢復訂閱後就能再次查看。
- 未完成配對的連線在 5 分鐘後失效，離線滿一天的裝置由排程清除。刪除帳號會移除所有登入連線、配對和訂閱權益資料。電腦端工作與商店自動續訂須分別處理。

- A 32-byte random recovery credential is displayed once. Anyone with it can sign in again or delete the account. Save it in a password manager. There is no recovery service for lost codes. The phone stores its 30-day bearer token securely. D1 stores hashes of high-entropy credentials. Optional six-digit email codes are HMAC protected, short-lived and attempt-limited.
- A phone issues a single-use, 10-character code valid for five minutes. Type it at the desktop prompt. The relay receives the device alias and resume preference when linking. No progress is uploaded until the desktop user confirms the full account ID. Every link covers one goal. The token stays in the foreground process. Unpair from the app if the process cannot disconnect cleanly.
- The relay can read the latest status, counts by stage and scheduling reason, spending, budget, optional alias, and latest command and result. Transport uses HTTPS. There is no end-to-end encryption. No terminal, tool calls, project name, goal text, file path, permission decisions or source files travel through this protocol. Avoid confidential aliases.
- About every 10 seconds the desktop reports status. The phone polls only in the foreground. A 35-second freshness window blocks offline control. Each action carries a sequence and a short deadline. A pending command cannot be overwritten. The desktop rechecks trust, version and local state, and deduplicates retries. Acknowledgement requires an observed mode change. The engine inbox is asynchronous. A timeout or unlink cannot cancel a command already delivered to the engine. Confirm urgent stops locally.
- Update both the runner and bridge to 0.9.0 or later. The bridge's `sequence` is a control revision. Counts still advance during turns, checks and merges. A pause or drain stays valid during that progress, but expires on takeover, budget changes or other local decisions. The runner checks the revision and deadline when it reads the inbox. Resume still requires the exact journal sequence. Older runners cannot process the new guarded stop command.
- Free covers one desktop link for one goal. See connectivity and basic progress, including integrated tickets, total tickets and the percentage complete. Verified subscribers may link up to five, see status, dispatch and budgets, and request pause or drain. Resume also requires local `--allow-resume`, an eligible manual pause, prior execution, remaining budget and desktop safety checks. Review and approval remain local. Expiry disables new paid actions and extra pairing. After Pro expires, Free shows the first linked desktop. You can still unlink other computers or restore Pro to see them again.
- Sessions, codes and rate buckets expire. Scheduled cleanup removes unused links after five minutes and disconnected records after a day. Deleting an account removes sessions, links and entitlement records together. The relay cannot cancel store renewal or halt an independent desktop session.

## 自行架設 · Operating a separate deployment

建立專用 D1 資料庫，複製範例為本機設定檔，填入自己的網域和資料庫識別碼。測試環境和正式環境要分開。套用資料庫遷移並部署後，檢查下列頁面與兩家商店的設定端點。電子郵件登入預設關閉，與復原碼帳號分開。請勿提交任何金鑰，也不要記錄請求內容。

1. From this directory, use your Cloudflare login and create a new database with `npx wrangler d1 create YOUR_DATABASE --no-update-config`. Copy `wrangler.jsonc` to the ignored `wrangler.local.jsonc`. Set your unique Worker name, D1 name and ID, and a new custom domain route under your control. Keep the binding named DB. Do not point a development Worker at an existing production database.
2. Apply migrations with `npx wrangler d1 migrations apply DB --remote --config wrangler.local.jsonc`. Deploy with `npx wrangler deploy --config wrangler.local.jsonc`. Check `/health`, `/v1/config`, `/privacy`, `/terms` and `/delete`. Use `--server` on the CLI and `--dart-define=AIXLARITY_API=https://your-relay.example` when building the client. Use only an origin you trust.
3. Keep recovery enabled for existing accounts. Email requires a verified sender, a Workers Email Sending binding named EMAIL, EMAIL_FROM and a secret OTP_SECRET with at least 32 random characters. It is disabled by default. Email identities and recovery identities are separate. Review [sending limits](https://developers.cloudflare.com/email-service/platform/pricing/) first. Do not commit credentials or enable request-body logging.

## 分商店啟用訂閱 · Per-store subscriptions

範例預設關閉兩家商店的訂閱，免費功能照常提供。月繳與年繳均自動續訂。台灣參考價為每月 NT$150、每年 NT$1,290，美國為每月 US$4.99、每年 US$39.99。各地是否開放、幣別與售價以商店顯示為準。訂閱不含 AI 方案或模型額度。

Both stores default to off. Free access remains available. Monthly and yearly plans renew automatically. Example prices are NT$150 per month or NT$1,290 per year in Taiwan and US$4.99 per month or US$39.99 per year in the US. The store determines availability, currency and actual price. Model usage is separate.

| 平台 · Store | 開關 · Set to `"true"` | 驗單設定 · Required credentials | 選用審查帳號 · Optional reviewer |
| --- | --- | --- | --- |
| App Store | `ENABLE_APPLE_BILLING` | `APPLE_ISSUER_ID`, `APPLE_KEY_ID`, `APPLE_PRIVATE_KEY` (P-256) | `APPLE_REVIEW_ACCOUNT_ID` |
| Google Play | `ENABLE_GOOGLE_BILLING` | `GOOGLE_SERVICE_ACCOUNT_EMAIL`, `GOOGLE_PRIVATE_KEY` (RSA ≥ 2048 bits) | `GOOGLE_REVIEW_ACCOUNT_ID` |

兩家共用 `RECEIPT_KEY`，以 32 個隨機位元組編成不含填補字元的 base64url。私鑰格式為 PKCS#8 PEM。請用 Wrangler 的加密機密變數保存憑證與審查帳號。更換 `RECEIPT_KEY` 前須先遷移既有密文，否則續驗會失敗。商品代碼為 `ai.aixlarity.mobile.pro.monthly` 和 `ai.aixlarity.mobile.pro.yearly`，App 識別碼為 `ai.aixlarity.mobile`。

Use Wrangler secret bindings for credentials and reviewer IDs. Private keys must be PKCS#8 PEM. Both platforms need the same stable `RECEIPT_KEY`, 32 random bytes in unpadded base64url. Rotating it without migrating the ciphertext breaks rechecks. The product IDs above belong to the configured app. A separate app needs matching identifiers in both server and client.

| 設定查詢 · GET | `billing` |
| --- | --- |
| `/v1/config` | 舊版一律為 `false` · Always false for older free builds |
| `/v1/config?store=apple` | 僅檢查 Apple 開關、憑證與共用金鑰 · Apple flag and credentials plus receipt key |
| `/v1/config?store=google` | 僅檢查 Google 開關、憑證與共用金鑰 · Google flag and credentials plus receipt key |

舊的 `ENABLE_BILLING` 已停用。每家商店獨立驗單與續驗。設定回傳 `true` 只代表本機憑證格式通過檢查。正式上線前仍要驗證商店權限與真實交易流程。每家可指定一個獨立的 Aixlarity 審查帳號，填入服務產生的完整 UUID。請勿填入信箱、商店帳號或復原碼。移除設定或關閉該商店後，測試交易立即失去權益，正式交易獨立保存。

The legacy `ENABLE_BILLING` switch has no effect. Verification and scheduled refresh run independently per store. Readiness checks local configuration only. Verify live store permissions before launch. Each optional reviewer value must be one dedicated Aixlarity account UUID from the relay. Do not enter email, store credentials or a recovery code here. Removing the ID or switching off its store immediately disables test access. Production purchases have separate keys.

Apple 初次驗單先查正式環境。首次上架前正式 API 可能回傳 HTTP 401，已上架的 App 查無交易時可能回傳 HTTP 404 與錯誤碼 `4040010`。只有指定審查帳號的初次交易查詢遇到這兩種情況之一時，才會改查沙盒一次。正式交易續驗固定使用正式環境。Google Play 只接受指定帳號的測試交易。兩者都必須符合商店回傳的帳號與商品。請在商店審查說明提供專用測試帳號登入方式，並避免放入任何實際專案或私人連線。

Apple checks production first. Only the reviewer’s initial transaction lookup can retry once in the sandbox on HTTP 401 ([production access before release](https://developer.apple.com/forums/thread/806452)) or HTTP 404 with `4040010` ([App Store Server API](https://developer.apple.com/documentation/appstoreserverapi)). Existing production rechecks never switch environments. Play test purchases also require the designated reviewer. Store-reported account and product checks still apply. Provide access to that dedicated account in confidential review notes. Keep personal links and projects out of it. See [Apple sandbox review](https://developer.apple.com/help/app-review/before-submitting-for-review/configure-in-app-purchases/) and [Play subscriptions](https://developers.google.com/android-publisher/api-ref/rest/v3/purchases.subscriptionsv2).

服務加密保存購買識別碼，並記錄購買識別碼雜湊值、商店、商品、狀態與到期時間。有效權益以到期時間或上次驗證後 12 小時較早者為準。排程每 15 分鐘最多續驗 5 筆，未計重試前每 6 小時可驗 120 筆。刪除帳號會移除服務保存的購買資料，無法移轉至新帳號，亦不會取消商店自動續訂。

The relay stores encrypted purchase references, hashed identifiers, store, product, status and expiry. A verification remains valid until expiry or 12 hours, whichever comes first. The schedule checks up to five due records every 15 minutes, or 120 per six hours before retries. Monitor the queue before scaling. Deletion removes relay purchase records. Subscriptions do not transfer to a new account, and deletion does not cancel renewal in the store.

[隱私權 · Privacy](https://mobile.aixlarity.com/privacy) · [使用條款 · Terms](https://mobile.aixlarity.com/terms) · [Apple 標準授權合約 · Standard EULA](https://www.apple.com/legal/internet-services/itunes/dev/stdeula/) · [刪除帳號 · Delete account](https://mobile.aixlarity.com/delete)
