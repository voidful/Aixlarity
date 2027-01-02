# Aixlarity Android 封閉測試

[English](#english)

[手機版加入步驟與轉傳邀請](https://aixlarity.com/android/) · [English](https://aixlarity.com/en/android/)

1. 使用手機 Play 商店的 Google 帳號登入 [Aixlarity Android Test](https://groups.google.com/g/aixlarity-android-test/about?hl=zh-TW)，選「加入群組」。群組只用來設定參加資格，成員名單、成員信箱、討論與發文僅限擁有者存取。
2. 用同一個帳號開啟 [Google Play 測試頁](https://play.google.com/apps/testing/ai.aixlarity.mobile)，確認參加。看到已加入測試的訊息，才算完成。若看不到「Become a tester」，請先確認帳號，等 Google 同步群組資格後再試。
3. 在 Android 手機上從 [Google Play 安裝](https://play.google.com/store/apps/details?id=ai.aixlarity.mobile)。若方便，請連續保留測試資格至少 14 天並實際試用。可隨時回到測試頁退出，再離開群組。

這份指南適用第 7、8、9 版。第 8 版起可在首頁離線預覽分工，第 9 版更新台灣繁體中文用詞。免費版可以查看簡要進度，所有遠端操作（含暫停）都需要 Pro。第 5 版無法顯示免費版的簡要進度，請先更新或使用離線示範。看到 Pro 方案時，請核對月繳與年繳的當地價格，看到價格就停下來。[封閉測試也可能實際扣款](https://developer.android.com/google/play/billing/test)，請勿下單。

1. **先試離線示範。** 點「離線試用，不用登入」，展開 Studio Mac 的「派工預覽」。等候中的 3 項任務裡，1 項可派工、1 項要等前置任務整合、1 項和其他任務的檔案範圍重疊。點「暫停」並確認，已整合的任務會維持 8 項。回到上方點「重設」，再試「做完手邊工作再停」，已整合的任務會增為 11 項。
2. **配對電腦（選用）。** 依[連線說明](https://mobile.aixlarity.com/)建立免費帳號，妥善保存復原碼。請用下方的食譜示範試看同步進度，不會消耗模型額度。
3. **核對進度。** 免費版可連結一台電腦，查看連線狀態和一個目標的簡要進度，包括已整合的任務數、總數與百分比。請對照桌面上的數字，試著解除連結。解除連結後電腦上的工作仍會繼續。詳細狀態、派工預覽、預算和遠端操作需要 Pro，請在離線示範中練習暫停和繼續執行。
4. **留下回饋。** 開啟 [Android 回饋表](https://aixlarity.com/feedback/index.html?lang=zh-TW#surface=android&build=mobile-1.0.0-9)，核對實際安裝的版本。若未列出，請選「其他版本或不確定」。表單不會自動送出。
   - 只試過離線示範或食譜網站示範，請選「示範或教學練習」，紀錄留在本機，請勿寄送或公開張貼。
   - 試過連結自己的實際任務，即使配對失敗，也可以先預覽回覆，再決定要不要送出或下載 JSON 寄給客服。

加入、安裝或操作遇到問題，歡迎來信 [support@eric-lam.com](mailto:support@eric-lam.com)，說明哪一步與預期不同。請勿附上帳號、復原碼、配對碼、專案內容或完整紀錄。

### 用食譜示範連結手機

1. 在電腦的專案清單選「試試示範」，先別開始執行。若只從 DMG 安裝 Mac App，可將下列指令開頭的 `aixlarity` 換成 `"/Applications/Aixlarity.app/Contents/Helpers/aixlarity"`，路徑依實際安裝位置調整。
2. 在食譜網站示範選「分享」→「複製配對指令」（桌面版 0.24.1 以上）。在 Mac 或 Linux 的終端機執行 `cd "$HOME/Aixlarity/example"`，進入資料夾後再貼上指令並執行。舊版可先執行 `aixlarity goal list`，找到食譜網站示範的完整 ID，替換 `aixlarity mobile FULL_GOAL_ID` 裡的 `FULL_GOAL_ID` 後執行。若找不到示範，請停在這一步。
3. 在手機選「裝置」→「連結電腦」。在電腦輸入配對碼，核對兩邊的完整帳號相同才輸入 `yes`。保持終端機開啟，從電腦啟動示範。試完按 `Ctrl+C` 並確認連結已從手機移除。解除連結不會停止電腦上的工作。

## English

[Mobile instructions and shareable invitation](https://aixlarity.com/en/android/)

1. Sign in to [Aixlarity Android Test](https://groups.google.com/g/aixlarity-android-test/about?hl=en) with the Google account you use on your Android phone and choose “Join group”. The group provides test eligibility. Only the group owner can see the member list, member email addresses and conversations, or post messages.
2. Use the same account to [opt in on Google Play](https://play.google.com/apps/testing/ai.aixlarity.mobile). Check that Play confirms your enrollment. If “Become a tester” is missing, check your account and allow time for Google to sync group access.
3. [Install from Google Play](https://play.google.com/store/apps/details?id=ai.aixlarity.mobile). If possible, stay opted in for at least 14 consecutive days and try the app several times. To leave, opt out on the Play test page and leave the Google Group.

This guide covers 1.0.0 builds 7, 8 and 9. The offline workflow preview on the home screen is available from build 8. Build 9 updates Traditional Chinese (Taiwan) wording. Free shows basic progress. All remote controls, including pause, require Pro. Build 5 cannot display the free progress summary. Update or start with the offline demo. If Pro appears, check the local monthly and annual prices and stop there. [Closed tests can incur real charges](https://developer.android.com/google/play/billing/test). Please do not place an order.

1. **Start offline.** Choose **Try demo without signing in** and expand **Dispatch preview** under Studio Mac. Of the 3 waiting tickets, one is ready, one needs a prior ticket to be integrated and one would edit files already in use. Choose **Pause** and confirm. The integrated count stays at 8. Tap **Reset** at the top, then choose **Finish current work** and confirm. The count rises to 11.
2. **Pair a desktop (optional).** Follow the [setup guide](https://mobile.aixlarity.com/) and keep your recovery code private. Try the recipe demo below to watch progress without using model credits.
3. **Check progress.** Free covers one desktop link for one goal. See connectivity and basic progress, including integrated tickets, total tickets and the percentage complete. Compare with the desktop, then try unlinking. Work should continue on the desktop. Detailed status, dispatch, budgets and remote controls require Pro. Practice Pause and Resume in the offline demo.
4. **Share feedback.** Open the [Android feedback form](https://aixlarity.com/feedback/index.html?lang=en#surface=android&build=mobile-1.0.0-9). Check your installed build or select “Other version or not sure” if missing. Nothing is submitted automatically.
   - If you only tried the offline or recipe demo, select “Demo or tutorial”. Keep the results on your device. Please do not email or post them.
   - If you tried to pair your own real task, you can share that experience even if pairing failed. Review your answers and decide whether to submit them or download the JSON and email it to support.

For help joining, installing or using the app, tell [support@eric-lam.com](mailto:support@eric-lam.com) which step behaved differently than expected. Omit account details, recovery and pairing codes, project content and logs.

### Pair the recipe demo

1. In the desktop project list, choose **Try the demo**. Wait to start it until after pairing. If you installed just the Mac app from a DMG, replace the `aixlarity` command below with `"/Applications/Aixlarity.app/Contents/Helpers/aixlarity"`, adjusting for your installation path.
2. In the recipe demo on desktop 0.24.1 or later, choose **Share → Copy pairing command**. In a macOS or Linux terminal, run `cd "$HOME/Aixlarity/example"`. Once in the folder, paste and run the command. On older versions, run `aixlarity goal list` in the folder, then run `aixlarity mobile FULL_GOAL_ID` with the recipe demo’s full goal ID. Stop if you cannot find the demo.
3. Select **Devices** → **Link desktop** on the phone. Enter the pairing code on the desktop. Type `yes` only if the full account IDs match. Keep the terminal open and start the demo from the desktop. When done, press `Ctrl+C` and check that the link disappears from the phone. Unlinking leaves desktop work running.
