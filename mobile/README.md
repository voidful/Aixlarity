# Aixlarity Mobile

[English](#english)

iOS 與 Android 共用的 Flutter 用戶端。手機會顯示已連結目標的工單數量、執行狀態、待處理要求、代理上限與預算。模型和工作檔案都留在電腦上。需要授權、檢查修改或驗收成果時，請回到電腦。

## 先離線試用

在首頁選「離線試用，不用登入」。可以暫停、繼續、讓代理做完手邊的工作再停，也可以新增或移除示範裝置。示範只更新記憶體中的資料，不會連接桌面、商店或模型。選「重設」就能重新開始。

在總覽展開「派工預覽」，就能看到下一批可派工的數量，以及因前置工單、檔案範圍重疊、服務額度等原因而等候的工單數。免費版也能查看。預覽只顯示各類工單數，實際派工時間由電腦決定。舊版電腦未提供預覽或沒有待派工單時，這一區會自動隱藏。

## 連結自己的目標

1. 選「免費註冊或登入」。復原碼只會顯示一次，請先存進密碼管理工具。任何拿到復原碼的人都能使用帳號。若服務已開啟電子郵件登入，也能用一次性驗證碼。
2. 選「裝置」再選「連結電腦」。在電腦的專案資料夾執行以下指令，將第二行的 FULL_GOAL_ID 改成第一行列出的完整目標 ID。
3. 在電腦輸入手機顯示的配對碼。核對完整帳號，確認相同才輸入 yes。讓程式持續執行，手機才會收到更新。

```sh
aixlarity goal list
aixlarity mobile FULL_GOAL_ID
```

免費版可連結一台電腦並暫停工作。Pro 可連結五台，並提供收尾及遠端繼續功能。若要從手機繼續，連結時須加上 `--allow-resume`，且目標仍有可用額度。繼續執行可能耗用 AI 方案額度。未啟用商店驗證的服務不會顯示購買按鈕。

解除連結不會停止桌面工作。刪除帳號前，請另至 Apple 或 Google 商店管理訂閱。

## English

This Flutter companion displays desktop goal counts, agent limits, requests, progress and spending in English or Traditional Chinese. Approvals and code review stay on the desktop.

- Choose **Try demo without signing in** to exercise controls locally. Use **Reset** to start over. Demo changes are held in memory and do not contact a model, store or desktop.
- Expand **Dispatch preview** in **Overview** to see how many tickets are ready and how many are waiting for prerequisites, overlapping files, service quota or other constraints. This free preview shows counts only. The desktop decides when work starts. The preview stays hidden when no counts are available, including with older desktops.
- Choose **Sign up free or sign in** to connect a real goal. Store the recovery code shown only once in your password manager. Anyone holding it can access your account. Email sign-in is shown only when the relay enables it.
- Open **Devices → Link desktop**. Run the two commands above from the project folder, substituting the full goal ID. Type the pairing code at the desktop prompt and compare the complete account ID before typing yes. Leave the command running for updates.
- Free accounts can link and pause one desktop. Pro allows five links, finishing current work and remote resume. Resume requires desktop opt-in with `--allow-resume`, a paused goal, available workers and remaining budget. It can consume your separate AI allowance.
- Unlinking leaves desktop work running. Account deletion does not cancel store subscriptions. Manage them with Apple or Google separately.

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

The preview flag explicitly opts into a development-signed APK for testing. Leave the flag unset for production and configure release signing in the distribution environment. The unsigned iOS app requires signing and provisioning before installation on a device. The simulator build uses the native host architecture.

The API defaults to `https://mobile.aixlarity.com`. Set `--dart-define=AIXLARITY_API=https://your-relay.example` for a trusted alternative. Only debug builds permit HTTP on loopback. The app polls every ten seconds while in the foreground. Commands carry the exact displayed sequence. Acknowledgments come from the linked desktop. Only the session token is persisted in secure storage.

Subscriptions use `ai.aixlarity.mobile.pro.monthly` and `ai.aixlarity.mobile.pro.yearly` for the app ID `ai.aixlarity.mobile`. The relay must enable billing, and the store must return the product and its local price. Purchases and restores pass the same server verification with the account UUID. The server acknowledges Google Play purchases after recording them. The client finishes verified StoreKit transactions. Tests use synthetic purchase events and mocked HTTP. They do not establish store approval, live payments, email delivery or physical-device compatibility.

[Privacy](https://mobile.aixlarity.com/privacy) · [Terms](https://mobile.aixlarity.com/terms) · [Account deletion](https://mobile.aixlarity.com/delete)
