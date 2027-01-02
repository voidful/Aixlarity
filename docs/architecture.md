# Aixlarity 多代理協作平台架構

Aixlarity 讓多個 AI 代理在同一個專案分工。使用者提出目標、設定額度、修正分工，最後決定是否套用成果。Rust 核心負責派工、工具權限、隔離、驗收與整合。代理回報完成後，任務還要經過檢查。

先執行 `aixlarity ui`，開啟範例專案，就能用模擬代理觀察整個流程。想對照程式碼，可以從[目標模式](../crates/aixlarity-core/src/goals.rs)和[協作畫面](../crates/aixlarity-cli/ui/)開始。

## 操作入口

| 入口 | 如何連線 | 可操作的範圍 |
| --- | --- | --- |
| `aixlarity app` | 桌面視窗連到本機服務。macOS 套件使用 Swift 和系統 WebKit，透過管線向 `app --shell` 取得連結 | 專案、額度、任務、審查與驗收 |
| `aixlarity ui` | 瀏覽器開啟同一套畫面。服務只監聽 `127.0.0.1` | 由連結與工作階段決定權限。旁觀者只能查看指定目標 |
| `aixlarity goal` | 命令列直接使用 Rust 核心 | 規劃、執行、調整、檢視與套用目標，可輸出 JSON |
| [網頁版](../packaging/codespaces/) | 在使用者自己的 GitHub Codespace 執行，經由 GitHub 轉送 | 代理、工具與專案留在該 Codespace |
| [iOS 與 Android](../mobile/README.md) | 電腦執行 `aixlarity mobile <目標識別碼>`，主動連到[中繼服務](../cloud/README.md) | 配對後查看進度及派工預覽。遠端操作受訂閱權益和電腦端設定限制 |

[本機服務](../crates/aixlarity-cli/src/ui.rs)將 HTML、CSS 和 JavaScript 一起編入執行檔。[連線管理](../crates/aixlarity-cli/src/door.rs)讓另一個視窗向已啟動的服務取得新連結。每個一次性連結都有期限，服務會檢查來源與主機名稱。要從其他裝置使用完整畫面，需自行提供加密通道並登記網址。[分享權限](../crates/aixlarity-cli/src/share.rs)由伺服器逐項檢查。旁觀連結不能核准指令、查閱指示追蹤或執行互相監督。

macOS 與 Linux 可在本機執行代理，Windows 透過 [WSL 2 安裝](../packaging/windows/install.ps1)。需要查看程式碼時，可用[自己安裝的編輯器](../crates/aixlarity-core/src/editors.rs)開啟成果副本。

## Goal Pipeline

```text
目標與驗收條件 → 規劃任務 → 使用者確認計畫
                                ↓
                  依相依關係、修改範圍和額度派工
                     ↙          ↓          ↘
                 任務 A       任務 B       任務 C
                各自使用獨立的工作目錄和工具權限
                     ↘          ↓          ↙
                    交接防護 → 在乾淨的副本驗收
                                ↓
                   依設定進行模型互審與完整性檢查
                                ↓
                   逐張整合並重測 → 使用者決定是否套用
```

### 1. 從目標拆出可以驗收的任務

[規劃代理](../crates/aixlarity-core/src/goals/planner.rs)在唯讀環境擬定計畫。任務列出可修改的檔案、相依關係、執行工具和驗收條件。也可以自行匯入計畫。開始工作前，使用者能確認複製範圍，包含尚未提交的變更。

### 2. 依各家工具的額度派工

[排程器](../crates/aixlarity-core/src/goals/scheduler.rs)檢查相依關係、檔案範圍和可用名額。[額度分配](../crates/aixlarity-core/src/goals/allocation.rs)分開處理每個目標的預算、各家工具的代理數上限，以及工具主動回報的剩餘用量。剩餘百分比有期限，不能直接換算成費用。使用者可以先看[下一批派工預覽](../crates/aixlarity-core/src/goals/allocation/preview.rs)，再決定是否套用調整。已經開始或指定執行者的工作有各自的限制。

### 3. 隔離執行並保留介入的機會

[執行介面](../crates/aixlarity-core/src/goals/executor.rs)讓每個代理在自己的工作目錄內執行。[Claude Code](../crates/aixlarity-core/src/goals/claude.rs)、[Codex 與 ACP 工具](../crates/aixlarity-core/src/goals/vendors.rs)各自處理通訊協定。對每個執行者分開驗證登入方式、可用工具與權限。通訊協定可以連線，不代表該工具已能安全接單。Muse Code 和 Grok Build 的驗證範圍見 [ACP 測試](../experiments/acp/README.md)。

