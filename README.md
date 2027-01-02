<p align="center">
  <img src="docs/assets/aixlarity-icon.png" width="96" alt="Aixlarity 圖示">
</p>

<h1 align="center">Aixlarity</h1>

<p align="center">
  <strong>多個 AI 分工，彼此把關。</strong>
</p>

<p align="center">
  <a href="README.en.md">English README</a>
  ·
  <a href="https://aixlarity.com">網站</a>
  ·
  <a href="https://aixlarity.com/try/">免安裝體驗</a>
  ·
  <a href="https://aixlarity.com/android/">Android 封閉測試</a>
  ·
  <a href="https://aixlarity.com/many-agents/">使用說明</a>
  ·
  <a href="https://aixlarity.com/harness/">多代理 harness 怎麼做</a>
  ·
  <a href="https://aixlarity.com/compare/">和其他工具比較</a>
  ·
  <a href="https://aixlarity.com/faq/">常見問題</a>
</p>

<p align="center">
  <a href="https://github.com/voidful/Aixlarity/releases/latest"><img src="https://img.shields.io/github/v/release/voidful/Aixlarity?label=%E4%B8%8B%E8%BC%89&color=006e6b&style=for-the-badge" alt="下載最新版本"></a>
  <a href="https://aixlarity.com/"><img src="https://img.shields.io/badge/%E5%AE%98%E7%B6%B2-aixlarity.com-0f766e?style=for-the-badge" alt="前往 Aixlarity 官網"></a>
  <a href="https://github.com/voidful/Aixlarity/blob/main/LICENSE"><img src="https://img.shields.io/badge/%E6%8E%88%E6%AC%8A%E6%A2%9D%E6%AC%BE-Apache--2.0-2f855a?style=for-the-badge" alt="Apache 2.0 授權條款"></a>
</p>

<p align="center">
  <img src="docs/assets/aixlarity-ui-zh-timeline.webp" alt="時間軸顯示 30 張工單。左側依資料夾分區，中間的直線標示目前時間，右欄列出需要你決定的事。">
</p>

Aixlarity 是開放原始碼的多代理協作平台。你可以讓 **Claude Code、Codex 和 Antigravity** 同時開發一個專案。每個代理在獨立的工作目錄中處理工單。開啟**模型互審**後，另一個模型會在測試通過後核對需求，發現問題就退回修改。最後由你決定是否套用到專案。

