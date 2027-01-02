# 從手機交辦工作

[English](#english)

這是本機測試版。手機可以寫下需求，電腦負責選工具、規劃、派工和檢查。開啟「先看計畫」可在派工前暫停。實際專案仍要由你在電腦上驗收及套用。商店第 7 版維持原本的單一目標配對方式。

## 在同一台 Mac 試用

已經有 `Aixlarity Local.app` 就可以直接開啟。`Aixlarity-Local-macOS.zip` 是同一份 App 的備份。要檢查安裝檔是否有變動，可在 `target/local-preview` 執行 `shasum -a 256 -c SHA256SUMS`。

1. 到專案裡的 `target/local-preview`，執行「啟動本機測試.command」。這個資料夾要留在原來的位置。測試服務只接受本機連線，請保持終端機開啟。
2. 開啟同一資料夾的 `Aixlarity Local.app`，選擇你信任的 Git 專案。建議先用範例專案。電腦需要已登入的 AI 用戶端，或你指定的本機模型。
3. **iOS 模擬器**　解壓縮 `Aixlarity-Local-iOS-Simulator.zip`，將解壓縮後的 App 拖進 Apple 晶片 Mac 上的 iPhone 模擬器。這個檔案僅供模擬器使用。
4. **Android 模擬器**　開啟一台測試用的模擬器，將 `Aixlarity-Local-Android.apk` 拖進去。執行 `adb devices` 查看編號。假設是 `emulator-5554`，執行 `adb -s emulator-5554 reverse tcp:61979 tcp:61979`。結束後執行 `adb -s emulator-5554 reverse --remove tcp:61979`。
5. 選一支測試手機，開啟 Aixlarity Local。可以先在首頁輸入需求，選「預覽」。離線示範只會說明流程，沒有連線或模型用量。
6. 要真的交辦，請建立**新的測試帳號**。測試服務會給一小時的 Pro 權限，不會扣訂閱費。不要輸入正式帳號或復原碼。前往「裝置」→「連結電腦」，開啟「允許交辦」，選「複製完整配對碼」。
7. 在 Mac 標題列選「連結手機」，貼上完整配對碼。核對帳號、專案完整路徑和可讀取專案的工具，再按「授權這個專案」。配對後可用兩端的 6 碼代號辨認連線。瀏覽器沒有這項授權。
8. 回手機「總覽」輸入需求，例如「幫我檢查說明文件裡的連結，先給我計畫」。若有多個連結，核對代號再交辦。一次處理一個目標。若選擇先規劃，請到電腦確認計畫。
9. 從 Mac 的手機連結按鈕中斷連線。關閉測試服務請按 Control+C。暫存資料庫會清除，下次請建立新帳號。已交給電腦的工作與專案紀錄仍在電腦上。需要停止工作時，請直接在電腦上確認。

**會用到哪些額度**　實際交辦可能消耗 AI 用戶端額度和本機運算資源。額度查不到時採保守上限，已用完的工具不列入派工。手機不能改用付費 API。金額用來估算工作量，服務商的實際計費以你自己的帳號與設定為準。

**資料範圍**　請勿分享配對碼，後半段是金鑰。手機加密需求與規劃選項，轉送期限為 30 秒。服務可讀到連線、時間、密文長度、進度和結果。逾期後無法再轉送，密文在電腦回報、後續同步或排程清理時移除。電腦解密並記錄目標，所選工具可能傳送內容給服務商。請勿輸入機密資料。

## 開發與重測

在專案根目錄準備 Rust、Python 3.11 以上、Node.js 22.22 以上、Flutter 和對應平台的 SDK。先執行 `(cd cloud && npm ci)` 及 `(cd mobile && flutter pub get)`。本機安裝檔使用獨立的 App 識別碼。下列指令不會送審或部署。

```sh
experiments/mobile/build-preview.sh          # mac、ios 或 android 可單獨建置
cargo build --locked -p aixlarity
(cd cloud && npm run check && npm test && node tests/mobile.mjs)
(cd mobile && flutter test --no-pub --dart-define=AIXLARITY_PANEL_COUNT=200 integration/composer_panel_test.dart)
python3 -B experiments/mobile/ios_smoke.py
python3 -B experiments/mobile/android_smoke.py --sdk "$ANDROID_HOME"
```

兩個模擬器測試請依序執行。要直接測試打包好的檔案，請在各項模擬器測試指令前加上 `AIXLARITY_TEST_PACKAGED=1`。先關閉手動開啟的測試服務，空出 61979。iOS 需要 Xcode、Ruby 的 xcodeproj 和可用的 iPhone 模擬器，`--device` 可指定型號。Android 需要 JDK、SDK 的 cmdline-tools/latest、adb、emulator 和 Android 35 映像檔，`--image` 可指定其他已安裝的測試映像檔。測試只建立及移除自己的模擬器。使用本機模擬模型及暫存 Git 專案，檢查自動執行、重新開啟、只規劃和原檔不變。

若用終端機配對，請從已信任的專案資料夾，使用這次建置的程式。請在提示出現後再輸入完整配對碼，避免寫入指令紀錄。

```sh
"/path/to/Aixlarity/target/release/aixlarity" mobile --allow-goals --server http://127.0.0.1:61979
```

## English

The macOS archive contains a copy of the staged app. Verify the local files with `shasum -a 256 -c SHA256SUMS` in `target/local-preview`.

This preview keeps the store build and your test installation separate. Run `啟動本機測試.command` from `target/local-preview` in this checkout, then open the Mac copy of Aixlarity Local. Choose a trusted Git project, preferably a sample. A signed-in client or explicitly configured local model is required.

Unzip the iOS simulator build and drag the app to an Apple silicon iPhone simulator. For Android, drag the debug APK to an emulator. Use `adb devices` to identify that emulator and replace the example ID in `adb -s emulator-5554 reverse tcp:61979 tcp:61979`. Remove that mapping with `adb -s emulator-5554 reverse --remove tcp:61979` when finished.

Try the offline draft first. To send a request, create a **new test account** for an hour of simulated Pro access. Never enter production credentials. Go to **Devices → Link desktop → Allow requests → Copy complete code**. On the Mac, choose **Link phone**, paste the code, verify the account, project path and tools, then choose **Allow this project**. Check the six-character reference on both devices. The browser cannot approve a link.

In **Overview**, enter a request and choose **Plan first** to pause before dispatch. Work runs in a copy. Only the computer can approve sensitive actions and apply the result. An actual run may use your client allowance or compute resources. The phone cannot switch to paid API billing. Unknown allowances use conservative estimates. Provider settings and charges still apply.

The pairing suffix is secret. The phone encrypts requests with a 30-second delivery window. The relay sees metadata and progress. Expired messages stop being delivered immediately. Acknowledgment, a later sync or scheduled cleanup removes ciphertext. The desktop saves the decrypted goal. Its chosen client may send content to a provider. Leave secrets out.

Disconnect on the Mac. Control+C discards the local database. Restarting requires a new account. Existing desktop work and records remain. Stop active work on the computer if needed.

To rebuild, install Rust, Python 3.11+, Node 22.22+, Flutter and platform SDKs, run `npm ci` in cloud and `flutter pub get` in mobile. Use the commands above from the project root. The build script also accepts `mac`, `ios` or `android`. Run native tests one at a time with port 61979 free. Prefix either native test with `AIXLARITY_TEST_PACKAGED=1` to verify the staged preview files directly. They create disposable simulators, a temporary repository, a synthetic model and store access. The iOS suite needs Xcode and the xcodeproj Ruby gem. Android uses cmdline-tools/latest, adb, emulator and an installed Android 35 image. No publishing or uploads.
