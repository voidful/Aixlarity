# Aixlarity 商店送審資料 · Store review packet

[metadata.json](metadata.json) 是繁體中文（台灣）和美式英文的上架文案與英文審查操作說明。[privacy.json](privacy.json) 是資料流核對清單。公開支援與隱私詢問信箱為 [support@eric-lam.com](mailto:support@eric-lam.com)。商店憑證、審查人員私人聯絡資料與法律聲明另由帳號持有人管理。

The public support and privacy contact is [support@eric-lam.com](mailto:support@eric-lam.com). The packet contains listing copy and an engineering inventory. It contains no credentials or completed legal declarations.

### Google Play 封閉測試 · Closed testing

[測試者操作指南 · Instructions for testers](closed-test.md)

Android 1.0.0 第 3 版已發佈到 Alpha。請等測試者同意後，在 Play Console 加入名單，再私下分享操作指南。名單與測試回覆都應保留在儲存庫外。[Google 的申請條件](https://support.google.com/googleplay/android-developer/answer/14151465?hl=zh-Hant)要求至少 12 人連續加入滿 14 天。請從 Play Console 確認實際加入人數，並記錄使用情形、意見及修正結果。

Android 1.0.0 build 3 is on Alpha. Add consenting testers in Play Console before sharing the guide with them. Keep addresses and individual responses outside the repository. [Google requires](https://support.google.com/googleplay/android-developer/answer/14151465?hl=en) at least 12 people to stay opted in continuously for 14 days before applying for production access. Check the actual opt-in count in Play Console and document real use, feedback and fixes.

從儲存庫根目錄執行下列檢查。第一行離線核對版本、識別碼、語系、字數、按鈕與網頁原始碼的聯絡方式。第二行另以 GET 核對正式服務的五個公開頁面和功能設定。這些檢查不會寄信、操作帳號或連到商店。

Run from the repository root. The default check is offline. The optional live check reads the public support, privacy, terms, deletion and configuration endpoints. It sends no email and makes no account or store changes.

```sh
node mobile/store/check.mjs
node mobile/store/check.mjs --live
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
- **功能與版本。** 核對正式簽署檔與文案版本相同。再次檢查[服務設定](https://mobile.aixlarity.com/v1/config)，應為 `recovery=true`、`email=false`、`billing=false`。用實機確認註冊、配對、等候原因、暫停回覆、離線、解除連結及刪除。正式畫面與截圖應避免讓人誤以為示範中的繼續執行、多台電腦或收尾已開放。
- **隱私與刪除。** [Apple 隱私權標籤](https://developer.apple.com/app-store/app-privacy-details/)及 [Play 資料安全性](https://support.google.com/googleplay/android-developer/answer/10787469?hl=en)需各自核對。即使免信箱，資料仍會連結到帳號。請確認第三方 SDK、Cloudflare 邊緣紀錄與備份期限、裝置識別碼、IP 限流、費用估算及來自電腦的別名如何分類。以專用測試帳號確認 [App 內刪除](https://developer.apple.com/help/app-review/guideline-reference/5-1-1-account-deletion)及[網頁刪除](https://mobile.aixlarity.com/delete)均可完成，並依 [Play 刪除要求](https://support.google.com/googleplay/android-developer/answer/13327111?hl=en)核對保留例外。
- **發行設定。** 由帳號持有人確認發行主體、著作權、上架地區、價格、年齡與內容分級、目標對象、廣告、加密出口、商標與素材權利。另備正式簽署檔及商店要求的實機畫面與圖像。不依此清單自動勾選任何聲明。

## Privacy and review notes

- Check the public support contact, privacy inquiry channel, Play support email and private Apple review contact. Confirm the developer identity, rights, ratings, territories, price, ads, export status, screenshots and signed builds in each console.
- An offline walkthrough and free self-registration are useful review paths. Neither alone establishes complete review access. Follow the linked Apple and Google access rules. If needed, provide reusable credentials through private console fields for a dedicated test account with a safe, running goal. Never use a personal recovery code, paid workload or live customer project.
- Recheck the public service flags before release. Test pairing with an awake, connected desktop running the mobile bridge in aixlarity 0.7.0 or later. Check that a pause is acknowledged, approvals remain on desktop, extra actions are demo-only and the signed app offers no subscriptions.
- In `privacy.json`, each flow records its origin, data, retention, account linkage and possible labels. Reconcile desktop-originated fields with the two stores’ collection definitions. Check all regions and active versions. Inspect the release SDKs, merged Android permissions and iOS privacy report. Verify Cloudflare’s actual role, logs, use of IP addresses and backup retention. Transport uses HTTPS and the relay can read payloads.
- Test deletion both in the app and on the web using disposable test accounts. Keep the owner declarations unset in this repository. Complete store forms only after verifying the actual data flows. Reassess them if the relay enables email, billing or new processing.
