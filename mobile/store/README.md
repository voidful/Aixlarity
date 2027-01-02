# Aixlarity 商店送審資料 · Store review packet

[metadata.json](metadata.json) 是繁體中文（台灣）和美式英文的上架文案與英文審查操作說明。[privacy.json](privacy.json) 是資料流核對清單。公開支援與隱私詢問信箱為 [support@eric-lam.com](mailto:support@eric-lam.com)。商店憑證、審查人員私人聯絡資料與法律聲明另由帳號持有人管理。

The public support and privacy contact is [support@eric-lam.com](mailto:support@eric-lam.com). The packet contains listing copy and an engineering inventory. It contains no credentials or completed legal declarations.

## 1.0.0 第 10 版 · Build 10

派工預覽會顯示多少項任務可開始、多少項仍在等候。配對與遠端操作畫面也統一使用相同的等候提示。

Dispatch preview shows how many tasks are ready and how many are waiting. Pairing and remote controls use consistent Traditional Chinese (Taiwan) wording for pending actions.

## 1.0.0 第 9 版 · Build 9

總覽、派工預覽和離線示範的繁體中文用詞已與桌面版和官網對齊。任務數量以「項」計數，商店說明也採用相同用詞。

Traditional Chinese (Taiwan) wording for task counts and progress matches the desktop app and website in Overview, Dispatch preview, the offline demo and the store listings.

2027 年 1 月 2 日，Apple 收到第 9 版，以及 Aixlarity Pro 的訂閱群組、月繳和年繳方案。當時這四項均進入等候審查。

On January 2, 2027, Apple received build 9, the Pro subscription group and both the monthly and annual subscriptions. All four entered the review queue.

## 1.0.0 第 8 版 · Build 8

首頁可先輸入需求，按「預覽」查看規劃、分工與驗收方式。進度總覽會標示需要回電腦確認的目標。手機商店版透過單一目標連線查看狀態，離線示範使用範例任務。

Draft a request on the home screen and tap **Preview** to see how planning, delegation and review work. Overview highlights goals that need attention on the desktop. Store builds pair to one goal per link. The offline demo uses sample tickets.

最新版的商店說明、審查步驟與 Play 發行說明收錄在 [metadata.json](metadata.json)。以下第 7 版紀錄保留先前送審與測試時間。

Current listing text, review steps and Play release notes are in [metadata.json](metadata.json). The build 7 record below keeps the earlier submission and test dates.

## 1.0.0 第 7 版 · Build 7

免費版可連結一台電腦，查看連線狀態和一個目標的簡要進度，包括已整合的任務數、任務總數與百分比。詳細狀態、預算、派工預覽與所有遠端操作需要 Pro。離線示範可體驗 Pro。Pro 到期後，免費版會顯示最早連結的一台電腦。其他連線仍可解除，恢復訂閱後就能再次查看。

Free covers one desktop link for one goal. See connectivity and basic progress, including integrated tickets, total tickets and the percentage complete. Detailed status, budgets, dispatch and all remote actions require Pro. The offline demo includes Pro features. After Pro expires, Free shows the first linked desktop. You can still unlink other computers or restore Pro to see them again.

### 送審進度 · Review status

2026 年 12 月 29 日上午 11 時 26 分（台灣時間），Apple 已收到 iOS 1.0.0 第 7 版，取代撤回的第 6 版。App、原本的 Pro 群組、月繳與年繳訂閱共四項一起等候審查。Google Play 已收到第 7 版，僅更新 Alpha 封閉測試。這次修正註冊頁誤寫「免費可暫停」的問題，定價與使用權限維持不變。兩家商店的驗單服務都已開啟，尚未以真實交易驗證購買、回復購買項目或續訂。

At 11:26 Taiwan time on December 29, 2026, Apple queued iOS 1.0.0 build 7 in place of the withdrawn build 6 with the original Pro group and both monthly and yearly subscriptions. Google Play received build 7 for closed testing on Alpha only. The signup screen previously listed pause as free. This update corrects the wording and keeps prices and permissions unchanged. Server verification is enabled for both stores. Purchases, restores and renewals with real transactions remain unverified.