[工具權限](../crates/aixlarity-core/src/goals/gate.rs)與[沙箱](../crates/aixlarity-core/src/goals/sandbox.rs)各自執行限制。高影響操作每次都需核准。相同問題可以合併顯示，核准只涵蓋畫面列出的指令。需要服務的驗收可依 `.aixlarity/services.json` [分別啟動服務](../crates/aixlarity-core/src/goals/services.rs)，避免共用其他任務留下的資料。

### 4. 防止子代理或工具把不可信的內容帶進下一輪

[交接防護](../crates/aixlarity-core/src/oversight/context.rs)預設使用本機規則，先檢查大小、資料結構、拒答、可疑指令和隱藏控制字元，再決定哪些內容可供後續使用。遭攔下時只傳遞受限制的狀態與原因。遇到拒答會停止交接，不會自動換模型重試。

- [目標模式](../crates/aixlarity-core/src/goals/engine/handoff.rs)檢查規劃、執行、複查和驗收結果。在驗收前還會核對 Git 變更裡新增的文字。即使沒有指定複查代理，也會執行這項檢查。請先查看停下的原因和實際檔案，確認後再重新開始。
- [內建代理](../crates/aixlarity-core/src/agent.rs)在工具輸出進入後續掛鉤、對話與模型之前檢查內容。[子代理](../crates/aixlarity-core/src/tools/coordinator.rs)分別在 Git 工作目錄作業，只能交回狀態和摘要。合併前還會核對多份摘要及修改內容。[重播](../crates/aixlarity-core/src/agent/replay.rs)會略過已攔下的回合。
- [語意檢查](../crates/aixlarity-core/src/oversight/context/semantic.rs)要由使用者在個人設定檔啟用。只有通過內建規則的內容才會交給指定的本機服務。逾時、格式錯誤或模型不符會停止交接。模型仍可能漏判或誤攔。

交接防護無法復原工具已執行的操作，也無法檢查外部工具私下保存的紀錄或 Git 視為二進位的內容。限制和測試方式見[交接防護使用說明](https://aixlarity.com/supervision/#handoff)。

### 5. 用實際變更驗收，再逐張整合

代理回報完成時，[執行引擎](../crates/aixlarity-core/src/goals/engine.rs)會在乾淨的副本檢查修改範圍並執行驗收。若有啟用[模型互審](../crates/aixlarity-core/src/goals/engine/review.rs)，再由另一個模型核對需求和變更。[完整性檢查](../crates/aixlarity-core/src/oversight.rs)會獨立檢查資料遺漏、測試弱化或保護規則被移除等情形。模型同意也無法消除本機發現的風險。

通過的變更逐張整合，每次都會和已整合的內容一起重測。最後由使用者決定是否[套用成果](../crates/aixlarity-core/src/goals/accept.rs)到原專案。[發布到遠端](../crates/aixlarity-core/src/goals/publish.rs)是另一個操作。

## 追蹤與復原

[事件紀錄](../crates/aixlarity-core/src/goals/journal.rs)按順序寫入 `journal.jsonl`，[任務狀態](../crates/aixlarity-core/src/goals/board.rs)可從紀錄重建。中斷後能接續工作。畫面透過[增量更新](../crates/aixlarity-core/src/goals/follow.rs)取得變動，並以[進度摘要](../crates/aixlarity-core/src/goals/recap.rs)呈現使用者上次確認後發生的事。

[指示追蹤](../crates/aixlarity-core/src/goals/view/deliveries.rs)依每項任務的紀錄顯示交付情形。收到訊息仍需驗收成果，收回指示也不會撤銷已執行的操作。桌面與瀏覽器使用[同一個畫面](../crates/aixlarity-cli/ui/deliveries.js)，命令列可用 `aixlarity goal deliveries --json`。

## 手機和自願回饋的資料範圍

[電腦端的手機連線功能](../crates/aixlarity-cli/src/mobile.rs)只送出允許的狀態欄位。手機可以查看統計、等待原因與派工預覽。暫停、收尾和繼續執行各有條件。繼續執行還需要電腦事先允許。程式碼、檔案路徑、提示詞和工具核准留在電腦端。商店處理訂閱付款，中繼服務驗證交易並管理權益。測試訂單與正式交易要分開驗證。

[自願回饋](../experiments/feedback/)由使用者預覽並確認送出。[回饋服務](../cloud/feedback/)和手機帳號分開儲存，支援撤回與到期刪除。模擬案例、未核對的回覆、經確認的真人使用經驗分開統計。

## 離線驗證與延伸閱讀

```sh
cargo test --workspace
cargo test -p aixlarity --test goals -- --ignored
(cd crates/aixlarity-cli/ui && npm test)
node docs/validate.mjs
```

[兩個練習](../exercises/README.md)可用來觀察派工與驗收。[桌面版測試說明](../experiments/desktop/README.md)區分模擬代理、本機模型與實際登入測試。[專案定義](project-definition.md)列出各項功能的實作進度、驗證範圍與已知限制。