它也是一份教材：[網站](https://aixlarity.com/harness/)用真實的輸出和原始碼，說明怎麼做一個多代理協作的 harness，以及怎麼管理代理的工具使用。

在**協作**檢視中，展開一張工單就能追蹤它影響的後續工作，也可以依最新動態找出正在審查或需要你決定的工單。開啟**派工預覽**，可依等待原因篩選，或直接追到修改範圍重疊的工單。離開一陣子後，開啟**進度回顧**，就能看見上次已讀後哪些工單改由其他代理接手、哪些曾失敗、哪些已經整合。 [分享實際使用經驗](https://aixlarity.com/feedback/index.html?lang=zh-TW) · [參與試用，轉傳中英文邀請](https://aixlarity.com/participate/)

按 **G** 或點 **其他目標** 開啟[跨專案進度總覽](https://aixlarity.com/many-agents/#overview)。選 **等你處理**，依原因篩選待辦，先看影響最多後續工單或等待最久的請求。點選目標就能查看對應的待辦，核准前可先確認實際指令。命令列用 `aixlarity goal list --needs-you --oldest-first` 查看目前專案。

想知道哪個代理最久沒回報？在[**協作**](https://aixlarity.com/many-agents/#activity)選**最久沒更新**。執行或互審超過 3 分鐘沒新動態時，畫面上方也會出現提示。先核對工單 ID 和這一回合的時限。編譯或互審可能還在進行。命令列可用 `aixlarity goal list --quiet-agents` 和 `aixlarity goal status GOAL_ID --activity`。

離開一陣子後，選[**未讀進度**](https://aixlarity.com/many-agents/#unread)，把**工單動態**改成**失敗或中斷後已整合**，就能找出代理遇到問題後又完成的工單。執行 `aixlarity goal list --unread` 和 `aixlarity goal recap --goal GOAL_ID` 也能查看目前專案的動態。標示已讀不會核准指令或套用成果。

選[**交接曾遭攔截**](https://aixlarity.com/many-agents/#recap-search)可查看哪些工單受影響，並分辨一般交接和互審交接。回顧超過 12 張工單時，可用名稱、ID 或目前負責的代理搜尋。按一次 Enter 移到結果，再按一次開啟工單。

先前要求修正的成果，哪些可以核對了？用**成果需要修正**[篩選各專案的待辦](https://aixlarity.com/many-agents/#corrections)，逐則核對同一張工單上的不同指示。命令列用 `aixlarity goal deliveries --issues --goal GOAL_ID` 查看。

已有工單檔案時，展開**貼上 JSON 格式的工單**，貼上內容後按**顯示計畫**。若格式有誤，可直接[選取出錯的那一行](https://aixlarity.com/many-agents/#import)修正。確認各張工單能改哪些檔案、會執行哪些驗收指令後，再開始執行。

多張工單都在等時，先開啟[等待總覽](https://aixlarity.com/many-agents/#wait-overview)，看看哪些在等同一張工單、哪些還有其他等待原因。可用工單名稱或 ID 搜尋。終端機執行 `aixlarity goal waits`，加上 `--source 工單ID` 查看受影響的工作。也可以直接試試[網路商店練習](https://aixlarity.com/try/#shop)。

工單遲遲沒有進展時，選[追查等待原因](https://aixlarity.com/many-agents/#trace)，就能沿著相依關係查出哪些工單還在等核准、等整合，或和其他工單修改了同一批檔案。終端機也能用 `aixlarity goal ticket` 查看。若要看台灣繁中說明，可執行 `AIXLARITY_LANG=zh-TW aixlarity goal --help`。

其他代理還在工作時，可先[查看已整合的成果](https://aixlarity.com/many-agents/#result-review)。有新的工單完成整合後，按**查看新增變更**就能知道哪些檔案又改了、由哪張工單負責。套用或推送前會核對畫面上的版本。終端機可用 `aixlarity goal diff --json` 取得版本，再用 `--revision` 指定要套用或推送的版本。

想知道某個檔案是誰改的？在[**協作說明**](https://aixlarity.com/many-agents/#team-report)點檔名，沿著前後工單核對代理分工、曾經失敗的步驟、互審與整合結果。在終端機執行 `aixlarity goal explain GOAL_ID` 也能查看。加上 `--require-checks --json` 可核對交付紀錄。未整合或缺少必要紀錄時，結束碼為 3。另有[查核技能範例](.aixlarity/skills/explain-team/SKILL.md)。

想先試試看？打開[茶飲訂單](https://aixlarity.com/try/#shop)，展開「協作說明」。先重試小計，再從頭來一次，改成先處理授權。兩條路徑都能完成訂單，整合時重跑的檢查卻不同。練習使用模擬代理的實際執行紀錄，免安裝也不花模型額度。

在[**找待辦**](https://aixlarity.com/many-agents/#requests)搜尋工單，核對並只勾選要處理的那一張。若有人在另一個視窗修改同一張工單，你的草稿會保留，可先比對衝突再儲存。

想告訴我們哪一步最難用？桌面版的[使用分析](https://aixlarity.com/faq/#desktop-analytics)預設關閉，開啟後可選「分享遇到的問題或需求」。按「確認送出」才會傳送答案。

## 用手機查看工作進度

**本機測試版**　[用手機交辦新需求](experiments/mobile/README.md)。iOS 模擬器和 Android 模擬器可先離線預覽。有測試用 Pro 權限時，在手機開啟「允許交辦」，再從 Mac 的「連結手機」授權一個專案。需求加密後限時轉送，只用已登入的用戶端或指定的本機模型。驗收與套用都留給你。商店第 7 版仍沿用下列的配對方式。

在桌面版 0.24.1 以上開啟目標，選「分享」→「複製配對指令」。在專案資料夾的終端機執行指令，再依[手機配對說明](https://aixlarity.com/many-agents/#mobile)輸入配對碼並核對帳號。若改用瀏覽器，「完整操作連結」可核准指令，只限自己的裝置使用。讓同事查看目標及程式碼，請選「唯讀分享連結」。

[iOS 與 Android 預覽版](mobile/README.md)可先離線試用。免費版可連結一台電腦，查看連線狀態和一個目標的簡要進度，包括已整合的工單數、總張數與百分比。若要查看工單狀態、待處理要求、派工原因與預算，或從手機要求暫停，請使用 Pro，並搭配電腦端 0.7.0 以上的 `aixlarity mobile`。電腦端與連線指令都更新到 0.9.0 以上後，其他工單先完成也不會讓同一輪的暫停要求失效。審查與授權仍在電腦上完成。

支援訂閱的版本可在「帳號」查看 [Aixlarity Pro 方案](https://aixlarity.com/faq/#pro)。Pro 最多可連結五台電腦，讓代理做完手邊工作再停，或在電腦預先允許後繼續執行。月繳和年繳均自動續訂，價格與供應情形以商店顯示為準。AI 方案和模型費用另計。[商店送審與封測進度](mobile/store/README.md)

[加入 Android 封閉測試](https://aixlarity.com/android/) · [轉傳邀請](https://aixlarity.com/android/#invite) · [手機版支援](https://mobile.aixlarity.com/) · [Cloudflare 連線服務與測試](cloud/README.md) · [訂閱策略與成本試算](cloud/BUSINESS.md)

## 快速開始

[Mac 版下載（Apple 晶片）](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-app-mac-arm64.dmg) · [Mac 版下載（Intel）](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-app-mac-x64.dmg) · [GitHub 發行版本](https://github.com/voidful/Aixlarity/releases/latest) · [三方協作與互審實測](experiments/desktop/README.md)

macOS 和 Linux 也可以在終端機執行以下指令安裝。

```bash
curl -fsSL https://aixlarity.com/install.sh | sh
```

Windows 請在 PowerShell 執行下列指令，安裝程式會將 Aixlarity 安裝在 WSL2 的 Linux 環境。

```powershell
irm https://aixlarity.com/install.ps1 | iex
```

安裝程式會核對發行檔的檢查碼。若找不到適用的版本，會改從原始碼建置，可能需要幾分鐘。完整步驟請見 [install.sh](packaging/install.sh)。

接著在專案資料夾執行下列指令。

```bash
aixlarity ui
```

瀏覽器會開啟協作畫面，預設只有這台電腦能連線。想先試用，可以按 **開啟示範**，看看 10 個模擬代理如何分工處理 30 張工單。免登入，也不會使用模型額度。

- **設定目標**　本機測試版只要寫需求、開啟信任的專案，按 **開始執行**。系統檢查工具、額度和電腦狀況，先選一位代理規劃，再自動分工。勾 **先看計畫** 或寫「等我說可以再動手」可在派工前暫停。成果由你套用。
- **額度來源**　預設使用已登入的用戶端或指定的本機模型。只有選 **API 計費** 才會使用付費 API。需要自訂上限、主代理或審查工具才開啟 **進階設定**。目前提供下載的 v0.25.0 仍須輸入預算並確認計畫。
- **模型互審**（選用）可指定另一個模型，在整合前對照需求和實際修改。偏離需求就附理由退回。審查也會讀取專案，並計入工單預算。
- **[指示追蹤](https://aixlarity.com/many-agents/#deliveries)**　告訴多位代理「請保留原始資料」後，逐張查看工單是否收到指示。整合後可[核對成果](https://aixlarity.com/many-agents/#check-instruction)，開立[修正工單](https://aixlarity.com/many-agents/#follow-up)，再對照兩次變更。設計參考 [DeskFleet 的共用訊息佇列](https://github.com/yet-another-ai/deskfleet/blob/66f1273096b0497f27931e57eb2710ac537f9fb6/docs/content/guide/agents.md#share-a-session-with-your-team)。
- **[交接防護](https://aixlarity.com/supervision/#handoff)**　子代理或工具回覆夾帶指令時，讓工作先停下來。從「互相監督」選「交接防護」試用六種範例。內建規則可離線使用，也能選用本機模型檢查內容是否切題。
- **[互相監督](https://aixlarity.com/supervision/)**　按「模擬一次異常」，找出消失的訂單和一定會通過的測試。離線示範不需要金鑰，也不會將專案送到外部服務。
- **查看進度**　所有工單都在同一條時間軸上，也可以切換成清單。
- **處理請求**　右欄會先列出影響最多後續工單的請求。
- **調整分工**　隨時可以新增任務、修改工單、補充指示，也能調整優先順序、代理數和預算上限。
- **套用成果**　確認差異後，將成果套用到專案，或推送到 GitHub 的新分支。

每一步怎麼做，見[使用說明](https://aixlarity.com/many-agents/)。想邊做邊學，見[練習](exercises/README.md)。

### 在哪裡用

| 平台 | 開啟方式 | 驗證狀態 |
|------|----------|------|
| macOS | `~/Applications` 資料夾中的 App，或 `aixlarity ui` | 已實作，已在 macOS 實測 |
| Linux | `aixlarity ui`，或用 `aixlarity app` 開獨立視窗 | 已實作，已在 GitHub 的 Linux 環境安裝，並從桌面選單啟動 |
| [網頁版](https://aixlarity.com/web-version/) | 在你自己的 GitHub Codespace 裡執行，輸入 API 金鑰就能用 | 已實作，已在 GitHub Codespace 用模擬代理完成流程。需要 0.2.1 以上版本 |
| Windows | 開始功能表裡的 Aixlarity，在 WSL2 裡執行，因為 Windows 沒有能用的沙箱 | 已實作，在 Windows Server 2025 上安裝過，模擬代理也在沙箱裡做完工作 |
| 手機、同事 | 經過 Tailscale 之類的加密通道，用連結開啟同一個畫面 | 已實作，經過通道從網際網路連過，也在模擬的 iPhone 上用 Safari 操作過；尚未使用實體手機測試 |

### 功能與驗證進度

[500 個桌面操作情境](experiments/desktop/collaboration-500.md)記錄腳本測試結果。另有[全球 500 人試用](https://aixlarity.com/participate/)正在招募。歡迎用自己的專案試試，從目標的 **?** 選**分享實際使用經驗**，或執行 `aixlarity feedback` 取得連結。進度看不懂、代理卡住或沒有做完，也歡迎回饋。想比較其他工具，可下載[離線紀錄表](https://aixlarity.com/participate/#compare)。

| 項目 | 狀態 |
|------|------|
| 規劃、派工、驗收、整合、中斷後接續 | 已實作 |
| 模型互審 | 已實作，實測三方交叉審查。Antigravity 攔下過一個測試漏掉的負數錯誤。尚未量過整體辨識率 |
| 交接防護 | 已實作。使用離線案例、模擬代理與本機小模型測試，仍有漏攔與誤擋。[測試方法與限制](experiments/desktop/README.md) |
| 跨服務商互相監督、專案檢查與模型檢測 | 已實作。使用模擬代理、臨時 Git 專案與本機模擬服務驗證。新版模型檢測及獨立複查尚未用付費服務實測 |
| 用你登入的 Claude Code 當代理 | 已實作，最多同時 20 個，在 macOS 上實際跑過 5 個 |
| 改用 Anthropic API 金鑰 | 已實作，還沒有用真實的金鑰測過 |
| 從 GitHub 取得專案並將成果推送到新分支 | 已實作，已推送到 GitHub 的新分支。選取專案只用模擬程式測過 |
| 用 Codex 當代理 | 已實作，最多同時 20 個，用 OpenAI API 金鑰和 `gpt-6-luna` 實際跑過 16 個 |
| macOS 並行協作 | 已實作，用已登入的 Claude Code、Codex 和 Antigravity 同時完成三張工單，再做相依的第四張。[實測與桌面模擬](experiments/desktop/README.md) |
| Gemini CLI、Copilot CLI | 已實作，只用替身程式測過 |
| 驗收時啟動資料庫或伺服器 | 已實作，用 PostgreSQL 測過 |
| 比一個代理快多少 | [看工作](https://aixlarity.com/scale/)。40 個互不相干的小模組，16 個代理快 2.7 倍，費用約 2.5 倍。互相牽連的小修改，團隊比較慢。只用最便宜的模型量過 |

設計的理由寫在[專案定義](docs/project-definition.md)、[規模的調查](docs/research/large-scale-agents.md)、[介面的調查](docs/research/multi-agent-interfaces.md)和 [200 種使用情境](docs/research/user-scenarios.md)。

## 多代理 harness 怎麼運作

模型外面的程式叫做 harness。只有一個代理時，它管工具和權限；代理變多以後，它還要分工、驗收、整合，並且記得每件事做到哪裡。

```text
你說要什麼
   │
規劃代理（只能讀）── 切成工單：說明、可以改的檔案、檢查
   │  你看過計畫，按下開始
派工（程式）─────── 誰先做、誰和誰搶檔案、預算夠不夠
   │
很多代理同時做 ──── 各自的目錄；每次使用工具前先問閘門，指令在沙箱裡執行
   │  代理說「完成了」
驗收（程式）─────── 在乾淨的複本裡執行檢查。沒過就附上原因退回
   │
互審（選用）─────── 另一個模型核對需求與差異。可要求修改或交由你判斷
   │
整合（程式）─────── 一次一張，合併後再檢查一次
   │
確認差異後，套用到專案或推送到 GitHub
```

在 macOS 上登入 Claude Code、Codex 和 Antigravity（`agy login`），開啟專案，在 **進階設定** 的 **並行協作** 按 **一起使用 Claude、Codex 和 Antigravity**。勾 **先看計畫**，再按 **開始規劃**。在 **工單分配** 點代理名稱可一次選取它的工單。相依的工單會等前面的工作整合，單一工作不會硬拆成三份。終端機可用 `aixlarity goal plan "分別實作三個獨立模組和整合測試" --executor claude --with codex --with antigravity --budget 5`。

**目標模式** 會優先把可獨立驗收的工單分給可用額度較多的工具。依需求和電腦狀況估算，預設最多同時執行 12 個代理，可以依工具調整預算與人數。金額依 API 價格估算。若工具有回報方案用量，也會依剩餘比例分配。執行中可在側欄調整，預算設為 0 即可暫停派工。手動指定的代理、模型及互審規則會保留。

展開**調整各家額度**，輸入預算或名額，先看哪些工單會改派、開始或等候。開啟工單核對後，再按**套用額度**。若其他視窗先改了設定，可以保留自己改過的欄位，重新試算。[免安裝試算結帳範例](https://aixlarity.com/try/#allocation) · [操作說明](https://aixlarity.com/many-agents/#allocation)

在終端機加上 `--preview` 只會試算。要取代原設定，請先確認各家額度，再移除 `--preview` 執行一次。

```bash
aixlarity goal plan "實作搜尋、補測試並更新說明" --executor claude --with codex --budget 20 --agents 10 --quota claude=12,6 --quota codex=8,4
aixlarity goal quotas --preview --goal GOAL_ID --quota claude=10,4 --quota codex=10,6
```


在建立目標時選 **模型互審**，或執行 `aixlarity goal plan "讓食譜也能用食材搜尋" --executor claude --reviewer codex --budget 5`。Claude 做的工單由 Codex 審查，改派給 Codex 的工單由 Claude 審查。同一個代理程式搭配兩個不同模型時，請同時指定 `--model` 和 `--reviewer-model`。

若要讓不同服務商互相監督，勾選 **跨服務商互相監督**，或在上述指令加上 `--supervise`。工具回報的模型和指定版本不符時會暫停工單。若本機檢查發現資料遭刪除、測試遭停用或規則異常，即使審查代理同意，也要先由你確認這次變更。補充指示或重新檢查後，原本的確認就會失效。

也能單獨執行 `aixlarity audit . --no-history` 檢查目前專案，或用 `aixlarity canary --profile demo` 體驗模型檢測。這兩個指令都不會連線至模型。請參閱[操作步驟、資料範圍與報告格式](https://aixlarity.com/supervision/)。

協作時遵守以下兩項原則。

- **能用程式決定的事，不問模型。** 派工、驗收、預算和合併都是一般的程式，可以重現，也可以寫測試。
- **代理說的話是線索，不是事實。** 「代理說完成」「驗收通過」「已整合」分開記錄，也分開顯示。

| 想知道 | 看哪一章 |
|--------|----------|
| 工單要寫什麼，怎麼切才不會互相等 | [切工單](https://aixlarity.com/tickets/) |
| 誰先做，同時開幾個，錢怎麼分 | [派工](https://aixlarity.com/scheduling/) |
| 怎麼確定真的做好了，合在一起還對嗎 | [驗收與整合](https://aixlarity.com/judging/) |
| 代理怎麼知道別人做了什麼、你說了什麼 | [代理怎麼合作](https://aixlarity.com/teamwork/) |
| 強制結束後怎麼接續 | [中斷與接續](https://aixlarity.com/recovery/) |
| 一個人怎麼管幾十個代理 | [人怎麼管](https://aixlarity.com/steering/) |
| 多開代理會不會比較快 | [會比較快嗎](https://aixlarity.com/scale/) |

### 人也需要 harness

把每個動作都丟給人按「同意」，並不會比較安全。每個要你決定的地方，都照四個原則設計：

| 原則 | 做法 |
|------|------|
| **脈絡**（Context） | 點開工單，看得到它被告知什麼、做了什麼、改了哪些檔案 |
| **對照**（Contrast） | 代理的說法和系統的檢查結果分開，還沒證明的事排在最前面 |
| **後果**（Consequence） | 要你核准的指令寫明為什麼危險，高風險的每次都問 |
| **可反悔**（Reversibility） | 結果先放在專案外面，放進去之後也能拿出來 |

## 工具使用

代理只有 `Read`、`Edit`、`Write` 和 `Bash`。每次呼叫都先經過閘門，得到三種回答之一：

| 回答 | 例子 | 代理看到什麼 |
|------|------|--------------|
| **可以** | 改工單範圍內的檔案、跑測試 | 照常執行 |
| **不行** | 改別人的檔案、讀密碼、`git push` | 原因，以及可以改做什麼 |
| **問你** | `rm -rf`、`sudo` | 等你回答，其他代理照常工作 |

閘門只看得到指令的文字，程式實際能碰到什麼，由作業系統的沙箱限制。兩層都要有：

- [工具與閘門](https://aixlarity.com/tools/)：判斷規則，和閘門真正的回答。
- [沙箱](https://aixlarity.com/sandbox/)：指令能碰到什麼，以及怎麼請代理試著逃出去。
- [接上一家代理](https://aixlarity.com/executors/)：為什麼把 Claude Code 當成執行者，不當成模型。
- [由代理呼叫子代理](https://aixlarity.com/subagents/)：另一種分工方式，以及角色、hook 和權限設定。

## 動手做

兩個練習都用照腳本走的模擬代理，不需要帳號，也不花錢：

1. [指揮很多代理](exercises/01-many-agents/README.md)：10 個代理、30 張工單，處理三種一定會遇到的狀況。
2. [自己寫一個目標](exercises/02-own-goal/README.md)：四張工單，看代理說謊、闖出範圍，再被系統抓到。

## 原始碼在哪裡

```
crates/aixlarity-core/src/
├── goals.rs            # 從這裡開始讀：多代理的模組清單
├── goals/
│   ├── spec.rs         # 目標與工單的格式
│   ├── planner.rs      # 把你的話切成工單
│   ├── scheduler.rs    # 誰先做
│   ├── engine.rs       # 唯一會改變狀態的迴圈
│   ├── journal.rs      # 發生過的每一件事
│   ├── gate.rs         # 每次使用工具前的判斷
│   ├── sandbox.rs      # 執行檢查時的沙箱
│   ├── checks.rs       # 驗收
│   ├── repo.rs         # 複本、差異與合併
│   ├── executor.rs     # 接上一家代理的介面
│   ├── claude.rs       # 接上 Claude Code
│   ├── vendors/        # 接上 Codex、Gemini CLI、Antigravity、Copilot CLI
│   └── fake.rs         # 照腳本走的模擬代理
├── agent.rs            # 內建的單一代理迴圈
└── tools/              # 內建代理的工具，包含呼叫子代理的 coordinator.rs
crates/aixlarity-cli/
├── src/                # aixlarity 指令和本機伺服器
└── ui/                 # aixlarity ui 的頁面，不需要建置步驟
packaging/              # 安裝程式、macOS 應用程式、Linux 安裝套件、Windows、GitHub Codespaces
```

模組之間的關係見[架構說明](docs/architecture.md)。要改程式的話，請先看[貢獻指南](CONTRIBUTING.md)。

## 從哪裡開始看程式碼

- [目標模式](crates/aixlarity-core/src/goals.rs)負責規劃、派工與整合。桌面版和瀏覽器共用[協作畫面](crates/aixlarity-cli/ui/)。
- [互相監督](crates/aixlarity-core/src/oversight/)會檢查代理交接的內容。想了解如何限制子代理可用的工具，可接著看[內建代理](crates/aixlarity-core/src/agent.rs)和[子代理分工](crates/aixlarity-core/src/tools/coordinator.rs)。
- [手機版](mobile/README.md)可查看已配對目標的進度，並在電腦允許的範圍內操作。

## 設計從哪裡來

Lauren Tan 的 [Loops You Can Trust](https://x.com/poteto/status/2069824386283319343) 提醒我們，每個階段都要有辦法核對成果、在出錯時停下來。例如需求說「等我確認」，要查實作代理有沒有動工。可從[八篇長文與設計取捨](experiments/verification/methods.md)找到原文，再用[操作對照表](experiments/verification/README.md)重測，或查看[實際畫面與測試限制](sims/report-2027-01-02.md)。

協作說明參考 [How](https://github.com/poteto/how) 從成果往回追查的方式。前置工單與整合順序參考 [Noodle 的排程設計](https://github.com/poteto/noodle/blob/main/docs/concepts/scheduling.md)。查核時區分代理回報與實際證據，參考 [pstack](https://github.com/backnotprop/pstack/tree/main/skills/show-me-your-work) 和 [Superpowers](https://github.com/obra/superpowers/tree/main/skills/verification-before-completion)。查詢由本機的[協作紀錄](crates/aixlarity-core/src/goals/explain.rs)產生，不需安裝這些工具。

工單、授權和派工分開的概念來自 [DeepSeek 的 dsh-superagent](https://github.com/deepseek-ai/dsh-superagent-prototype)；使用工具前先問的 hook 來自 [Claude Code](https://code.claude.com/docs/en/hooks)；沙箱與核准分開來自 [OpenAI Codex](https://github.com/openai/codex)；技能的格式來自 [Hermes Agent](https://github.com/NousResearch/hermes-agent)；依角色限制可用工具，來自 [agent-skills](https://github.com/addyosmani/agent-skills)。研究論文和其他來源列在[參考來源](https://aixlarity.com/refs/)。

## 授權

Apache-2.0

---

<p align="center">
  <sub>由 <a href="https://github.com/voidful">@voidful</a> 開發，讓多個代理一起完成同一個專案。</sub>
</p>

[文件](docs) · [Rust 工作區](Cargo.toml) · [練習](exercises) · [版本紀錄](CHANGELOG.md)