兩家商店的月繳與年繳方案都還沒正式開賣。送審前核對安裝檔、公開說明和商店內購商品。App 只顯示商店傳回且週期相符的續訂價格。Apple 的描述與購買頁都應提供[隱私權政策](https://mobile.aixlarity.com/privacy)和 [Apple 標準授權合約](https://www.apple.com/legal/internet-services/itunes/dev/stdeula/)，並依 [Apple 訂閱說明](https://developer.apple.com/app-store/subscriptions/)核對內容。

Neither store has launched paid sales. Both use `ai.aixlarity.mobile.pro.monthly` and `ai.aixlarity.mobile.pro.yearly`. Check that the configured products are monthly and annual auto-renewing subscriptions. The store supplies the localized price. Verify that the purchase sheet, cancellation instructions, privacy policy and terms are reachable on the signed build.

| 版本 · Build | 服務設定 · Config | 預期結果 · Expected |
| --- | --- | --- |
| 先前版本 · Legacy | [GET /v1/config](https://mobile.aixlarity.com/v1/config) | `billing=false`，不顯示購買選項 · no paywall |
| iOS 7 | [GET /v1/config?store=apple](https://mobile.aixlarity.com/v1/config?store=apple) | 只看 Apple 設定 · Apple gate only |
| Android 7 | [GET /v1/config?store=google](https://mobile.aixlarity.com/v1/config?store=google) | 只看 Google Play 設定 · Google Play gate only |

**測試購買**　僅限提供給該商店的專用 Aixlarity 審查帳號。復原碼只填在各商店的私密欄位，請勿填入公開文案。Apple 測試交易與 Google Play 測試交易各自綁定一個不同的帳號。免費自助註冊和離線示範可試用其他功能。請另外建立可刪除的帳號來檢查刪除流程。

**Test purchases** require the dedicated Aixlarity review account assigned to the matching store. Configure the corresponding server-side review UUID privately. Provide the recovery code only in the matching store’s restricted access fields. Use the store’s test purchase environment and verify access on the original account, restore, interrupted delivery and rejection of a second purchase while active. Use a separate disposable account for deletion. Never use a personal payment method.

### Google Play 封閉測試 · Closed testing

[公開招募](https://aixlarity.com/android/) · [English invitation](https://aixlarity.com/en/android/) · [測試者操作指南 · Instructions for testers](closed-test.md)

2026 年 12 月 29 日上午 11 時 35 分（台灣時間），Google Play 已將第 7 版發布到 Alpha，供 178 個國家與地區的合格測試者安裝。專用群組 Aixlarity Android Test 已生效，具備資格的帳號可在測試頁看到「Become a tester」。請以 Play 管理中心的實際加入人數和測試天數為準。加入群組、瀏覽網頁、安裝測試 APK 或完成離線示範都不能用來推算人數。依 [Google Play 測試規定](https://support.google.com/googleplay/android-developer/answer/14151465?hl=zh-Hant)，至少 12 位測試者須連續加入滿 14 天，才能申請正式發行。請記錄實際意見與改善結果，信箱和個別回覆不放進儲存庫。

Google Play released build 7 to Alpha on December 29, 2026 at 11:35 Taiwan time. The track is available to eligible testers in 178 countries and regions through Aixlarity Android Test. An eligible account could see “Become a tester” on the Play test page. Check the count and elapsed days in Play Console. Group size, web traffic, APK installs and demo runs cannot establish participation. Under [Google Play’s requirements](https://support.google.com/googleplay/android-developer/answer/14151465?hl=en), at least 12 testers must stay opted in for 14 consecutive days before applying for production access. Record actual feedback and fixes. Keep addresses and individual responses outside the repository.

### 第 7 版實測範圍 · Build 7 checks

- 在 iPhone、iPad 與 Android 模擬器核對繁中和英文的首頁、註冊、復原碼登入入口與離線操作。打包前執行 `flutter test`，確認窄螢幕與放大字體下，首頁和註冊頁都會說明哪些功能需要 Pro。
- 用 Android 模擬器從第 6 版更新到第 7 版，連上正式轉送服務與桌面版 0.24.0。免費帳號依序顯示 20%、40%、100%，無法建立第二個連線或遠端操作。測完即解除連結並刪除測試帳號。未用實體裝置或真實交易測試。
- Checked the welcome screen, signup, recovery sign-in entry and offline controls in both languages on iPhone, iPad and Android simulators or emulators. Before packaging, run `flutter test` to check the free and Pro descriptions on both screens with narrow layouts and larger text.
- Updated a locally signed test APK from build 6 to 7 on an Android emulator. With the production relay and desktop 0.24.0, a free account showed 20%, 40% and 100% progress. The relay refused a second link and all remote controls. The test desktop was unlinked and the account deleted. Physical devices and real purchases remain unverified.

### 核對方式 · Validation

從儲存庫根目錄執行。第一行離線核對文案、版號、按鈕、隱私清單與支援管道。第二行另以 GET 核對五個公開頁面和三個設定端點。第三行是 Apple 已開放購買檢查的範例，需檢查 Google Play 時用 `google`，也可以同時指定兩家。服務設定為 `true` 仍須另查商店商品供應情形、審查狀態和真實測試結果。

Run from the repository root. The default check is offline. The live check reads five public pages and all three configuration routes. Only append a store name when that store must already report billing enabled. Use `--live apple google` to require both. These checks send no email and perform no transactions or account changes.

```sh
node mobile/store/check.mjs
node mobile/store/check.mjs --live
node mobile/store/check.mjs --live apple
```

## 欄位對照 · Field map

| JSON | 用途 · Destination |
| --- | --- |
| `buildNumber`, `iosBuildNumber` | Android 沿用 `pubspec.yaml` 的版本代碼，iOS 建置時另指定編號。Android uses the Flutter version code. The iOS archive uses an explicit build number. |
| `apple.appInfoLocalizations[]` | [App Info Localization](https://developer.apple.com/documentation/appstoreconnectapi/appinfolocalization/attributes) · `zh-Hant`, `en-US`. [名稱與副標題](https://developer.apple.com/help/app-store-connect/reference/app-information/app-information/)各 30 字以內。 |
| `apple.appStoreVersionLocalizations[]` | [App Store Version Localization](https://developer.apple.com/documentation/appstoreconnectapi/appstoreversionlocalization/attributes) · 首版省略 `whatsNew`。依 [Apple 限制](https://developer.apple.com/help/app-store-connect/reference/app-information/platform-version-information/)檢查 4,000 字描述、170 字宣傳文字及 100 位元組關鍵字。 |
| `apple.reviewNotes` | Apple App Review notes · 審查專用，最多 4,000 位元組。聯絡人與測試登入資料需私下另填。 |
| `google.listings[]` | [Google Play Listing](https://developers.google.com/android-publisher/api-ref/rest/v3/edits.listings) · `zh-TW`, `en-US`. [名稱、簡短說明、完整說明](https://support.google.com/googleplay/android-developer/answer/9859152?hl=en)分別最多 30、80、4,000 字。[簡短說明](https://support.google.com/googleplay/android-developer/answer/9866151?hl=en)避免價格或排名宣傳。 |
| `google.reviewNotes` | Play Console → App access · 英文操作說明，勿放到公開文案。 |
| `google.supportEmail`, `google.supportUrl` | [Google Play AppDetails](https://developers.google.com/android-publisher/api-ref/rest/v3/edits.details) · 分別對應公開的 `contactEmail` 和 `contactWebsite`。 |
| `google.privacyPolicyUrl`, `google.accountDeletionUrl` | Play Console 隱私權政策、帳號刪除網址。這兩欄另填。 |
| `google.dataDeletionUrl` | 在 [裝置移除說明](https://mobile.aixlarity.com/unlink) 提供只移除配對資料並保留帳號的步驟。 |

Match Apple attributes by locale. On creation, supply the corresponding parent resource ID separately. On update, use the existing localization ID and omit the locale from mutable attributes. Google listing rows are per language. Keep reviewer instructions, privacy answers and support details separate from public listing fields. No script here contacts a store.

## 送審前請逐項確認 · Owner checks

- **聯絡方式。** [支援頁](https://mobile.aixlarity.com/)與[隱私權頁](https://mobile.aixlarity.com/privacy)均提供公開信箱。請確認有人能收信與回覆，並在 Apple 私密審查欄位另填聯絡人姓名、電話和電子郵件。[Apple 聯絡資料規定](https://developer.apple.com/help/app-store-connect/reference/app-information/platform-version-information/)和 [Google 使用者資料政策](https://support.google.com/googleplay/android-developer/answer/10144311?hl=en)適用不同欄位。
- **審查存取。** 可直接選「離線試用，不用登入」，或「免費註冊或登入」→「建立免費帳號」，點「顯示」後妥善保存復原碼，勾選確認再繼續。離線範例包含額外控制，無法測試真實配對。請依 [Apple 2.1、2.2 與 2.3](https://developer.apple.com/app-store/review/guidelines/)確認正式版本、審查專用帳號與連線資源。如果因法律或安全因素改用內建示範替代帳號，須先取得 Apple 同意。依 [Play 審查規定](https://support.google.com/googleplay/android-developer/answer/15748846?hl=en)確認登入方式可重複使用、不限地區。測試環境應隔離真實專案與付費模型。任何測試憑證只放商店的私密欄位。
- **功能與版本。** 核對正式簽署檔、文案與審查截圖。未提供商店名稱的舊版不顯示購買選項。第 7 版修正了註冊頁的免費方案說明。請更新到最新版再測試。新版兩個設定端點都應成功回覆，並確認要送審的商店可取得方案。請在實機確認免費版可配對、查看簡要進度，且所有遠端操作都會遭到拒絕。用 Pro 測試等候原因、暫停、做完手邊工作再停，以及電腦事先允許的繼續執行。另測試註冊、回復購買項目、解除連結與刪除。測試圖產製方式見[手機說明](../README.md#relay-configuration)，請核對實際商店售價與正式版畫面。
- **隱私與刪除。** [Apple 隱私權標籤](https://developer.apple.com/app-store/app-privacy-details/)及 [Play 資料安全性](https://support.google.com/googleplay/android-developer/answer/10787469?hl=en)需各自核對。即使免信箱，資料仍會連結到帳號。請確認第三方 SDK、Cloudflare 邊緣紀錄與備份期限、裝置識別碼、依 IP 位址限制請求頻率、費用估算及來自電腦的別名如何分類。以專用測試帳號確認 [App 內刪除](https://developer.apple.com/help/app-review/guideline-reference/5-1-1-account-deletion)及[網頁刪除](https://mobile.aixlarity.com/delete)均可完成，並依 [Play 刪除要求](https://support.google.com/googleplay/android-developer/answer/13327111?hl=en)核對保留例外。
- **發行設定。** 由帳號持有人確認發行主體、著作權、上架地區、價格、年齡與內容分級、目標對象、廣告、加密出口、商標與素材權利。另備正式簽署檔及商店要求的實機畫面與圖像。不依此清單自動勾選任何聲明。

## Privacy and review notes

- Check the public support contact, privacy inquiry channel, Play support email and private Apple review contact. Confirm the developer identity, rights, ratings, territories, price, ads, export status, screenshots and signed builds in each console.
- An offline walkthrough and free self-registration are useful review paths. Neither alone establishes complete review access. Follow the linked Apple and Google access rules. If needed, provide reusable credentials through private console fields for a dedicated test account with a safe, running goal. Never use a personal recovery code, paid workload or live customer project.
- Recheck the service flags above before distributing build 7. An older relay that rejects store queries will block registration. Test pairing with an awake, connected desktop running the mobile bridge in aixlarity 0.7.0 or later. Check one free link, basic progress and rejection of all remote controls. Test pause and finish current work with Pro. Resume also requires prior desktop permission. Approvals stay on the desktop.
- In `privacy.json`, each flow records its origin, data, retention, account linkage and possible labels. Reconcile desktop-originated fields with the two stores’ collection definitions. Check all regions and active versions. Inspect the release SDKs, merged Android permissions and iOS privacy report. Verify Cloudflare’s actual role, logs, use of IP addresses and backup retention. Transport uses HTTPS and the relay can read payloads.
- Include account-linked transaction identifiers and purchase history when reviewing [Apple privacy details](https://developer.apple.com/app-store/app-privacy-details/) and [Google Play Data safety](https://support.google.com/googleplay/android-developer/answer/10787469?hl=en). The client can check unfinished orders after sign-in or resume. The server stores encrypted purchase references and rechecks store status. Confirm all SDK behavior, automatic queries, provider retention and sharing.
- Test deletion in the app and on the web with disposable accounts. Account deletion removes relay entitlements and cannot cancel store billing. Cancel in the original store first. Leave owner declarations unset here and confirm each answer against the actual release.
