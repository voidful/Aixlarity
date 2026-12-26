# Aixlarity Mobile

[English](#english)

iOS 與 Android 共用的 Flutter 用戶端。手機會顯示已連結目標的工單數量、執行狀態、待處理要求、代理上限與預算。手機連線指令不會傳送程式碼、檔案路徑或提示詞。需要授權、檢查修改或驗收成果時，請回到電腦。

**發行進度（2026-12-26）**　Google Play 已將 Android 1.0.0 第 3 版發佈至 Alpha [封閉測試](store/closed-test.md)，測試名單待確認。iOS 1.0.0 第 4 版已通過 Apple 建置驗證並選為送審版本，尚未送審。兩個商店都還沒公開上架。手機連線目前免費，沒有販售訂閱，桌面端使用的 AI 方案與模型費用另計。

[連線說明](https://mobile.aixlarity.com/) · [支援與隱私詢問](mailto:support@eric-lam.com) · [正式簽署](#signing) · [送審資料](store/README.md)

## 先離線試用

在首頁選「離線試用，不用登入」。可以暫停、繼續、讓代理做完手邊的工作再停，也可以新增或移除示範裝置。示範只更新記憶體中的資料，不會連接桌面、商店或模型。選「重設」就能重新開始。

在總覽展開「派工預覽」，就能看到下一批可派工的數量，以及因前置工單、檔案範圍重疊、服務額度等原因而等候的工單數。免費版也能查看。預覽只顯示各類工單數，實際派工時間由電腦決定。舊版電腦未提供預覽或沒有待派工單時，這一區會自動隱藏。

## 連結自己的目標

電腦需安裝 aixlarity 0.7.0 以上版本，保持開機、連上網路，並持續執行手機連線指令。

1. 選「免費註冊或登入」→「建立免費帳號」。目前免信箱，復原碼只會顯示一次，請先存進密碼管理工具。任何拿到復原碼的人都能使用或刪除帳號。聯絡支援時請勿提供復原碼、配對碼或專案內容。
2. 選「裝置」再選「連結電腦」。在電腦的專案資料夾執行以下指令，將第二行的 FULL_GOAL_ID 改成第一行列出的完整目標 ID。
3. 在電腦輸入手機顯示的配對碼。核對完整帳號，確認相同才輸入 yes。讓程式持續執行，手機才會收到更新。

```sh
aixlarity goal list
aixlarity mobile FULL_GOAL_ID
```

目前可連結一台電腦，查看一個目標並要求暫停。請等候電腦確認結果，期間仍可能消耗模型額度。要繼續工作請回到電腦。多台電腦、收尾與遠端繼續目前只在離線示範提供。

解除連結不會停止桌面工作。可在「帳號」→「刪除帳號」或[刪除頁面](https://mobile.aixlarity.com/delete)使用復原碼刪除帳號。

## English

This Flutter companion displays desktop goal counts, agent limits, requests, progress and spending in English or Traditional Chinese. Approvals and code review stay on the desktop.

**Release status (2026-12-26)** Google Play has published Android 1.0.0 build 3 to [closed testing](store/closed-test.md#english) (Alpha). The tester list is pending. App Store Connect validated build 4 and linked it to iOS 1.0.0. App Review submission is pending. Neither store has a public release. Pairing is free and no subscriptions are for sale. Desktop model usage may incur separate charges.

[Setup guide](https://mobile.aixlarity.com/) · [Support and privacy inquiries](mailto:support@eric-lam.com) · [Signing](#signing) · [Store review packet](store/README.md)

- Choose **Try demo without signing in** to exercise controls locally. Use **Reset** to start over. Demo changes are held in memory and do not contact a model, store or desktop.
- Expand **Dispatch preview** in **Overview** to see how many tickets are ready and how many are waiting for prerequisites, overlapping files, service quota or other constraints. This free preview shows counts only. The desktop decides when work starts. The preview stays hidden when no counts are available, including with older desktops.
- Choose **Sign up free or sign in → Create a free account**. No email is required. Save the recovery code shown only once in your password manager. Anyone holding it can access or delete your account. Never send recovery codes, pairing codes or project data to support.
- Open **Devices → Link desktop**. Use aixlarity 0.7.0 or later. Run the two commands above from the project folder, substituting the full goal ID. Type the pairing code at the desktop prompt and compare the complete account ID before typing yes. Keep the computer awake, online and running the bridge.
- Link one desktop to monitor one goal and request a pause. Check the desktop reply before assuming work has stopped. Model charges may continue in the meantime. Resume real work on the desktop. Multiple computers, Finish current work and Resume are currently limited to the offline demo.
- Unlinking leaves desktop work running. Use **Account → Delete account** or the [deletion page](https://mobile.aixlarity.com/delete) with your recovery code to delete the account.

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

## Signing

從 `mobile/` 執行。正式簽署與商店送審分開處理。先核對 [中英文文案與審查說明](store/metadata.json)、[隱私資料清單](store/privacy.json) 和 [送審前檢查](store/README.md)。以下指令只處理本機檔案，不會上傳商店。

Run from `mobile/`. Review the [listing and access instructions](store/metadata.json), [privacy inventory](store/privacy.json) and [owner checklist](store/README.md). These commands prepare local builds without submitting them to a store.

### Google Play

使用原有的上傳金鑰。換電腦時，從加密備份還原 `~/.config/aixlarity/ai.aixlarity.mobile/`。請勿重新初始化或將私鑰與密碼放入專案。需要 Python 3.10 以上、JDK 17 以上與 bundletool。若使用獨立 JAR，將 `BUNDLETOOL_JAR` 設為絕對路徑。

Use the original upload key. Restore its private directory from an encrypted backup on a new machine. Keep the key and password outside this checkout. The [signing script](android/play_bundle.py) needs Python 3.10+, JDK 17+ and bundletool on PATH or an absolute `BUNDLETOOL_JAR` path.

```sh
unset AIXLARITY_PREVIEW_APK
node store/check.mjs
flutter build appbundle --release
python3 android/play_bundle.py sign
```

腳本核對套件名稱、版本和簽章，再用 bundletool 驗證上傳檔。1.0.0+3 的產出為 `../dist/store-1.0.0/Aixlarity-1.0.0-3.aab`。後續上傳請使用新的版本代碼，同步更新 `pubspec.yaml` 與兩份商店 JSON。

The script checks the package and version, signs and verifies the AAB, validates it with bundletool and prints the output path. Use a [new version code](https://developer.android.com/studio/publish/versioning) for subsequent uploads and keep the two store JSON files aligned with `pubspec.yaml`. [Play App Signing](https://developer.android.com/studio/publish/app-signing) handles the APK signing key used for distribution.

### Apple

在 macOS 用 Xcode 開啟 `ios/Runner.xcworkspace`。選取 Runner 的 Signing & Capabilities，確認開發者團隊、`ai.aixlarity.mobile`、正式簽署憑證與描述檔。上傳前核對 App Store Connect 既有紀錄。iOS 建置編號取自 `store/metadata.json` 的 `iosBuildNumber`。下次上傳時請同步更新兩份商店 JSON 和下方指令。

On macOS, open `ios/Runner.xcworkspace` in Xcode. Under Runner → Signing & Capabilities, check the team, bundle ID `ai.aixlarity.mobile`, distribution certificate and provisioning profile. Check the existing App Store Connect record. For the next upload, advance `iosBuildNumber` in both store JSON files and the command below.

```sh
node store/check.mjs
flutter build ipa --release --build-number=4
```

[Flutter 的 iOS 發行流程](https://docs.flutter.dev/deployment/ios)會在成功簽署與匯出後產生 `build/ios/archive/` 中的封存檔與 `build/ios/ipa/` 中的 IPA。簽署成功不代表已上傳或通過審查。

After a successful export, inspect the archive in `build/ios/archive/` and IPA in `build/ios/ipa/`. Upload and review are separate steps.

## Relay configuration

The API defaults to `https://mobile.aixlarity.com`. Set `--dart-define=AIXLARITY_API=https://your-relay.example` for a trusted alternative. Only debug builds permit HTTP on loopback. The app polls every ten seconds while in the foreground. Commands carry the exact displayed sequence. Acknowledgments come from the linked desktop. Only the session token is persisted in secure storage.

The public relay currently disables email sign-in and billing. The code reserves `ai.aixlarity.mobile.pro.monthly` and `ai.aixlarity.mobile.pro.yearly` for the app ID `ai.aixlarity.mobile`. Purchases and restores use the same server verification with the account UUID. The server acknowledges Google Play purchases after recording them. The client finishes verified StoreKit transactions. Tests use synthetic purchase events and mocked HTTP. They do not establish store approval, live payments, email delivery or physical-device compatibility.

[Privacy](https://mobile.aixlarity.com/privacy) · [Terms](https://mobile.aixlarity.com/terms) · [Remove one desktop](https://mobile.aixlarity.com/unlink) · [Account deletion](https://mobile.aixlarity.com/delete)
