# Changelog

All notable changes to Aixlarity are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.27.0] — 2027-01-02

### 規劃決策與驗收

- 在確認計畫或驗收成果時，按「檢視規劃決策」，查看採用的做法、考慮過的選項、選擇理由、影響範圍和復原難度。
- 從協作說明對照每項任務的規劃決策、檢查與互審紀錄。終端機的 `aixlarity goal explain` 也能查閱。

### Planning decisions and verification

- Open **Review planning decisions** while reviewing a plan or result to see the chosen approach, an alternative, the rationale, the impact and the reversibility.
- Follow each task from its planning decision to its checks and peer review in the team report or with `aixlarity goal explain`.

## [0.26.3] — 2027-01-02

### 台灣繁體中文介面

- 依台灣用語指南重新校對官網、桌面版、終端機與安裝流程，統一任務狀態、操作提示與服務商用詞。Mac 原生視窗使用「檔案夾」等系統用語。

### Traditional Chinese (Taiwan)

- Reviewed the website, desktop app, CLI, and installers for consistent task status, action labels, and provider descriptions. The native Mac window uses macOS terminology.

## [0.26.2] — 2027-01-02

### 台灣繁體中文介面

- 桌面版、網頁版與終端機統一使用「任務」，並以「項」計數。派工、進度與審查說明採用和官網一致的用詞。

### Traditional Chinese (Taiwan)

- Updated the Traditional Chinese (Taiwan) task, dispatch, progress and review wording in the desktop app, browser workspace and CLI to match the website.

## [0.26.0] — 2027-01-02

### 輸入需求，讓代理分工

- 桌面與網頁版會先檢查已登入的 AI 工具、剩餘額度、處理器與磁碟空間，再選一位代理規劃。預設用用戶端額度或設定好的本機模型。需要用 API 時，可切換計費來源並調整各家上限。
- 勾選「先看計畫」，或在需求裡寫明「等我確認」。計畫完成後會停下來，等你確認才派工。成果先整合到副本，由你決定是否套用到原專案。
- 派工前會檢查常見的無效驗收指令，例如一律回傳成功。驗收時可從變更內容查閱檔案的驗證紀錄，找到最後修改該檔案的任務。
- 官網可用範例預覽分工。桌面與手機的本機測試環境提供 [專案交辦預覽](experiments/mobile/README.md)。

### Describe a goal and let the agents divide the work

- The desktop and browser workspace checks signed-in tools, quota, CPU and free disk space before choosing a planner. It starts with client quota or a configured local model. Select API billing to use an API and adjust provider limits.
- Select **Plan first** or ask Aixlarity to wait for your confirmation. Review the plan before dispatch and decide whether to apply the integrated results to your project.
- The planner checks for common validation mistakes such as commands that always exit successfully. Open a file’s verification history from its diff to see which ticket edited it last and what was checked.
- Try automatic allocation using an example on the website. The desktop and mobile local test environment includes a [project request preview](experiments/mobile/README.md).

## [0.25.0] — 2026-12-29

### 在桌面版分享遇到的問題

