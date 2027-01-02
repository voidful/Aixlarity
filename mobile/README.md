# Aixlarity Mobile

[English](#english)

iOS 與 Android 共用的 Flutter 用戶端。免費版可連結一台電腦，查看連線狀態和一個目標的整合進度。訂閱 Pro 後可查看工單狀態、待處理要求、代理上限與預算，並使用遠端操作。第 7 版的單一目標連線不會傳送程式碼、檔案路徑或提示詞。需要授權、檢查修改或驗收成果時，請回到電腦。

**1.0.0 第 7 版**　首頁和註冊頁都會說明免費版能查看的進度。第 6 版註冊頁誤寫可免費暫停，實際上所有遠端操作都需要 Pro。第 5 版無法顯示新版的免費進度摘要。Google Play 已將第 7 版發布到 Android Alpha 封閉測試管道，涵蓋 178 個國家與地區。請先[加入 Android 測試群組](https://aixlarity.com/android/)，再依[封閉測試指南](store/closed-test.md)用同一個 Google 帳號確認參加。測試不需購買訂閱。兩家商店均未確認正式開賣。

[連線說明](https://mobile.aixlarity.com/) · [支援與隱私詢問](mailto:support@eric-lam.com) · [正式簽署](#signing) · [送審資料](store/README.md)

## 從手機交辦新需求（限本機測試版）

[建置、配對與實測](../experiments/mobile/README.md)使用獨立的 App 和本機測試帳號。首頁可先輸入需求、預覽分工。實際交辦須有 Pro 權限，且電腦先授權這個帳號、專案和可用工具。手機無法替電腦核准指令或套用成果。一般的配對碼仍只能連結既有目標。

需求在手機加密，30 秒內送達才可啟動。只有持有配對金鑰的手機可以交辦。電腦解密後會把需求保存在專案的工作紀錄，選用的 AI 工具可能將內容交給服務商處理。未送出的草稿只留在這次開啟的 App，請勿輸入機密資訊。

## 先離線試用

在首頁選「離線試用，不用登入」。可以暫停、繼續、讓代理做完手邊的工作再停，也可以新增或移除示範裝置。示範只更新記憶體中的資料，不會連接桌面、商店或模型。選「重設」就能重新開始。

在總覽展開「派工預覽」，就能看到下一批可派工的數量，以及因前置工單、檔案範圍重疊、服務額度等原因而等候的工單數。在自己的電腦上查看派工預覽需要 Pro。預覽只顯示各類工單數，實際派工時間由電腦決定。舊版電腦未提供預覽或沒有待派工單時，這一區會自動隱藏。

## 連結自己的目標

電腦需安裝 aixlarity 0.7.0 以上版本。建議執行目標和連線都用 0.9.0 以上，保持開機、連上網路，並持續執行手機連線指令。

從電腦端 0.9.0 起，手機要求暫停或收尾後，即使代理在同步前先完成另一張工單，要求仍可在同一輪工作生效。重新啟動工作、修改額度或在電腦上下達其他指令後，請先重新整理再操作。手機顯示「等待確認」時，仍可能有工作在進行。

1. 選「免費註冊或登入」→「建立免費帳號」。目前免信箱，復原碼只會顯示一次，請先存進密碼管理工具。任何拿到復原碼的人都能使用或刪除帳號。聯絡支援時請勿提供復原碼、配對碼或專案內容。
2. 選「裝置」再選「連結電腦」。在桌面版 0.24.1 以上開啟目標，選「分享」→「複製配對指令」。在專案資料夾開啟終端機，貼上指令並執行。若要手動配對，請執行以下兩行，將第二行的 FULL_GOAL_ID 改成第一行列出的完整目標 ID。
3. 在電腦輸入手機顯示的配對碼。核對完整帳號，確認相同才輸入 yes。讓程式持續執行，手機才會收到更新。

```sh
aixlarity goal list
aixlarity mobile FULL_GOAL_ID
```

免費版可連結一台電腦，查看連線狀態和一個目標的簡要進度，包括已整合的工單數、總張數與百分比。Pro 到期後，免費版會顯示最早連結的一台電腦。其他連線仍可解除，恢復訂閱後就能再次查看。Pro 最多可連結五台，查看工單狀態、待處理要求、派工與預算，並可要求「暫停」或「做完手邊工作再停」。請等候電腦確認結果，期間仍可能消耗模型額度。若要允許手機要求繼續執行，配對時須在電腦執行 `aixlarity mobile FULL_GOAL_ID --allow-resume`。只在能接受遠端繼續執行與額外模型費用時才開啟。兩種方案都不含 AI 服務費。

## 訂閱、回復與取消

開放訂閱後，到「帳號」選「查看商店價格」。月繳或年繳方案依商店顯示的當地價格自動續訂。請在 App Store 本期結束至少 24 小時前，或在 Google Play 下次扣款日前，至原商店管理或取消訂閱。已付費但尚未啟用時，先用原本的 Aixlarity 和商店帳號選「回復購買項目」，不要重複付費。

解除連結不會停止桌面工作。刪除帳號會移除連線服務的訂閱權限紀錄，無法將訂閱轉移給新帳號，也不會自動取消商店扣款。請先到原商店取消續訂，再從「帳號」→「刪除帳號」或[刪除頁面](https://mobile.aixlarity.com/delete)使用復原碼刪除帳號。

## English

The Flutter companion for iOS and Android shows connectivity and progress for one goal on one desktop for free. Pro adds ticket status, pending requests, agent limits, spending and remote controls. The app supports English and Traditional Chinese. Approvals and code review stay on the desktop.

**Local preview** · [Setup, pairing and tests](../experiments/mobile/README.md#english) use a separate install and test account. Preview an unsent draft offline. A Pro project link requires the computer to approve the account, project and eligible tools. Only the phone holding the pairing key can send a new request. The phone encrypts the request for a 30-second delivery window. The desktop records the decrypted goal locally and its chosen client may share content with its provider. Drafts are held in memory. Keep secrets out of requests. Phone controls cannot grant tool permissions or apply changes.

**1.0.0 build 7** The welcome and signup screens describe the same free plan. Build 6 mistakenly listed pause as free on the signup screen. All remote controls require Pro. Build 5 cannot display the new free progress summary. Android build 7 is available to Alpha testers in 178 countries and regions. Join the [Android test group](https://aixlarity.com/en/android/) and use the same Google account to [opt in on Play](store/closed-test.md#english). Testing requires no purchase. Public sales remain unconfirmed on both stores.

[Setup guide](https://mobile.aixlarity.com/) · [Support and privacy inquiries](mailto:support@eric-lam.com) · [Signing](#signing) · [Store review packet](store/README.md)

- Choose **Try demo without signing in** to exercise controls locally. Use **Reset** to start over. Demo changes are held in memory and do not contact a model, store or desktop.
- Expand **Dispatch preview** in **Overview** to see how many tickets are ready and how many are waiting for prerequisites, overlapping files, service quota or other constraints. For a linked computer the preview requires Pro. It shows counts only. The desktop decides when work starts. The preview stays hidden when no counts are available, including with older desktops.
- Choose **Sign up free or sign in → Create a free account**. No email is required. Save the recovery code shown only once in your password manager. Anyone holding it can access or delete your account. Never send recovery codes, pairing codes or project data to support.
- Open **Devices → Link desktop**. Use aixlarity 0.7.0 or later. We recommend 0.9.0 or later for both the runner and the mobile link. On desktop 0.24.1 or later, open your goal and choose **Share → Copy pairing command**. Run it in a terminal in the project folder. To pair manually, run the two commands above with the full goal ID. Type the pairing code at the desktop prompt and compare the complete account ID before typing yes. Keep the computer awake, online and running the bridge.
- With 0.9.0, a ticket completing between updates no longer cancels a pending pause or finish request in the same run. Refresh after a restart, budget change or local command. Work can continue while confirmation is pending.
- Free covers one desktop link for one goal. See connectivity and basic progress, including integrated tickets, total tickets and the percentage complete. After Pro expires, Free shows the first linked desktop. You can still unlink other computers or restore Pro to see them again. Pro supports up to five computers, ticket status, pending requests, budgets, dispatch, **Pause** and **Finish current work**. Wait for the desktop’s reply. Model charges can continue while a request is pending. Only enable **Resume** by running `aixlarity mobile FULL_GOAL_ID --allow-resume` on the desktop if you accept remote restarts and their possible costs. AI plans and usage are separate.
- Where available, open **Account → See store prices**. Monthly and annual plans renew automatically at the local store price. Cancel in the original store at least 24 hours before the period ends on Apple, or before the next billing date on Google Play. If payment has not activated Pro, sign in with the original Aixlarity and store accounts and select **Restore purchases** before attempting any further purchase.
- Unlinking leaves desktop work running. Deleting an account removes its relay entitlement records. It neither transfers purchases to another account nor cancels store billing. Cancel renewal in the original store first. Then use **Account → Delete account** or the [deletion page](https://mobile.aixlarity.com/delete) with your recovery code.

## Development

Use Flutter with Dart 3.11.5 or later. This project targets iOS 15+ and Android. Run these commands from `mobile/` with Xcode and CocoaPods for iOS, and Android SDK 36 for Android.

```sh
flutter pub get
flutter analyze
flutter test
flutter build ios --simulator --debug
flutter build ios --release --no-codesign
AIXLARITY_PREVIEW_APK=1 flutter build apk --release
```

The preview flag opts into a development-signed APK for testing. The unsigned iOS app requires signing and provisioning before installation on a device. The simulator build uses the native host architecture.

To exercise the iOS URLSession transport and Keychain, start a disposable [local relay](../cloud/README.md) on port 8787. On a fresh iOS simulator run `flutter run -d <simulator-id> -t integration/ios_transport.dart`. Look for `Aixlarity iOS transport passed` in the log. This checks registration, sign-in, sign-out, recovery, deletion and refusal to follow a redirect. Production builds use HTTPS. The test uses loopback only.

若 Xcode 選錯執行目標，請先指定模擬器版本，再執行同一份程式。將 `SIMULATOR_ID` 設為測試用模擬器的識別碼。測完請切回 `lib/main.dart`。

If Xcode picks a different target, build for the simulator first. Set `SIMULATOR_ID` to the test simulator and switch back to `lib/main.dart` afterwards.

```sh
flutter build ios --simulator --debug -t integration/ios_transport.dart
flutter run -d "$SIMULATOR_ID" --no-pub --use-application-binary=build/ios/iphonesimulator/Runner.app -t integration/ios_transport.dart
```

## Signing

從 `mobile/` 執行。正式簽署與商店送審分開處理。先核對 [中英文文案與審查說明](store/metadata.json)、[隱私資料清單](store/privacy.json) 和 [送審前檢查](store/README.md)。以下指令只處理本機檔案，不會上傳商店。

Run from `mobile/`. Review the [listing and access instructions](store/metadata.json), [privacy inventory](store/privacy.json) and [owner checklist](store/README.md). These commands prepare local builds without submitting them to a store.

### Google Play

使用原有的上傳金鑰。換電腦時，從加密備份還原 `~/.config/aixlarity/ai.aixlarity.mobile/`。請勿重新初始化或將私鑰與密碼放入專案。需要 Python 3.10 以上、JDK 17 以上與 bundletool。若使用獨立 JAR，將 `BUNDLETOOL_JAR` 設為絕對路徑。

Use the original upload key. Restore its private directory from an encrypted backup on a new machine. Keep the key and password outside this checkout. The [signing script](android/play_bundle.py) needs Python 3.10+, JDK 17+ and bundletool on PATH or an absolute `BUNDLETOOL_JAR` path.

```sh
unset AIXLARITY_PREVIEW_APK
node store/check.mjs
flutter test
flutter build appbundle --release
python3 android/play_bundle.py sign
```

腳本核對套件名稱、版本和簽章，再用 bundletool 驗證上傳檔。1.0.0+7 的產出為 `../dist/store-1.0.0/Aixlarity-1.0.0-7.aab`。後續上傳請使用新的版本代碼，同步更新 `pubspec.yaml` 與兩份商店 JSON。

The script checks the package and version, signs and verifies the AAB, validates it with bundletool and prints the output path. Use a [new version code](https://developer.android.com/studio/publish/versioning) for subsequent uploads and keep the two store JSON files aligned with `pubspec.yaml`. [Play App Signing](https://developer.android.com/studio/publish/app-signing) handles the APK signing key used for distribution.

### Apple

在 macOS 用 Xcode 開啟 `ios/Runner.xcworkspace`。選取 Runner 的 Signing & Capabilities，確認開發者團隊、`ai.aixlarity.mobile`、正式簽署憑證與描述檔。上傳前核對 App Store Connect 既有紀錄。iOS 建置編號取自 `store/metadata.json` 的 `iosBuildNumber`。下次上傳時請同步更新兩份商店 JSON 和下方指令。

On macOS, open `ios/Runner.xcworkspace` in Xcode. Under Runner → Signing & Capabilities, check the team, bundle ID `ai.aixlarity.mobile`, distribution certificate and provisioning profile. Check the existing App Store Connect record. For the next upload, advance `iosBuildNumber` in both store JSON files and the command below.

```sh
node store/check.mjs
flutter test
flutter build ipa --release --build-number=7
```

[Flutter 的 iOS 發行流程](https://docs.flutter.dev/deployment/ios)會在成功簽署與匯出後產生 `build/ios/archive/` 中的封存檔與 `build/ios/ipa/` 中的 IPA。簽署成功不代表已上傳或通過審查。

After a successful export, inspect the archive in `build/ios/archive/` and IPA in `build/ios/ipa/`. Upload and review are separate steps.

## Relay configuration

The API defaults to `https://mobile.aixlarity.com`. Set `--dart-define=AIXLARITY_API=https://your-relay.example` for a trusted alternative. Only debug builds permit HTTP on loopback. The app polls every ten seconds while in the foreground. Commands carry the exact displayed sequence. Acknowledgments come from the linked desktop. Only the session token is persisted in secure storage.

Build 7 reads `/v1/config?store=apple` on iOS and `/v1/config?store=google` on Android. The legacy `/v1/config` route always reports `billing=false`. A store-specific flag only allows the client to query the native store. A free signup or a positive flag alone grants no paid access.

For app ID `ai.aixlarity.mobile`, the two product IDs are `ai.aixlarity.mobile.pro.monthly` and `ai.aixlarity.mobile.pro.yearly`. The client checks the store’s renewal period, local price, current orders and fresh account status before checkout. The opaque account UUID is sent to [StoreKit](https://developer.apple.com/documentation/storekit/product/purchaseoption/appaccounttoken(_:)) or [Google Play](https://developer.android.com/reference/com/android/billingclient/api/BillingFlowParams.Builder). A restore and an unfinished payment use the same authenticated server verification. The server acknowledges Google Play after recording the entitlement. The client finishes verified StoreKit orders. Each store accepts test payments only for its own designated Aixlarity review account.

Offline tests use synthetic orders and mocked HTTP. On macOS, `flutter test --no-pub --dart-define=AIXLARITY_REVIEW_PNG=/tmp/pro-tw.png test/store_review_test.dart` renders the Taiwan review preview with test-only prices. Check it against the signed build and actual storefront before review. This preview cannot establish store approval, payment delivery or physical-device compatibility.

[Privacy](https://mobile.aixlarity.com/privacy) · [Terms](https://mobile.aixlarity.com/terms) · [Remove one desktop](https://mobile.aixlarity.com/unlink) · [Account deletion](https://mobile.aixlarity.com/delete)