- 從首頁或「快速鍵與設定」開啟「使用分析」，可以告訴我們哪一步遇到問題、希望先改善什麼。按「確認送出」才會傳送答案。
- [桌面版使用分析](https://aixlarity.com/faq/#desktop-analytics)預設關閉。同意只對目前的視窗有效，最長 24 小時，隨時可以關閉。開啟後會統計操作類別和結果，不含專案名稱、指令或錯誤訊息。官網另行徵求同意，手機版維持原狀。
- [離線報表](https://github.com/voidful/Aixlarity/tree/app-v0.25.0/experiments/analytics)分開呈現官網與桌面版的操作、卡關、重試成功和主動回覆。

### Share a problem from the desktop app

- Open **Usage analytics** on the home screen or under **Keys and settings** to tell us where you got stuck and what to improve first. Only **Confirm and send** shares your choices.
- [Desktop analytics](https://aixlarity.com/en/faq/#desktop-analytics) is off by default. Allow it for one window for up to 24 hours and turn it off at any time. It counts action categories and outcomes without project names, commands or error messages. The website asks separately. The mobile app is unchanged.
- The [offline report](https://github.com/voidful/Aixlarity/tree/app-v0.25.0/experiments/analytics) separates website and desktop attempts, obstacles, recoveries and voluntary answers.

## [0.24.1] — 2026-12-29

### 手機配對與瀏覽器分享

- 切換目標後，分享視窗會收起上一個目標的唯讀連結和 QR Code。已送出的連結仍指向原本的目標，可隨時撤銷。
- 在目標選「分享」→「複製配對指令」，到專案資料夾的終端機執行。指令會帶入完整目標 ID，不含配對碼，也不會開啟遠端繼續執行的權限。[查看手機配對步驟](https://aixlarity.com/many-agents/#mobile)
- 瀏覽器的「完整操作連結」與「唯讀分享連結」會標示權限。完整操作連結可以核准指令，只限自己的裝置使用。
- 手機版 1.0.0 第 7 版修正註冊頁的方案說明。免費版可連結一台電腦，查看簡要進度。詳細狀態及所有遠端操作（含暫停）都需要 Pro。Android 已開放[封閉測試](https://aixlarity.com/android/)，iOS 已送審。

### Phone pairing and browser links

- Switching goals clears the previous goal’s read-only link and QR code from the share panel. Existing links still open the original goal until revoked or the server exits.
- Choose **Share → Copy pairing command** and run it in a terminal in the project folder. The command includes the full goal ID, omits the pairing code and leaves remote resume disabled. [Pair a phone](https://aixlarity.com/en/many-agents/#mobile)
- Browser links now show their access level next to the QR code. Keep full control links on your own devices because they can approve commands.
- Mobile 1.0.0 build 7 corrects the signup text. Free shows basic progress for one linked desktop. Detailed status and all remote controls, including pause, require Pro. Android is in [closed testing](https://aixlarity.com/en/android/). The iOS build was submitted for review.

## [0.24.0] — 2026-12-29

### 協作說明與待辦搜尋

- 在[茶飲訂單](https://aixlarity.com/try/#shop)展開「協作說明」。先重試小計，再試一次先處理授權，比較兩次的整合順序，看看哪些檢查可以沿用。
- 在[協作說明](https://aixlarity.com/many-agents/#team-report)點選檔案，追查哪些代理改過它、哪一步曾經失敗、誰做了互審，以及哪些檢查沿用先前結果。使用者確認和互審通過分開計算。
- 用 `aixlarity goal explain GOAL_ID` 查看相同紀錄。加上 `--ticket TICKET_ID` 可查單張工單。加上 `--require-checks` 後，只要還有工單尚未整合或缺少必要紀錄，結束碼就是 3。查詢不會重跑測試或修改專案。
- 從[找待辦](https://aixlarity.com/many-agents/#requests)搜尋、排序，挑出同一組中要處理的工單。若待辦已變動，先重新整理再確認。
- 兩個視窗編輯同一張工單時，保留未儲存的草稿，逐項比對衝突。儲存並重新開始、批次移除或重試前，會核對工單和待處理的紀錄。
- 手機版 1.0.0 第 6 版可免費連結一個目標，查看簡要進度。[Pro](https://aixlarity.com/faq/#pro) 最多同時連結五個目標，可查看詳細狀態及遠端操作。Android 第 6 版已開放[封閉測試](https://aixlarity.com/android/)。手機訂閱不含模型用量。

### Team report and request search

- Open Team report in the [tea order](https://aixlarity.com/en/try/#shop). Retry the subtotal first, then start over and answer the request first. Compare the integration order and which checks ran again.
- Open the [Team report](https://aixlarity.com/en/many-agents/#team-report) to follow a file through tickets, past failures, review and integration. Separate fresh checks from reused results, and owner confirmation from peer approval.
- Run `aixlarity goal explain GOAL_ID` to inspect the same records. Use `--ticket TICKET_ID` for one ticket. With `--require-checks`, unfinished work or missing required evidence produces exit code 3. This read-only command leaves the project and tests alone.
- [Find a request](https://aixlarity.com/en/many-agents/#requests) within a group, sort the list and select just one ticket. Refresh changed requests before you answer.
- Keep drafts when two windows edit the same ticket. Resolve conflicts field by field. Saving with a restart, bulk removal and retries now check the versions or failures you reviewed.
- Mobile 1.0.0 build 6 includes one free connection with basic progress. [Pro](https://aixlarity.com/en/faq/#pro) adds detailed status and remote controls for up to five connections. Android build 6 is in [closed testing](https://aixlarity.com/en/android/). Model use is separate.

## [0.23.0] — 2026-12-28

### 查看新增變更

- 其他代理還在工作時，可先[查看已整合的成果](https://aixlarity.com/many-agents/#result-review)。新工單完成整合時，畫面會保留正在讀的檔案和位置。按「查看新增變更」即可比較兩版，查看修改各檔案的工單。
- 修正另一個視窗更新成果後，套用或推送可能連同後來的修改一起送出的問題。現在會核對畫面上的版本，若成果已更新，這次操作就會停止。切換專案後，較晚收到的工單回報也不會蓋過目前的畫面。
- 推送前會再核對目的地，即使前後顯示的名稱相同也能分辨。訪客無法取得推送位置。
- 大型成果改為逐檔預覽，保留檔名、完整增減行數和執行權限變更。可用 `aixlarity goal ticket TICKET_ID --goal GOAL_ID --diff` 查看單張工單的完整文字差異。
- 命令列可用 `aixlarity goal diff --json` 取得完整目標 ID 與版本，用 `goal diff GOAL_ID --since REVISION` 比較變更。在 `goal accept` 或 `goal push` 加上完整目標 ID 和 `--revision REVISION`，就能指定核對過的版本。
- [免安裝練習](https://aixlarity.com/try/#shop)提供六個專案。先開啟成果，再處理一張工單，比較哪些檔案有變動。練習不會使用模型額度。

### Review new changes

- [Preview integrated work](https://aixlarity.com/en/many-agents/#result-review) while other agents continue. Keep your place in a file, see how many tickets finished, then compare the new changes and their contributing tickets.
- Fixed a race that could apply or send newer work from another window. A version mismatch now stops the operation. Delayed ticket reports from a previous project cannot replace the current view.
- A changed push destination stops a send even if the visible name is unchanged. Guest views omit the push destination.
- Large previews keep each file separate and show its full line totals and changes to execute permissions. Use `aixlarity goal ticket TICKET_ID --goal GOAL_ID --diff` for a ticket’s complete text diff.
- Use `aixlarity goal diff --json` to get the full goal ID and revision. Compare with `goal diff GOAL_ID --since REVISION`. Add the full ID and `--revision REVISION` to `goal accept` or `goal push` to require the version you reviewed.
- Try the comparison on [six practice projects](https://aixlarity.com/en/try/#shop) in your browser without using model credits.

## [0.22.1] — 2026-12-28

### 跨裝置查看等候時間

- 手機瀏覽器和執行電腦的時間不同時，[跨專案清單](https://aixlarity.com/many-agents/#activity)仍會顯示正確的等候時間。連線中斷時，清單會停在最後一次成功更新的時間。
- 規劃耗時、預估剩餘時間、最近的整合紀錄與「互相監督」的 24 小時統計也改用執行電腦的時間。
- 代理超過 3 分鐘沒回報時，畫面會分別標示未讀進度和距離最近一次回報的時間。選「協作」中的「最久沒更新」或執行 `aixlarity goal list --quiet-agents` 查看。

### Check wait times across devices

- [Waits across projects](https://aixlarity.com/en/many-agents/#activity) now use the host computer’s clock, even if a phone is ahead or behind. A disconnected overview stays at its last successful update.
- Planning durations, time remaining, recent integrations and the 24-hour supervision window also use the host clock.
- Unread changes and long gaps have separate labels. Choose **Team → Longest gap** or run `aixlarity goal list --quiet-agents` to find active tickets that have gone over three minutes without an update.

## [0.22.0] — 2026-12-28

### 找出最久沒更新的工單

- 執行或互審超過 3 分鐘沒新動態時，點選上方提示，直接到 [**協作**](https://aixlarity.com/many-agents/#activity) 查看工單 ID、最近一次動態和本回合時限。也能按 **G**，找出其他目標中有相同情況的工單。
- 互審現在會更新本回合的活動時間。畫面不會顯示審查代理的原始操作紀錄。手機瀏覽器以執行電腦的時間為準，避免兩台裝置的時鐘不同而誤判。
- 在專案中執行 `aixlarity goal list --quiet-agents`，再用 `aixlarity goal status GOAL_ID --activity` 查看個別目標。編譯或互審可能需要一段時間。提示不會自動重試、停工或核准。

### Find active tickets with long gaps

- When an agent or reviewer goes over 3 minutes without an update, use the shortcut to open [**Team**](https://aixlarity.com/en/many-agents/#activity). See the ticket ID, last update and time left in the turn. Press **G** to check other goals.
- Review activity now refreshes the clock for the current turn. Review logs stay private. The remote display uses the host’s clock even if the viewing device is ahead.
- Run `aixlarity goal list --quiet-agents` in a project, then `aixlarity goal status GOAL_ID --activity`. A build or review may still be running. The indicator never retries work, stops an agent or grants approval.

## [0.21.0] — 2026-12-28

### 在進度回顧中搜尋工單

- 按 **G**，選 **未讀進度** 和 [**交接曾遭攔截**](https://aixlarity.com/many-agents/#recap-search)，找出哪些專案有交接紀錄需要查看。回顧會區分一般交接與互審交接，顯示次數，不顯示遭攔截的原文。
- 回顧超過 12 張工單時，可用名稱、ID 或目前負責的代理搜尋。即使還沒展開清單，也能找到同名工單並核對 ID。按 **Enter** 移到搜尋結果，再按一次才開啟。
- 畫面會說明標示為已讀的範圍。即使只顯示部分結果，已讀位置仍涵蓋這一整批動態，不會核准請求或套用成果。
- 不用安裝也能[試看三個專案的新進度](https://aixlarity.com/try/#catch-up)。

### Find a ticket in a recap

- Press **G** and filter **Unread progress** by [**Had blocked handoffs**](https://aixlarity.com/en/many-agents/#recap-search). See separate counts for handoffs blocked during peer review. The recap leaves out the withheld text.
- Search a recap of more than 12 tickets by title, ID or current agent, including rows you have yet to expand. Check the ID of a same-titled ticket. **Enter** focuses a result, then a second press opens it.
- The footer explains which tickets will be marked as read. The whole snapshot is covered, even when filtered. Approvals and acceptance remain separate.
- [Try it with three projects](https://aixlarity.com/en/try/#catch-up) in your browser.

## [0.20.0] — 2026-12-28

### 跨專案查看未讀進度

- 按 **G**，選[**未讀進度**](https://aixlarity.com/many-agents/#unread)，就能找出哪些目標有新動態。依互審、整合或失敗紀錄篩選，點選目標直接查看進度回顧。
- **失敗或中斷後已整合**會列出這段期間內曾經卡住、後來通過檢查並整合的工單。同一張工單重試多次也只算一張。
- 在目前專案執行 `aixlarity goal list --unread` 和 `aixlarity goal recap --goal GOAL_ID`。看完後可加上 `--through N --mark-read`，只標示到指定序號。已讀位置由擁有者的視窗和終端機共用，不會核准指令或套用成果。

### Catch up across projects

- Press **G** and choose [**Unread progress**](https://aixlarity.com/en/many-agents/#unread) to find active goals with new ticket activity. Filter by peer reviews, integrations or setbacks and open a goal directly in **Catch up**.
- **Integrated after a setback** finds tickets that failed or were interrupted and then integrated during the unread period. Multiple retries count as one ticket.
- Run `aixlarity goal list --unread` and `aixlarity goal recap --goal GOAL_ID` in your project. Add `--through N --mark-read` to acknowledge through a specific record. Your windows and terminal share the position. Marking a recap as read never approves a request or applies changes.

## [0.19.0] — 2026-12-27

### 跨專案追蹤待核對的修正

- 按 **G**，在**等你處理**裡選**成果需要修正**，就能看出[哪些專案已經有修正成果](https://aixlarity.com/many-agents/#corrections)。同一張工單上的兩則指示可以分別核對，還在執行的修正不會單獨觸發待辦。
- 點選目標，先看已整合的修正，逐項比較原本和修正後的變更。另一個視窗或命令列更新核對結果後，回到目標就能看到新進度。讀不到核對紀錄時，其他授權請求仍會顯示。
- 在終端機用 `aixlarity goal deliveries --issues --goal GOAL_ID` 查看各則指示的進度。加上 `--json` 取得分類數量，報表不包含指示原文。
- 在共用儲存空間恢復工作時，若 Git 因找不到路徑而無法建立合併用的暫存檔，會用相同的版本重算一次。代理和工單檢查都不會因此重跑。若仍然失敗，就暫停並顯示原因。

### Track corrections across projects

- Press **G**, open **Needs you** and filter by **Changes requested** to [find fixes ready to verify](https://aixlarity.com/en/many-agents/#corrections). Two instructions on the same ticket can have different outcomes. A fix still in progress does not require a decision on its own.
- Open a goal to compare the original and corrected changes, starting with integrated fixes. The active view picks up decisions made in another window or the CLI. If a check record is unreadable, other pending approvals remain visible.
- Run `aixlarity goal deliveries --issues --goal GOAL_ID` for a breakdown by instruction. Add `--json` for counts by status. The report omits the instruction text.
- Recovery retries a Git merge calculation once if temporary file creation reports a missing path. The same commits are used. This does not repeat an agent turn or a ticket check. Persistent errors still pause the goal with a reason.

## [0.18.0] — 2026-12-27

### 用同一項任務比較協作工具

- 下載[離線紀錄表](https://aixlarity.com/participate/#compare)，在兩次試用前先訂好時間、費用與驗收條件。分別記下哪一步需要介入、能否看出各代理在做什麼，以及結果是否符合預期。這份紀錄由你保管。
- 想分享這次經驗，在目標畫面點選 **?** 裡的**分享實際使用經驗**，或執行 `aixlarity feedback` 取得連結。表單只預填介面和版本。遇到困難或中途放棄也歡迎回饋。
- [主辦人](https://github.com/voidful/Aixlarity/tree/main/experiments/feedback)可用 `--summary zh-TW` 查看已核對的回覆。摘要會列出有多少人看不清楚進度、不確定何時需要介入，或未能開始、中途停止。真人參與人數與自動測試分開計算。

### Compare two tools on the same task

- Set common time, cost and acceptance criteria in the [offline worksheet](https://aixlarity.com/en/participate/#compare). Record how easy it was to see what each agent was doing and when you had to step in. Keep the sheet private.
- To share your experience, open **?** in a goal and choose **Share feedback about a task**, or run `aixlarity feedback` for the link. Only the interface and build can be prefilled. Unfinished tasks are welcome.
- [Study organizers](https://github.com/voidful/Aixlarity/tree/main/experiments/feedback) can use `--summary en` to see how many verified participants struggled to follow progress, recognize when to intervene or finish a task. Automated scenarios are counted separately.

## [0.17.0] — 2026-12-27

### 把需要修正的成果交給代理，再核對一次

- 在「指示追蹤」標記「需要修正」後，可以直接[建立修正工單草稿](https://aixlarity.com/many-agents/#follow-up)。原工單會列為前置工單。請另填工作內容、可修改的檔案和檢查方式。儲存後先暫緩，你決定何時開始。
- 多張工單同時暫緩時，選取其中一張就能單獨解除暫緩。若另一個視窗已改過核對結果或建立同一張修正工單，系統會保留你填的內容，讓你重新確認。
- 兩張工單整合後可對照各自的變更與檢查結果。代理完成工作後，提醒會保留到你更新核對結果。選「仍需修正」可再開一張工單。命令列請見 `aixlarity goal follow-up --help`。

### Follow a correction through to verification

- After marking an integrated change as needing work, [draft a follow-up](https://aixlarity.com/en/many-agents/#follow-up). The original ticket is a required dependency. Specify fresh instructions, permissions and checks. The new ticket starts on hold.
- Release one selected ticket while leaving others on hold. If another window changed the assessment or already created the same correction, the form preserves your draft.
- Compare both commits and their checks. The reminder stays until you update the assessment. Confirm the correction or request another one. See `aixlarity goal follow-up --help` for the terminal workflow.

## [0.16.0] — 2026-12-27

### 哪個專案最需要你？

- 按 G 開啟[其他目標](https://aixlarity.com/many-agents/#overview)，選「等你處理」。可以依待辦原因篩選，先看影響最多後續工單的請求，也能改看等待最久的。其他代理的進度不會重設等待時間。
- 點選目標會帶你查看對應的請求。同組有多張工單時，預設只勾選依排序找到的第一張。若別的視窗已回覆，或無法確定是哪一組，畫面會提醒你重新確認。查看清單不會代替你核准指令。
- 命令列用 `aixlarity goal list --needs-you` 查看目前專案。加上 `--oldest-first` 就能優先查看等待最久的請求。摘要不包含工單標題、指令或失敗詳情。

### Find the oldest request across projects

- Press G for [Other goals](https://aixlarity.com/en/many-agents/#overview), then choose Needs you. Filter by reason and rank by downstream impact or waiting time. Activity on other tickets leaves the original wait intact.
- Select a goal to inspect the matching request. Within a group, only the first ticket by your sort order is selected. If the request changed or several groups match, review the current list. Opening a request leaves permissions unchanged.
- Use `aixlarity goal list --needs-you --oldest-first` in the current project. Add `--json` for summaries and unreadable goal IDs. Ticket titles, commands and failure details stay out of this list.

## [0.15.0] — 2026-12-27

### 哪些工單真的照做了？

- 在「指示追蹤」選[核對成果](https://aixlarity.com/many-agents/#check-instruction)，對照指示、工單檢查結果與整合當下的變更。你可以記下「符合指示」或「需要修正」。套用前，點選提醒就能回到那則指示。
- 核對結果保存在執行目標的電腦上。其他視窗若已更新，先重新查看才能修改。核對不會啟動代理、核准指令或套用成果。唯讀訪客無法查看核對紀錄。
- 修正工單詳情誤列後來指示的問題。工單若在補充指示送出前就已完成，詳情和追蹤頁都會排除這則指示。
- 官網練習頁的等待路徑在窄螢幕也能顯示完整工單名稱。私下送出回饋時，若服務明確拒收，可直接下載原本的回覆。若連線中斷，先保留撤回碼，再重送同一份回覆。

### Check each change against your instruction

- Open [Compare changes](https://aixlarity.com/en/many-agents/#check-instruction) in Track instructions. Compare the exact integrated change with your words and the ticket’s checks. Mark it as matching or needing changes. A reminder on the result takes you back to flagged work.
- Owner devices share checks on the computer running the goal. A stale window cannot overwrite a newer decision. Recording a check never starts agents, approves commands or applies work. Guest links cannot retrieve assessments.
- Ticket details now exclude broadcasts sent after that ticket finished. Use `aixlarity goal deliveries --note NUMBER --patch TICKET` and `aixlarity goal check-instruction --help` from the terminal.
- On the practice page, long ticket names wrap on narrow screens. The feedback form offers the original JSON after a definite refusal. If delivery is uncertain, keep your withdrawal code and retry the same response.

## [0.14.0] — 2026-12-27

### 多代理協作平台

- 桌面版、瀏覽器和命令列共用同一套協作功能。保留目標模式、額度分配、模型互審、指示追蹤、手機配對和用自己的編輯器開啟成果。
- 移除舊版編輯器及其專用的 `aixlarity serve`。請用 `aixlarity app` 開啟桌面版，或用 `aixlarity ui` 在瀏覽器操作。
- 在共用網路磁碟上，刪除目標或清理中斷的草稿時，先移開舊目錄，避免碰到同名的新目標。多個視窗同時標記進度為已讀時，也能減少等待。

### 哪些代理收到指示？

- 在「等你處理」旁開啟[指示追蹤](https://aixlarity.com/many-agents/#deliveries)。選一則指示，就能查各張工單的交付狀態，找出還在等你處理的工作。
- 可搜尋工單、代理或模型，並在確認後一次收回同一則指示。已執行的操作會保留。命令列可用 `aixlarity goal deliveries --json`。訪客連結無法查閱。
- 設計參考 [DeskFleet 的共用訊息佇列](https://github.com/yet-another-ai/deskfleet/blob/66f1273096b0497f27931e57eb2710ac537f9fb6/docs/content/guide/agents.md#share-a-session-with-your-team)。Aixlarity 依每張工單的執行紀錄顯示狀態，代理是否照做仍須核對成果。

### 先檢查回覆，再交給下一位代理

- 開啟「互相監督」裡的「交接防護」，試試夾帶指令、模型拒絕和重複紀錄。命令列可用 `aixlarity handoff --json`。兩者預設都只用內建規則。
- 內建子代理在獨立的 Git 工作目錄作業。套用變更前，逐份核對摘要，再檢查合併的內容。發現疑慮時保留原因並停止交接，拒答不會自動換模型重試。
- 目標模式在驗收前就會檢查工單新增的文字。即使沒指定複查代理，也會停下有疑慮的工單。重新開啟工作階段時，被攔下的內容不會再送給模型。
- 可以選用本機模型判斷回覆是否切題。模型可能誤判，逾時或回覆格式不符會暫停交接。[交接防護使用說明](https://aixlarity.com/supervision/#handoff)

### 保護規則少了一行，也能提醒你

- 跨服務商互相監督會核對規則檔移除的常見限制。把「請勿刪除資料」換成無關的說明時，會標出原本的行號，等你確認。
- 貼上變更時，會參考前後文，找出藏在多行註解裡的指令。減少範本還原說明和預設關閉的測試選項造成的誤報。
- 分批讀取 Git 檔案，減少大型專案的等待時間。仍會標出無法完整檢查的檔案。
- [互相監督使用說明](https://aixlarity.com/supervision/) · [分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW#surface=desktop&build=app-v0.14.0)

### Multi-agent collaboration

- The desktop app, browser and CLI share goal scheduling, quotas, peer review and instruction tracking. Phone pairing and opening results in your own editor are still available.
- Retired the bundled editor and its dedicated `aixlarity serve` transport. Open the desktop with `aixlarity app` or the browser workspace with `aixlarity ui`.
- On network filesystems, deleting goals and cleaning up interrupted drafts now detaches the old directory before freeing the name. Concurrent updates to the last read position spend less time waiting for locks.

### Track instructions across tickets

- Open [Track instructions](https://aixlarity.com/en/many-agents/#deliveries) next to **Needs you**. Choose a message, check delivery and find tickets that need a decision.
- Search by ticket, agent or model. Confirm a withdrawal to take back one instruction for all its recipients. Actions already taken remain in place. The owner can also use `aixlarity goal deliveries --json`.
- Inspired by [DeskFleet’s shared backlog](https://github.com/yet-another-ai/deskfleet/blob/66f1273096b0497f27931e57eb2710ac537f9fb6/docs/content/guide/agents.md#share-a-session-with-your-team). The journal shows delivery. Check the actual changes to see whether the agent followed the instruction.

### Check replies before handoff

- Try hidden instructions, refusals and long logs in **Mutual supervision → Handoff guard** or pipe a reply to `aixlarity handoff --json`. Both demos default to offline rules.
- Built-in delegates need separate Git worktrees. Summaries are checked individually and together before applying patches. A refusal stops the handoff without switching models.
- Goal mode checks added text before running ticket checks and parks affected tickets even without a peer reviewer. Blocked turns are withheld on replay.
- Optionally check relevance with a local model. It can make mistakes. Timeouts and malformed replies stop the handoff. [Handoff guide](https://aixlarity.com/en/supervision/#handoff)

### Spot a missing safeguard in a longer rule file

- Supervised reviews point to the original line when a common safeguard such as “Do not delete records” is replaced by an unrelated instruction.
- Pasted diffs use context to spot instructions inside multi-line comments. Template reset notes and labels for disabled test options trigger fewer false alarms.
- Git reads run in batches for large reviews. Files that could not be inspected still appear in the report.
- [Guide](https://aixlarity.com/en/supervision/) · [Share a real task](https://aixlarity.com/feedback/index.html?lang=en#surface=desktop&build=app-v0.14.0)

## [0.13.0] — 2026-12-27

### 跨服務商互相監督

- 在桌面版開啟「互相監督」，按「模擬一次異常」，找出三筆消失的訂單和一項永遠會通過的測試。離線示範不需要帳號或金鑰。
- 規劃目標時選擇審查代理，再勾選「跨服務商互相監督」，或使用 `--reviewer codex --supervise`。指定的模型和工具回報不符時，工單會暫停。沒有回報名稱的工具會標示為「未回報」。
- 即使審查代理同意，本機檢查發現的高風險變更仍會等你決定。可以要求修改，或核對實際差異後僅同意這個版本。補充指示或重新檢查後，舊的確認指令就會失效。
- `aixlarity audit .` 在本機檢查代理規則、資料刪除、停用測試與移除驗證。要交給不同服務商複查時，先核對片段再決定是否送出。
- `aixlarity canary` 預設使用離線示範。可另選服務商執行檢測，查看回報模型、一般問題拒答、答題表現、回應時間與輸出長度。可匯出 Markdown 或 JSON 報告。實際呼叫模型可能產生費用。單次檢測無法證實服務商更換模型。
- [互相監督使用說明](https://aixlarity.com/supervision/) · [驗證方式](https://github.com/voidful/Aixlarity/blob/app-v0.13.0/experiments/desktop/README.md) · [分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW#surface=desktop&build=app-v0.13.0)

### Mutual supervision across providers

- Open **Mutual supervision** and choose **Simulate an incident** to investigate three missing orders and a test that always passes. The demo runs offline without an account.
- Choose a reviewer and enable **Mutual supervision across providers** when planning a goal, or use `--reviewer codex --supervise`. A reported model mismatch pauses the ticket. The app indicates when a tool supplies no model name.
- Even if the reviewer approves, a high-risk change waits for your decision. Request revisions or inspect the diff and allow just that version. A recheck or new instructions invalidate the previous confirmation.
- `aixlarity audit .` checks local instructions, record loss, disabled tests and removed validation. Review the excerpts before requesting an independent opinion.
- `aixlarity canary` defaults to an offline example. Select a provider to compare reported models, possible false refusals, answers, latency and output length. Export Markdown or JSON. Live requests can cost money. An anomaly alone cannot establish hidden model routing.
- [Guide](https://aixlarity.com/en/supervision/) · [Test methods](https://github.com/voidful/Aixlarity/blob/app-v0.13.0/experiments/desktop/README.md) · [Share a real task](https://aixlarity.com/feedback/index.html?lang=en#surface=desktop&build=app-v0.13.0)

## [0.12.1] — 2026-12-27

### 貼上工單後，直接跳到出錯的那一行

- 在桌面版貼上 JSON 格式的工單時，若格式有誤，可保留原文並選取出錯的那一行。即使內容有中文或表情符號，也會選到完整的一行。
- 修正前置工單、驗收條件或檔案路徑時，桌面版和命令列會顯示相同的繁體中文提示。識別碼和路徑保留原樣，`--json` 和 `--jsonl` 也保留原始錯誤。
- 匯入工單時會顯示進度，避免重複送出。在不同視窗建立同名目標時，每個目標都有獨立的資料夾和執行紀錄。
- 較早的 Linux 編輯器版補上繁中選單及啟動提示。從本次原始碼建置的 Debian 安裝及移除腳本會保留其他程式的同名指令，也不會更動 Microsoft 的套件來源。這次更新沒有重新發布舊編輯器的安裝檔。
- [修正工單](https://aixlarity.com/many-agents/#import) · [免安裝體驗](https://aixlarity.com/try/#shop) · [分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW#surface=desktop&build=app-v0.12.1)

### Fix a pasted plan in place

- Choose the line reported by the JSON parser without losing the draft. The desktop editor selects the whole line even when it contains Chinese text or emoji.
- Desktop and CLI diagnostics in Traditional Chinese explain missing prerequisites, checks and invalid paths. Ticket IDs, paths and errors in `--json` or `--jsonl` stay intact.
- The form shows when it is checking a plan and prevents duplicate submissions. Goals created in different windows keep separate folders and histories, even when their titles match.
- The earlier Linux editor now has Taiwan Traditional Chinese menus and launch prompts. Its Debian hooks preserve existing commands and leave Microsoft package sources untouched. These source changes apply to new builds of that editor. The historical editor download is unchanged.
- [Import guide](https://aixlarity.com/en/many-agents/#import) · [Try the exercise](https://aixlarity.com/en/try/#shop) · [Share a real task](https://aixlarity.com/feedback/index.html?lang=en#surface=desktop&build=app-v0.12.1)

## [0.12.0] — 2026-12-27

### 哪幾張工單在等同一件事？

- 在**協作**開啟**等待總覽**，查看哪些工單正在等其他工單。同一張工單即使有多個等待原因，總數也只算一次。
- 選**查看等待中的工單**，再按**查看路徑**，就能查出要先完成哪些工作。超過 12 張時可用工單名稱或 ID 搜尋。另一個視窗處理請求後，清單會跟著更新。
- 查看路徑不會核准請求、啟動代理或標示為已讀。唯讀訪客會看到哪些事要等擁有者處理。
- 終端機可執行 `aixlarity goal waits`。加上 `--source 工單ID` 查看受影響的工單，或加上 `--json` 取得完整清單。
- [免安裝練習](https://aixlarity.com/try/#shop) · [操作說明](https://aixlarity.com/many-agents/#wait-overview) · [分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW#surface=desktop&build=app-v0.12.0)

### See which tickets are waiting on the same work

- Open **Wait overview** in **Team**. The total counts each waiting ticket once, even when it needs several sources.
- Select **Show waiting tickets** and **Show path** to follow a dependency. Search lists longer than 12 tickets by title or ID. The list updates when another window handles a request.
- Inspecting a path never approves a request, starts an agent or marks activity as read. Guest views indicate which decisions belong to the owner.
- Run `aixlarity goal waits` in a terminal. Add `--source TICKET_ID` for affected tickets or `--json` for the full list.
- [Try it in the online shop](https://aixlarity.com/en/try/#shop) · [Guide](https://aixlarity.com/en/many-agents/#wait-overview) · [Share a real task](https://aixlarity.com/feedback/index.html?lang=en#surface=desktop&build=app-v0.12.0)

## [0.11.0] — 2026-12-27

### 先看哪些工單會等，再調整額度

- 在目標模式展開**調整各家額度**。輸入預算或代理數後，就能試算下一批派工。即使派工張數相同，也能看出哪張工單會改派、開始或等候。點工單可查看詳情，按**套用額度**才會變更設定。
- 若其他視窗先調整了額度，桌面版會保留你的輸入。可重新試算，沿用其他視窗更新過、你沒改動的欄位。
- 時間軸會考慮各家可用名額、預算、用量恢復時間和模型互審。若部分工單還無法排入時程，剩餘時間會標示「未定」。
- 命令列支援 `aixlarity goal quotas --preview`。試算不會啟動代理。金額依 API 價格估算，訂閱方案的實際用量請向各家服務商確認。
- [免安裝試算](https://aixlarity.com/try/#allocation) · [操作說明](https://aixlarity.com/many-agents/#allocation) · [分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW#surface=desktop&build=app-v0.11.0)

### Preview the next batch before changing limits

- In Goal mode, open **Adjust allocation**. Edit a spending limit or agent count to see which tickets would start, wait or move, even when the batch size stays the same. Inspect a ticket and press **Apply limits** when ready.
- If another window changed the limits, compare again. Keep your edits and use the latest values for untouched fields.
- The timeline now accounts for program budgets, seats, cooldowns and peer review. The finish estimate is withheld when some work cannot be scheduled.
- The CLI supports `aixlarity goal quotas --preview`. A preview starts no agents. Budget estimates use API pricing. Check the provider for actual plan usage.
- [Try the checkout exercise](https://aixlarity.com/en/try/#allocation) · [Guide](https://aixlarity.com/en/many-agents/#allocation) · [Share a real experience](https://aixlarity.com/feedback/index.html?lang=en#surface=desktop&build=app-v0.11.0)

## [0.10.0] — 2026-12-27

### 查出工單在等誰

- 到「協作」或工單詳細資料，選「追查等待原因」。你可以沿著路徑查出哪些工單在等核准、等其他成果，或正在修改同一批檔案。資料不完整時，畫面會提醒你。查看路徑不會核准指令。
- 多項請求同時等你決定時，會優先顯示影響較多待辦工單的請求。需要多項成果的工單只算一次。高風險操作每次都要核准，兩個代理同時送出相同編號的請求也能分開處理。
- 桌面版、安裝程式、終端機和官網統一採用台灣用語。執行 `AIXLARITY_LANG=zh-TW aixlarity goal --help` 可讀取繁中說明。在專案中執行 `aixlarity goal ticket 工單ID` 可查看等待路徑。
- 另行建置的 IDE 改善了窄側欄的對話切換。設定頁會分開顯示選用的服務商、本機金鑰檢查結果和模型 ID。檢查金鑰不會向模型傳送請求。
- [使用說明](https://aixlarity.com/many-agents/#trace) · [自願分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW#surface=desktop&build=app-v0.10.0)

### Find out what is holding up a ticket

- Open **Trace wait** in **Team** or in a ticket. Follow a path to a pending decision, required work or conflicting files. The view flags incomplete paths. Inspecting a path never grants permission.
- Pending decisions affecting more waiting tickets appear first. Each affected ticket counts once per decision. High-impact actions need fresh approval. Simultaneous requests from different agents stay separate even when their tool call IDs match.
- Taiwan Traditional Chinese is available in the desktop app, installer, terminal and guides. Try `AIXLARITY_LANG=zh-TW aixlarity goal --help`. Run `aixlarity goal ticket TICKET_ID` to trace a wait in your project.
- The separately built IDE keeps conversation controls accessible in narrow panels. Provider selection, local key status and model ID are now distinct. Checking for a key sends no request to the model.
- [Guide](https://aixlarity.com/en/many-agents/#trace) · [Share a real experience](https://aixlarity.com/feedback/index.html?lang=en#surface=desktop&build=app-v0.10.0)

## [0.9.0] — 2026-12-27

### 搜尋跨專案目標，從手機暫停忙碌中的團隊

- 在目標中按 **G**，直接輸入專案、目標或 ID。可以分開輸入多個關鍵字，也可以搭配分類。按 **↓** 移到第一筆結果，核對路徑和 ID 後按 **Enter** 開啟。搜尋詞只留在本機。
- 修正其他代理在兩次同步間先交件，導致手機的暫停或收尾要求失效的問題。重新啟動、變更預算和本機指令仍會使舊要求失效。遠端繼續執行仍須核對完整進度。
- 請將執行目標的程式和 `aixlarity mobile` 都更新到 0.9.0。舊版執行程式無法處理新格式的暫停要求。手機仍在送審及封閉測試階段。
- [Muse Code 和 Grok Build](https://aixlarity.com/compare/#muse-grok) 已加入工具比較和實際任務回饋。新增獨立的 ACP 連線檢查，尚未開放派工。
- [搜尋說明](https://aixlarity.com/many-agents/#overview) · [連結手機](https://aixlarity.com/many-agents/#mobile) · [分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW#surface=desktop&build=app-v0.9.0)

### Search across projects and pause a busy team from your phone

- Press **G** in a goal to search by project, title or ID. Combine words and status filters. Press **↓** to focus a match, check the path and ID, then press **Enter**. Search stays local.
- Finishing a ticket between updates no longer invalidates a pause or finish request for that run. Restarting work, changing the budget or giving local instructions still invalidates older requests. Remote resume requires an exact revision match.
- Update both the runner and `aixlarity mobile` to 0.9.0. Older runners cannot handle the new guarded pause requests. The mobile apps are still in review or closed testing.
- [Muse Code and Grok Build](https://aixlarity.com/en/compare/#muse-grok) are now comparison and feedback options. An independent ACP compatibility check is available. Neither can take tickets yet.
- [Search guide](https://aixlarity.com/en/many-agents/#overview) · [Pair a phone](https://aixlarity.com/en/many-agents/#mobile) · [Share your experience](https://aixlarity.com/feedback/index.html?lang=en#surface=desktop&build=app-v0.9.0)

## [0.8.0] — 2026-12-26

### 跨專案進度總覽

- 在目標中按 **G** 或點 **其他目標**，就能看見近期專案中等你核准、驗收失敗、進行中或待確認的工作。影響最多後續工單的待辦會排在最前面。
- 點選一列切換目標，按 **Esc** 回到原處。有未送出的內容時可先查看進度，完成或取消編輯後再切換。唯讀訪客只看得到分享的目標。
- 批次核准與重試只處理畫面上勾選的工單。派工預覽會區分預算不足、代理名額已滿及服務用量暫時受限。
- [操作指南](https://aixlarity.com/many-agents/#overview) · [操作測試](https://github.com/voidful/Aixlarity/blob/main/experiments/desktop/collaboration-500.md) · [分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW#surface=desktop&build=app-v0.8.0)

### Track goals across projects

- Press **G** or choose **Other goals** to find requests, failed checks, ongoing work and results across recent projects. See the requests holding up the most downstream work first.
- Choose a row to switch or press **Esc** to return. You can look with a draft open. Finish or discard edits before switching. Read-only guests still see only their shared goal.
- Batch approvals and retries cover only selected tickets on screen. Dispatch preview distinguishes budget shortfalls, full agent slots and temporary service limits.
- [Guide](https://aixlarity.com/en/many-agents/#overview) · [Desktop tests](https://github.com/voidful/Aixlarity/blob/main/experiments/desktop/collaboration-500.en.md) · [Share your experience](https://aixlarity.com/feedback/index.html?lang=en#surface=desktop&build=app-v0.8.0)

## [0.7.0] — 2026-12-26

### 派工預覽與手機連線

- 在「協作」的「派工預覽」篩選下一批工單、檔案範圍重疊、代理名額已滿或額度不足等原因。點選衝突工單就能查看負責的代理與修改範圍。「清單」也會分開顯示下一批與等候派工的工單。
- 在終端機執行 `aixlarity goal ticket 工單ID --json` 可取得相同的派工判斷。草稿及暫停中的目標只顯示預覽，操作權限維持不變。
- 新增 `aixlarity mobile`。選用的 [iOS 和 Android 預覽版](https://github.com/voidful/Aixlarity/tree/app-v0.7.0/mobile)可連結一個目標、查看派工統計與預算、要求暫停。手機 App 需自行建置，目前未開放商店下載或付費。請妥善保存復原碼。
- [操作指南](https://aixlarity.com/many-agents/) · [隱私權](https://mobile.aixlarity.com/privacy) · [分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW#surface=desktop&build=app-v0.7.0)

### Dispatch preview and phone pairing

- In Team, filter the next batch or see why tickets wait. Follow links to overlapping work. The list separates available slots from the rest of the queue.
- Inspect the same decision with `aixlarity goal ticket TICKET_ID --json`. Previewing a draft or a paused goal never starts agents or grants permission.
- Pair one goal with `aixlarity mobile` and the optional [iOS and Android source preview](https://github.com/voidful/Aixlarity/tree/app-v0.7.0/mobile). Check counts by scheduling reason, monitor spending and request a pause. Save the recovery code. Store downloads and purchases are unavailable.
- [Guide](https://aixlarity.com/en/many-agents/) · [Privacy](https://mobile.aixlarity.com/privacy) · [Share your experience](https://aixlarity.com/feedback/index.html?lang=en#surface=desktop&build=app-v0.7.0)

## [0.6.0] — 2026-12-26

### 進度回顧

- 在「等你處理」旁開啟「進度回顧」，查看上次已讀後的工單動態。可以篩選曾經失敗或中斷、有互審紀錄、已整合的工單。點工單可查看詳細紀錄。
- 自動改派、退回修改和後來成功的結果都會保留。每張工單另列目前狀態及影響的後續工單數。
- 「標示為已讀」只記到這批動態的最後一筆，不會核准指令。重開程式或從其他裝置連回同一個目標，仍會沿用已讀位置。訪客無法讀取或更改它。
- [使用說明](https://aixlarity.com/many-agents/) · [免安裝練習](https://aixlarity.com/try/) · [分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW)

### Catch up on work across agents

- Open **Catch up** next to **Needs you** to filter tickets by setbacks, peer reviews and integrations. Open a ticket for details.
- The recap retains reassignments and requested changes even after a successful retry. Each ticket also shows its current status and downstream impact.
- **Mark as read** stops at the displayed snapshot. New events stay unread and no commands are approved. Owner devices connected to this goal share the saved position across restarts. Guests cannot read or change it.
- [Guide](https://aixlarity.com/en/many-agents/) · [Browser exercise](https://aixlarity.com/en/try/) · [Share your experience](https://aixlarity.com/feedback/index.html?lang=en)

## [0.5.0] — 2026-12-26

### 掌握跨模型協作進度

- 選「協作」查看哪些工單在等前置工作、哪些在等驗收、哪些正在互審。依影響範圍或最新動態排序，展開後續工單就能追到負責的代理。
- 模型暫時達到用量上限時，保留原本的審查者和待審修改。重試受預算與次數限制。其他工具的等待時間不會蓋過真正的卡點。
- 修正復原後清單漏列工單、代理分享的發現無法撤回，以及單次操作遺失回應後畫面無法操作的問題。
- [操作說明](https://aixlarity.com/many-agents/) · [桌面模擬方法](https://github.com/voidful/Aixlarity/blob/app-v0.5.0/experiments/desktop/collaboration_500.py) · [自願分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW)

### Follow work across agents

- Open Team to trace dependent tickets, identify work waiting to start or be checked, and follow peer reviews. Sort by impact or recent activity.
- Reviews resume with the same reviewer and changes after a temporary rate limit. Budgets and retry limits apply. Unrelated cooldowns no longer mask work that needs your attention.
- Restored tickets reappear in the list, shared findings can be withdrawn, and an unconfirmed command no longer freezes the workspace.
- [Guide](https://aixlarity.com/en/many-agents/) · [Optional task feedback](https://aixlarity.com/feedback/index.html?lang=en)

## [0.4.0] — 2026-12-26

### 目標模式與桌面版更新

- 開啟「目標模式」，選好 Claude、Codex 或 Antigravity 等工具，寫下目標與驗收條件。確認計畫後，系統會同時啟動能獨立進行的工單。預設上限為 12 個代理，可調整為 1 到 100 個。
- 在側欄查看首批人數、執行進度、已用和預留的額度。可以隨時調整各家預算與人數，將預算設為 0 即可暫停派工。已開始的工作、手動指定的負責人和互審規則會保留。
- 金額依 API 價格估算，包含規劃與審查。工具有回報方案用量時，排程器會參考剩餘比例。沒有資料時，畫面會明確標示。
- 桌面版新增淺色、深色與跟隨系統的外觀選項，更新台灣繁體中文介面。[使用說明](https://aixlarity.com/many-agents/) · [桌面操作模擬](https://github.com/voidful/Aixlarity/tree/app-v0.4.0/experiments/desktop)

### Goal mode and desktop updates

- Review the plan, then dispatch independent tickets in parallel. Set a global ceiling of 1 to 100 agents, defaulting to 12. File conflicts, dependencies and service limits still apply.
- Set budgets and concurrency for each selected program. Track spending and reservations in the sidebar. A zero budget pauses new work. Running tickets, pinned assignments and peer review rules stay in place.
- Costs use estimates at API prices. The scheduler also weighs remaining subscription usage when local tools report it. Missing usage is marked as unknown.
- Use `--quota claude=12,6 --quota codex=8,4` with `aixlarity goal plan --executor claude --with codex --budget 20` and a goal description. Update limits with `aixlarity goal quotas`.
- Choose light, dark or system appearance in the desktop app. [Read the guide](https://aixlarity.com/en/many-agents/).

## [0.3.0] — 2026-12-26

### 桌面版更新

- 在「並行協作」選擇 Claude、Codex 和 Antigravity。輸入工作目標與預算，確認工單分配後再開始。macOS 可沿用這三套工具的本機登入，仍會使用各家服務的額度。
- 開啟「模型互審」，讓另一個模型在驗收通過後檢查修改。審查者可以退回工單，遇到無法判斷的情況則交由你決定。互審會使用同一筆預算，仍請自行確認成果。
- 依代理名稱篩選工單，查看整合後的完整檔案，點行號就能把檔名與行號帶入下一個任務的草稿。
- [三方協作實測與桌面操作模擬](https://github.com/voidful/Aixlarity/tree/app-v0.3.0/experiments/desktop)

### Added

- Choose a parallel team in the desktop app or repeat `--with` in `aixlarity goal plan`. Independent tickets rotate among the selected executors. Signed-in Claude Code, Codex and Antigravity ran together on macOS. Their services still consume quota.
- Optional peer review with `--reviewer` and `--reviewer-model`. After checks pass, a separate reviewer can request changes before integration. Uncertain or invalid reviews wait for a human decision. Review shares the ticket budget.
- Select tickets by author, filter changed files and click a line in the integrated source to draft a follow-up.

### Changed

- On macOS the signed-in Antigravity client uses an empty workspace. Ticket tools run separately under the usual permission and sandbox rules.
- Submitting a plan from the keyboard rechecks the latest team selection and guards against duplicate requests.

## [0.2.1] — 2026-12-25

Please update from 0.2.0: it can leave credentials readable on macOS (see Security), and
it cannot check tickets in a GitHub codespace.

### Added

- Checks may start a server: tick it in the ticket, or let the planning agent do it, and the plan says so. Programs that already run on this computer stay out of reach. `aixlarity goal try --ports` tries such a command.
- Every agent sees what you asked for, in your own words, and not only its ticket. A goal as JSON can have a `wish` for that.

### Changed

- The planning agent points to a specification instead of retelling it. A small team got 5 of 9 parts of a real task right before, and 7 to 9 in nine runs after.
- It decides by how much the parts need one another. Independent parts are divided, with at most two tickets for each agent. A small change through all files of a small program becomes one ticket: if the plan cuts it up without a wish of yours, it goes back once. In 24 measured runs, teams were up to 2.7 times as fast at the first kind of work and slower at the second.
- Where several tickets have to fit one description, the last agent writes a test for every sentence of it before it reads the code. Asked only to compare, one said that nothing differed when most of it was wrong.
- Up to 20 Codex agents at a time, and not 8.
- Copies of the project are made in turn, as many at once as the computer has cores. On a small computer the first agents begin much earlier: after 4 seconds instead of 39, for seven copies of a project of 216 MB.
- `aixlarity goal measure` compares how much of the work is right, also when nobody gets all of it right. It keeps what every run has changed and what the tests said to it, and refuses a team that is larger than the agents of that kind can be.

### Fixed

- A plan whose checks need a program that is not there goes back to its planner. Codex brings an `rg` of its own, which no check can use, so its tickets waited for the user to install it.
- The test of the sandbox works with agents that read files only with commands, such as Codex.
- Codex could not reach OpenAI from the sandbox on macOS, because it could not check certificates there. It now gets the list that comes with macOS.
- Codex counts what its tokens cost, and stops at the limit of a ticket. Before, only the time stopped it.
- Codex can plan. OpenAI refused the format that a plan has to have, so planning with Codex never worked.
- Codex starts no agents of its own any more. Its version 0.180 has a new name for that setting, so they came on top of the number that you allow.
- When Codex cannot reach its service, the ticket waits, says why, and costs nothing, instead of trying forever without a word.
- An OpenAI key without the permission to use models is explained, with the address where to change it.
- `aixlarity goal measure` names the folder to trust, and not a copy of it.
- `aixlarity trust set` in two windows at once loses no rule any more.
- In a GitHub codespace no ticket could start. `~/.docker` is a link there, and bubblewrap refuses to cover one. The same happened on Linux to people whose dotfiles are links.
- The first link into a codespace works. GitHub's sign-in lost the code in it, so the page asked for a new link.
- A sandbox that cannot be made is found before the start, and its own words are shown. Before, tickets said that a program such as `grep` is missing.
- Long paths no longer push the panel at the side out of the window.

### Security

- Credentials stay hidden when their folder is a link, such as a `~/.ssh` made by a program for dotfiles. On macOS, checks could read them, and so could agents that work in our sandbox, such as Codex. 0.2.0 has this fault. Claude Code has a sandbox of its own, which is now told the real place.

## [0.2.0] — 2026-12-24

Many agents on one project: a screen of its own for sending, managing, and
steering their work, in the browser, as an app, or in your own GitHub codespace.

### Added
- **`aixlarity ui`**: one timeline for all agents. Write what should be done and a
  spending limit, change the plan before it starts, answer what needs you, talk to
  agents, and edit, hold, or reorder tickets while they work. A free demo with 30
  tickets and 10 pretend agents needs no account.
- **`aixlarity goal`**: the same from the terminal.
- **Goals engine** (`goals/` in `aixlarity-core`): splits a goal into tickets, gives
  each agent a clone of its own, checks every result in a clean copy, and integrates
  one ticket at a time. Your project changes only when you accept, and
  you can take the result out again. A goal goes on where it was after a crash.
- **Working together** (phase 2; tried with pretend agents and in small runs with four real
  ones, and not yet shown to be faster than one agent):
  - A ticket can promise something, such as an interface. Tickets that rely on it begin at
    once instead of waiting until it is integrated.
  - Agents are told when something they build on has changed.
  - What an agent found out the hard way goes to the others, marked as unchecked.
    `aixlarity goal findings` lists it, and you can remove an entry.
  - The number of agents adjusts itself: it grows while results are good and shrinks when
    checks fail, the service refuses, or too much waits for you. `--exactly` turns that off.
  - In larger projects a few agents look around before the plan is made, and a large wish is
    divided into areas first.
  - Up to 20 Claude agents at a time.
- **Less money for nothing**: no agent starts on a ticket whose check needs a program that is
  not installed. A check that fails is also run without the change; if it says the same twice,
  it probably cannot work here, and the ticket comes to you instead of using up its tries.
  Once you have fixed the cause, **Check again** (`aixlarity goal recheck`) judges the same
  files without an agent.
- **Agents of other makers**: Codex, Gemini CLI, Antigravity, and Copilot CLI, next to Claude Code.
  Every ticket can name its agent, so one goal can mix them, and each kind has its own number
  of agents and its own usage limits. Tried only with stand-ins, not yet with a real account.
- **One line to install**: `install.sh` for macOS and Linux, `install.ps1` for Windows, where it
  installs into WSL2. Both compare checksums and ask before they change the system. A workflow
  of its own releases the app without building the older editor.
- **On other devices**: a link for your own phone, and one for colleagues that shows a goal and
  can change nothing, through an encrypted way in that you bring, such as Tailscale. Messages
  to ntfy, Slack, Teams, Mattermost, or Discord when something waits for you.
- **`aixlarity ui --background`** goes on when the terminal is closed. On a remote machine it
  prints the SSH command for your own computer.
- **Databases and servers for checks**: `.aixlarity/services.json` says how they start, every check
  gets fresh ones, and `aixlarity goal try` runs a command the way checks run.
- **Large projects**: give agents only some folders (`goal plan --only`). Git submodules are part
  of the copies, and changes in them go back into them.
- **Rules of a team**: every agent gets `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, and `AIXLARITY.md`, whether
  it knows such files or not.
- **Pictures** can be pasted into a request, or given with `--picture`.
- **What it will cost**: an estimate from your own tickets in this project. The list of goals
  shows how much disk space each takes.
- **`aixlarity goal open`** shows the result in your editor, and **`aixlarity goal issue`** reads an
  issue of GitHub or GitLab by its address.
- Goals of earlier versions can be opened and finished; a test keeps the journal of one.
- **`aixlarity goal measure`**: compares one agent with teams of several sizes, for the same
  money, and judges them by tests that no agent has seen. `experiments/` has the tasks. The
  full comparison with real agents has not been run yet.
- **App**: `packaging/macos/build.sh` builds `Aixlarity.app` with its own window and a
  disk image; `packaging/linux/build.sh` builds a deb. `aixlarity app` opens the
  screen without a terminal.
- **Web version**: runs in your own GitHub codespace (`packaging/codespaces`). There is
  no server of ours, so your key and your code never pass through us.
- **API key on the page**: checked with Anthropic at once and kept in memory only.
- **GitHub**: bring a project from GitHub, and send the result back as a new branch.
- Website: a page about the product, with the guide and the course in tabs of their own. The
  course has eight chapters on building a harness for many agents, and four on tool use, with
  output of real runs. Two research reports.
- **`aixlarity ui` in Traditional Chinese**, demo included. It follows the browser, and `?`
  switches the language and lists all keys.
- **Called when needed**: a notification in the browser if you ask for it, a bell in the
  terminal. The computer does not fall asleep while agents work.
- **Start from a GitHub issue**: read it first, then plan it. Needs `gh` with a login.
- **Install it** and **Sign in** on the page, for Claude Code. They run the commands of its maker,
  which the page shows, and the login stays with that program.
- What to do next when an agent is missing or not signed in, examples of what to write,
  and what a real goal has cost, beside the spending limit.
- A link to open a merge request when the result goes to GitLab and others like it.
- Repositories that use SHA-256 work.
- Website: every page has an address, a title, and a description of its own and can be read
  without JavaScript, also by search engines and AI assistants (`sitemap.xml`, `llms.txt`).
  New pages compare similar tools and answer common questions, and the product page and the
  guide are in English, too. Old `/#chapter` links lead to the new addresses.
- `LICENSE`: the text of Apache-2.0, which the packages already named.
- `experiments/scenarios`: 200 scenarios of 20 kinds of users, and what stands in their way.
- Exercises 01 and 02 with pretend agents. A test runs the goal of the second one.
- `node docs/validate.mjs` follows every link to a chapter, an exercise, a source file, or
  a picture.

### Changed
- `claude`, `codex`, and `gemini` in the chat keep their own permission checks in
  every mode. With `suggest` they can only read, and with `full-auto` Claude runs
  only the commands that you allowed in its own settings.
- Chats with Claude go on by a recorded session ID instead of "the latest one".
- The generic "External CLI" provider says that it needs a program instead of
  answering with made-up text.
- The website, both READMEs, and the exercises are about two subjects only: the harness
  for many agents, and tool use. The VS Code based app is now called the editor.

### Fixed
- The Codex settings template used two settings that Codex does not know.
- With git 2.56, sending a result to GitHub left a remote-tracking branch in your project.
- On Linux, installed packages were often copied again for the next check although
  nobody had changed them.
- On the website, first visitors saw a blue frame around every chapter.
- The website has the look of the product now. Its text no longer waits for an animation,
  which on a busy computer could leave a page blurred for seconds. The up and down keys
  scroll instead of changing the chapter, and the back button of the browser goes back.
- In small windows, the timeline of `aixlarity ui` cut off the lower end of letters.

### Removed
- Website: thirty chapter files that the list of chapters no longer named (`ch1`–`ch25`,
  `u1`–`u4`, `prompt`) and the old prompt `docs/ANALYSIS_PROMPT.md`. No page led to
  them. A check now fails when a chapter file is not in the list.
- Website: thirty-three chapters about a single agent, the editor, model providers, and
  comparisons with other products, the pictures of the editor, and its download panel. The
  editor stays on GitHub Releases.
- Exercises 01 to 05 about a single agent. They named chapters and answer files that did
  not exist.
- Roadmap chapter: the old order, which put many agents last, is replaced by the five
  phases of `docs/project-definition.md`.

### Not Tried Yet
- A real codespace, a real API key, and more than 5 real agents at once.
- Real accounts of Codex, Gemini CLI, Antigravity, and Copilot CLI, and a real phone.
- Tried only on GitHub's machines, by `.github/workflows/outside.yml`: Linux, Windows with
  WSL2, SSH, a tunnel over the internet, GitHub, GitLab, Forgejo, and VoiceOver.
- Whether many agents are faster than one at equal cost.

## [0.1.3] — 2026-06-11

The dual-sided harness release: the runtime now enforces consequence-tiered
approvals, and the IDE puts context, contrast, consequence, and reversibility
one click from every decision.

### Added
- **Consequence-tiered permission gate** (`assess_tool_call()` in
  `aixlarity-core`): every tool call is classified Low / Medium / High by
  blast radius. High-impact actions (destructive commands, privilege
  escalation, remote-state changes, package installs) pause for approval in
  **every** permission mode, including `full-auto`.
- **Deny with reason**: rejecting a tool call can carry a one-line note that
  is forwarded to the model as `user_reason`, so it changes course instead of
  retrying blind. The note is preserved in the approval artifact and audit log.
- **Runtime verdict on approval cards**: `approval_request` now carries
  `impact_level` / `impact_reasons` from the Rust gate; the IDE renders that
  verdict (badged "runtime verdict") instead of re-deriving its own.
- **Safety presets**: a single beginner-facing Safety control with three
  plain-language postures (Review Everything / Edit Freely, Ask to Run /
  Work Independently) that write through to the exact sandbox + permission
  values; advanced dropdowns stay one click away and both stay in sync.
- **Beginner welcome card** with starter prompts (fill the input, never
  auto-send) and a "connect a model" hint when no provider is configured.
- **Plan-mode quick actions**: when a Planning turn finishes, one-click
  "Approve Plan & Execute" / "Ask for Changes".
- **Turn-budget Continue chip** when a run stops at max turns.
- **One-click reversibility**: "Open Local History" on approval cards and a
  "Review" pill on the changed-files bar.
- **`Cmd/Ctrl+L`** opens the agent chat and focuses the input (skipped while
  the terminal has focus).
- **Friendly missing-API-key card** with an "Open Model Settings" button
  replacing the raw daemon error on first run.
- New teaching-site chapter **"雙面 Harness：人也需要框架"** plus a
  human-factors reference table in the sources chapter.

### Changed
- **"Always allow" semantics**: now per-tool, capped at the impact level the
  user actually reviewed, and session-scoped. Previously a single "always"
  silently upgraded the whole run to full-auto.
- `suggest` mode now also gates memory writes, skill mutations, network
  fetches, and unknown plugin/MCP tools (previously these bypassed approval).
- High-impact approval cards render with a red frame; medium stays yellow.
- Conversation close is now a two-step confirm (it also deletes the backend
  session, which cannot be undone from the UI).
- Permission, sandbox, and approval copy rewritten in plain language across
  the IDE and the docs site.

### Fixed
- UI smoke test no longer triggers a blocking macOS "Keychain Not Found"
  dialog on the host (launches Electron with in-memory secret storage and a
  mock keychain).
- Docs gate simulator no longer claims full-auto "never asks".

## [0.1.2] — 2026-06-08

- Slim release packages; daemon binary embedded in IDE packages.
- macOS release signing and DMG validation fixes.
- Docs site SEO and performance pass.

## [0.1.1] — 2026-06-05

- Cross-platform release downloads (macOS / Windows / Linux, x64 + arm64)
  with SHA-256 checksums.
- Release artifact packaging fixes.

## [0.1.0] — 2026-05-28

- Initial public preview: Rust agent runtime (multi-provider, tools, trust,
  sessions, skills, MCP, hooks), VS Code-fork IDE with Mission Control,
  Visual Diff Review, Terminal Replay, Browser Evidence, Provider Control,
  and Knowledge Ledger, plus the bilingual teaching site.
