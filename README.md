<p align="center">
  <img src="docs/assets/aixlarity-icon.png" width="96" alt="Aixlarity icon">
</p>

<h1 align="center">Aixlarity IDE</h1>

<p align="center">
  <strong>一個專案，很多代理同時做。</strong>
</p>

<p align="center">
  <a href="README.en.md">English README</a>
  ·
  <a href="https://aixlarity.com">網站</a>
  ·
  <a href="https://aixlarity.com/#many-agents">使用說明</a>
  ·
  <a href="https://aixlarity.com/#web-version">網頁版</a>
  ·
  <a href="https://github.com/voidful/Aixlarity/releases/latest">下載編輯器版</a>
</p>

<p align="center">
  <a href="https://aixlarity.com"><img src="https://img.shields.io/badge/Website-aixlarity.com-0f766e?style=for-the-badge" alt="Website"></a>
  <a href="https://github.com/voidful/Aixlarity/releases/latest"><img src="https://img.shields.io/badge/Download-macOS%20%7C%20Windows%20%7C%20Linux-334155?style=for-the-badge" alt="Download"></a>
  <a href="https://github.com/voidful/Aixlarity/blob/main/LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-2f855a?style=for-the-badge" alt="License"></a>
</p>

<p align="center">
  <img src="docs/assets/aixlarity-ui-timeline.webp" alt="時間軸上的 30 張工單：左邊依資料夾分區，中間的直線是現在，右欄是需要你決定的事">
</p>

寫下你要什麼，Aixlarity 把它拆成工單，交給很多 AI 代理同時進行。每個代理有自己的工作目錄，每張工單通過系統驗收才整合。你同意之前，專案不會改變。

## 快速開始

需要 `git`、C 編譯器和 [Rust](https://rustup.rs)。安裝檔會跟著下一版發布，現在要自己編譯：

```bash
git clone https://github.com/voidful/Aixlarity.git && cd Aixlarity
cargo install --locked --path crates/aixlarity-cli
```

接著到你的專案資料夾執行：

```bash
aixlarity ui
```

瀏覽器會打開一個只有這台電腦連得到的頁面。想先看看，按 **Open the demo**：30 張工單、10 個假代理，不需要帳號，也不花錢。

- **發任務**：寫下要做什麼和費用上限，規劃代理讀過專案後切成工單。
- **看進度**：所有工單都在同一條時間軸上，也可以切換成清單。
- **做決定**：需要你的事集中在右欄，先列會卡住工作的。
- **微調**：隨時可以加工作、改工單、對代理說話、調整順序，或改代理數和費用上限。
- **拿回結果**：看過差異，再放進專案，或送回 GitHub 變成新分支。

每一步怎麼做，見[使用說明](https://aixlarity.com/#many-agents)。想邊做邊學，見[練習 06](exercises/06-many-agents/README.md)。

### 在哪裡用

| 方式 | 怎麼打開 | 狀態 |
|------|----------|------|
| macOS | `aixlarity ui`，或用 `packaging/macos/build.sh` 打包成有自己視窗的 app | Implemented，實測過 |
| Linux | `aixlarity ui`、`aixlarity app`，或用 `packaging/linux/build.sh` 打包成 deb | Implemented，還沒有在真實機器上測過 |
| [網頁版](https://aixlarity.com/#web-version) | 在你自己的 GitHub Codespace 裡執行，輸入 API key 就能用 | Implemented，還沒有在真正的 Codespace 測過 |
| Windows | 請用 WSL2 或網頁版。直接執行會說明原因並結束，因為沒有沙箱可用 | Planned。WSL2 也還沒有測過 |

### 做到哪裡了

| 項目 | 狀態 |
|------|------|
| 規劃、派工、驗收、整合、中斷後接續 | Implemented |
| 用你登入的 Claude Code 當代理 | Implemented，最多同時 8 個，在 macOS 上實際跑過 5 個 |
| 改用 Anthropic API key | Implemented，還沒有用真實的金鑰測過 |
| 從 GitHub 取得專案，把結果送回成新分支 | Implemented，還沒有對真正的 GitHub 測過 |
| 用 Codex、Antigravity 當代理 | Planned |
| 比一個代理快多少 | 還沒有量過，預計在第 2 階段和費用相同的單一代理比較 |

設計的理由寫在[專案定義](docs/project-definition.md)、[規模的調查](docs/research/large-scale-agents.md)和[介面的調查](docs/research/multi-agent-interfaces.md)。

## 編輯器版：每一步都留紀錄

<p align="center">
  <img src="docs/assets/aixlarity-ide-mission-control.png" alt="Aixlarity IDE Mission Control screenshot">
</p>

目前可以[下載](#下載編輯器版)的是編輯器版。它以 VS Code 為基礎，適合和一個代理合作、逐段審核修改。上面的多代理畫面還沒有包進這一版。

你可以把它想成一個「會留下工作紀錄的 AI IDE」。

一般 AI coding assistant 常常像一個很會回答問題的人：它說它改好了、它說它測過了，但你要自己回頭看 diff、翻 terminal、確認它到底做了什麼。編輯器版想解決的是這件事：**AI 可以幫你改程式，但每一步都要看得見、查得到、能退回。**

所以它不是只多做一個聊天側邊欄。它把 AI agent 的工作拆成幾個人類真的需要確認的部分：

| 產品賣點 | 使用者得到什麼 |
|----------|----------------|
| **Mission Control** | 把長任務放進任務控制台，而不是散在聊天紀錄裡 |
| **Visual Diff Review** | 像 JuxtaCode / Meld 一樣，逐檔、逐段確認 AI 到底改了什麼 |
| **Terminal Replay** | AI 說「測過了」時，你能看到 command、cwd、stdout/stderr、exit code |
| **Browser Evidence** | 前端驗收不只截圖，也能留下 DOM、console、network、screenshot、video |
| **Provider Control** | OpenAI、Anthropic、Gemini、OpenRouter、本地模型可以依個人或專案切換，API key 不進匯出檔 |
| **Knowledge Ledger** | AI 學到的規則、記憶、工作流程都可審核、可匯出、可關閉，不是黑箱記憶 |

## 再打開盒子：Harness 是什麼？

AI 模型本身比較像引擎：很會推理、很會寫文字、也很會補程式碼。但它不會自己決定能不能讀檔、不會自己知道哪些 shell 指令危險、不會自己記錄每一次工具呼叫。包在模型外面、負責這些工程工作的那一層，就叫做 **harness**。

換句話說：

- 模型負責「想要怎麼做」。
- Harness 負責「能不能做、怎麼做、做完留下什麼紀錄」。
- IDE 負責把這些過程變成人看得懂、按得下去、審得過去的介面。

Aixlarity 同時是一個產品，也是一份打開的工程教材。你可以直接拿來用，也可以一路追進 Rust runtime、provider layer、tool system、trust model、artifact system，學會一個 agent harness 是怎麼被做出來的。

## 我們的核心理念：雙面 Harness

大多數工具把 harness 做了一半：包住模型的執行框架。Aixlarity 的主張是，**人也需要一個 harness**。把每個動作都丟給人按「同意」，系統並不會因此變安全——人因研究早就指出，什麼都跳確認視窗，只會把人訓練成看都不看就按。真正該做的，是在每個要做決定的當下，把人需要的東西一起送到手邊：

| 原則 | 意思 | 在 Aixlarity 裡 |
|------|------|----------------|
| **Context 脈絡** | 按同意之前，先看得到目標、範圍、邊界 | Plan 模式先計畫再動手；送出任務時自動留下 Context 證據；計畫寫完一鍵核准 |
| **Contrast 對照** | 不能只看一條路；拒絕要能說出為什麼 | Visual Diff Review 一段一段審；拒絕工具呼叫可以寫原因，這句話會傳回給模型，讓它照你的意思改方向 |
| **Consequence 後果** | 確認的力道跟著影響範圍走 | Runtime 把每次工具呼叫分成低／中／高風險；會刪東西、要提權、會動到遠端、要裝套件的，**任何模式**（包括 full-auto）都會停下來問人 |
| **Reversibility 可逆** | 反悔的路離做決定的地方只有一鍵 | 同意卡片和變更列都能直接打開 Local History；每一筆檔案修改都可以單獨還原 |

有兩個很容易做錯的細節，我們直接寫進系統規則裡：第一，「Always allow」**只對那個工具、以你當下看到的風險等級為上限、只在這次對話有效**——你答應一件事，系統不會當成你什麼都答應了。第二，同意卡片上顯示的風險判定，來自**真正攔下這次呼叫的 Rust 程式**（`impact_level` 會跟著 `approval_request` 一起送來），不是前端自己再猜一份。新手介面的簡化也守同一條線：簡化的是畫面，不是規則——三個白話的安全選項，寫回去的是和進階模式一模一樣的設定值。

完整的理念和可以親手驗證的行為對照，請看網站章節 **[雙面 Harness：人也需要框架](https://aixlarity.com/#dual-harness)**。

## 為什麼值得關注

| 差異化 | 說明 |
|--------|------|
| **開源版 agent IDE** | 把商業 AI IDE 的核心工作流程做成可研究、可驗證、可改造的開源版本 |
| **介面保持克制** | 只把任務、證據、審核、模型、權限這些核心決策放到前面 |
| **品質有門檻** | `quality`、`contracts`、`ui`、`submission` 測試把產品品質變成提交條件 |
| **邊用邊學** | 文件不是旁觀式教材，而是從真實 IDE 介面一路追到 runtime 原始碼 |
| **不綁單一模型** | 模型供應商、模型 ID、作用範圍、金鑰保護都有明確 UI 與行為 contract |

## 網站和閱讀路線

🌐 **[aixlarity.com](https://aixlarity.com)**

首頁先介紹多代理的畫面和三種打開方式，再介紹編輯器版。後面的章節把 Mission Control、Visual Diff Review、Browser Evidence、Terminal Replay、Provider Control、Knowledge Ledger 對回 harness engineering 概念。

### 進入路徑

| 時間 | 路徑 | 適合誰 |
|------|------|--------|
| 5 分鐘 | 首頁 → IDE Demo 工作坊 | 想先看編輯器版到底能做什麼 |
| 10 分鐘 | IDE Harness Lab → Aixlarity IDE | 想用畫面理解 harness 的核心概念 |
| 25 分鐘 | 使用說明 → [練習 06](exercises/06-many-agents/README.md) | 想指揮 10 個假代理，看一個變成很多個時會發生什麼 |
| 30 分鐘 | Evidence → Provider → Trust → Knowledge Ledger | 想評估它是否可靠、可審核、可控 |
| 1 小時 | 對照章 → 原始碼 | 想 fork、改造或打造自己的 agent IDE |

## 下載編輯器版

Release workflow 會在原生 runner 上產出 macOS、Windows、Linux x64/arm64 版本，並把所有檔案附上 SHA-256 checksum。最新版本統一從 **[GitHub Releases](https://github.com/voidful/Aixlarity/releases/latest)** 下載。

| 系統 | 下載 |
|------|------|
| macOS Apple silicon | [Aixlarity-darwin-arm64.dmg](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-darwin-arm64.dmg) |
| macOS Intel | [Aixlarity-darwin-x64.dmg](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-darwin-x64.dmg) |
| Windows x64 | [Aixlarity-win32-x64-user-setup.exe](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-win32-x64-user-setup.exe) |
| Windows arm64 | [Aixlarity-win32-arm64-user-setup.exe](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-win32-arm64-user-setup.exe) |
| Linux x64 | [deb](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-x64.deb) · [rpm](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-x64.rpm) · [tar.gz](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-x64.tar.gz) |
| Linux arm64 | [deb](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-arm64.deb) · [rpm](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-arm64.rpm) · [tar.gz](https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-linux-arm64.tar.gz) |

macOS 預覽包會先通過 bundle 簽章與 DMG 掛載檢查；若 release 尚未完成 Apple notarization，第一次開啟仍可能需要用右鍵開啟或手動信任。下載後可用 [SHASUMS256.txt](https://github.com/voidful/Aixlarity/releases/latest/download/SHASUMS256.txt) 驗證檔案。

## 命令列：和一個代理對話

```bash
# 編譯
git clone https://github.com/voidful/Aixlarity.git && cd Aixlarity
cargo build --release

# 設定至少一個模型供應商金鑰
export GEMINI_API_KEY="AIza..."
# 或 export OPENAI_API_KEY="sk-..."

# 啟動互動式 REPL
./target/release/aixlarity

# 或執行單次任務
./target/release/aixlarity exec "解釋這個 codebase 的架構"
```

這些指令比較適合想讀 runtime、改 CLI、或研究 agent harness 的人。

## 原始碼怎麼看

這個 repo 可以分成四層來讀：

| 層次 | 你會看到什麼 | 適合誰 |
|------|--------------|--------|
| **編輯器版** | Mission Control、diff 審核、瀏覽器證據、終端機回放 | 想知道怎麼審核一個代理的人 |
| **`aixlarity ui`** | 很多代理的時間軸、派工、驗收與整合 | 想知道一個代理變成很多個時，哪裡會不同的人 |
| **CLI / Daemon** | JSON-RPC、互動式 REPL、單次任務執行 | 想串接或除錯的人 |
| **Core runtime** | agent loop、工具、權限、provider、prompt、session | 想學 harness 怎麼做的人 |

```
crates/
├── aixlarity-core/          # 核心邏輯庫（~12,000 行）
│   ├── agent.rs       # Agent 執行迴圈 + Permission + Streaming + Memory
│   ├── tools/         # 11 個內建工具 + coordinator（930 行 DAG 排程）
│   ├── providers.rs   # 多模型供應商管理（Gemini / OpenAI / Anthropic）
│   ├── prompt.rs      # Prompt 組裝引擎
│   ├── session.rs     # Session 持久化
│   ├── trust.rs       # 三級信任模型
│   ├── skills.rs      # 技能系統 + YAML frontmatter + Progressive Disclosure
│   ├── instructions.rs # 規範檔載入 + Persona 載入 + 工具限制解析
│   ├── mcp.rs         # MCP 客戶端
│   ├── hooks.rs       # PreToolUse / PostToolUse 生命週期鉤子
│   └── goals/         # 很多代理：規劃、派工、驗收、整合、時間軸排版（模組說明在 goals.rs）
├── aixlarity-cli/           # CLI 入口
│   ├── main.rs        # clap 4 + rustyline REPL
│   ├── goal.rs        # aixlarity goal
│   ├── ui.rs          # aixlarity ui 的本機伺服器
│   ├── desktop.rs     # aixlarity app：同一個畫面，有自己的視窗
│   └── ui/            # aixlarity ui 的網頁，不需要建置步驟
packaging/                   # macOS app、Linux 安裝包、GitHub Codespaces
aixlarity-ide/               # 編輯器版（VS Code fork）
├── src/vs/workbench/contrib/aixlarity/browser/
│   ├── aixlarity.contribution.ts  # 註冊 sidebar view + context tracker
│   ├── aixlarityView.ts           # Agent workbench shell
│   └── aixlarity*View.ts          # Artifact / Diff / Provider / Knowledge / Mission 模組
```

## 編輯器版的功能

基於 VS Code (Code - OSS) 的圖形化 IDE，透過 JSON-RPC over IPC 與 `aixlarity` 背景服務通訊。它的重點不是「AI 在旁邊聊天」，而是把 AI 工作變成可以管理的流程。

| 功能 | 說明 |
|------|------|
| Mission Control | 多工作區 / 任務 / 工件 / 批准控制台，支援暫停、繼續、取消、重試 |
| Artifact Review | 實作計畫、任務清單、Diff、測試報告、截圖、瀏覽器錄製、終端機紀錄都能結構化審核 |
| Visual Diff Review | side-by-side / unified、compare rounds、逐段審核、審核門檻、anchored comments |
| Integrated Browser Agent | DOM、console、network、截圖、影片、操作時間線都能成為 evidence |
| Terminal Replay | command ownership、cwd、env 摘要、stdout/stderr、exit code、duration、危險命令批准 |
| Provider Control Center | 個人 / 工作區 scope、preset、匯入匯出 bundle、API provider model 必填、secret 不進 bundle |
| Knowledge Ledger | 規則 / 記憶 / 工作流程 / MCP activation 可審核、可匯出、可關閉 |
| Editor-native Actions | diagnostic hover、Problems panel、選取文字、終端機輸出都可送給 agent |
| Local History | 追蹤檔案變動、原生 diff editor、一鍵 revert |

### IDE 驗收指令

```bash
cd aixlarity-ide
npm run test-aixlarity-quality     # CI-safe P1/P2/source/docs product gate
npm run test-aixlarity-contracts   # behavior contracts for extracted IDE models
npm run test-aixlarity-submission  # release gate: quality + Electron artifact readiness
npm run test-aixlarity-ui          # 啟動 Electron 做操作煙測
npm run compile-check-ts-native
npm run compile
```

macOS release 會先驗證 app bundle 簽章、ZIP 解壓後簽章、DMG 掛載後簽章。若要讓下載後直接通過 Gatekeeper，維護者需要在 GitHub Actions 設定 `MACOS_CERTIFICATE_P12`、`MACOS_CERTIFICATE_PASSWORD`、`APPLE_ID`、`APPLE_APP_SPECIFIC_PASSWORD`、`APPLE_TEAM_ID`，流程會自動做 Developer ID signing 與 notarization。

## Persona 系統

Persona 可以想成「不同工作模式」。不是只在 prompt 裡叫 AI 扮演某個角色，而是連可用工具也會被限制。這樣審查者真的只能審查，開發者才可以改檔案。

`.aixlarity/personas/` 目錄包含 8 個內建角色定義，格式是 Markdown + YAML frontmatter：

| Persona | 角色 | 工具限制 |
|---------|------|----------|
| 📐 Architect | 系統設計、ADR | 唯讀 + spawn_agent |
| 💻 Developer | 寫 production code | 無限制 |
| 🔍 CodeReviewer | 五軸 code review | 唯讀 + shell |
| 🧪 TestEngineer | 測試策略 | 無限制 |
| 🛡️ SecurityAuditor | 安全審計 | 唯讀 + shell + fetch |
| 🚀 DevOps | CI/CD、部署 | 無限制 |
| 📝 TechWriter | 文件撰寫 | 唯讀 + write_file |
| 📊 DataEngineer | 資料管線 | 無限制 |

多 agent 協作指令：

```bash
/ship          # 三路平行：CodeReviewer + TestEngineer + SecurityAuditor → Ship/No-Ship 判定
/spec          # 兩步序列：Architect 設計 → Developer 實作
/audit         # 單一：SecurityAuditor 深度安全審計
```

## 內建技能

技能是可重用的小教材。當任務需要程式碼審查、除錯、TDD、重構或安全審查時，harness 可以把對應方法論放進上下文，而不是每次都靠使用者重打一遍。

`.aixlarity/skills/` 目錄包含可重用的 agent 技能，格式與 Hermes Agent 相容：

```
.aixlarity/skills/
├── code-review/SKILL.md           # 程式碼審查
├── systematic-debugging/SKILL.md  # 系統化除錯（四階段根因分析）
├── tdd/SKILL.md                   # 測試驅動開發（RED-GREEN-REFACTOR）
├── writing-plans/SKILL.md         # 實作計畫撰寫
├── security-audit/SKILL.md        # 安全性審計
├── refactoring/SKILL.md           # 重構指南
├── documentation-review/SKILL.md  # 文件審查（文實相符檢查）
├── git-workflow/SKILL.md          # Git 工作流程（原子 commit）
├── performance-analysis/SKILL.md  # 效能分析（含 token 效率）
└── architecture-review/SKILL.md   # 架構審查（依賴方向、層次違反）
```

## Permission 模型

Permission 是 Aixlarity 的煞車。AI 可以提出想做的事，但檔案寫入、shell 指令、patch 套用要不要放行，應該由系統規則和使用者決定。

| 等級 | write_file | shell | apply_patch | 說明 |
|------|------------|-------|-------------|------|
| `suggest` | ⚠️ 需確認 | ⚠️ 需確認 | ⚠️ 需確認 | 最安全 |
| `auto-edit` | ✅ 自動 | ⚠️ 需確認 | ⚠️ 需確認 | 預設值 |
| `full-auto` | ✅ 自動 | ✅ 自動 | ✅ 自動 | 僅限信任環境 |

不管選哪個等級，刪除、提權、改動遠端、安裝套件這類高風險操作一律會先問你。

## 設計靈感

Aixlarity 不是從零幻想一套 AI IDE，而是把幾個成熟工具的設計拆開、重做成可讀的教學實作：

| 來源 | 學到的設計 | 對應原始碼 |
|------|-----------|-----------|
| [Claude Code](https://github.com/roger2ai/Claude-Code-Compiled) | Prompt 組裝、Tool trait、Trust 邊界、Skill 系統 | `prompt.rs`, `tools.rs`, `trust.rs`, `skills.rs` |
| [Gemini CLI](https://github.com/google-gemini/gemini-cli) | REPL 互動、Streaming、MCP、Token Caching | `main.rs`, `mcp.rs`, `cache.rs`, `output.rs` |
| [OpenAI Codex](https://github.com/openai/codex) | Sandbox 分級、Permission 模型、apply-patch | `tools/container.rs`, `agent/permissions.rs`, `tools/apply_patch.rs` |
| [Hermes Agent](https://github.com/NousResearch/hermes-agent) | 技能學習迴圈、雙重記憶、記憶安全掃描、Session 搜尋 | `skills.rs`, `tools/memory_tool.rs`, `tools/skill_manager.rs` |
| [agent-skills](https://github.com/addyosmani/agent-skills) | Persona 定義、引擎級工具限制、多 agent 協作 | `instructions.rs`, `coordinator.rs`, `.aixlarity/personas/` |

## 參考資源

- [Martin Fowler — Harness Engineering](https://martinfowler.com/articles/harness-engineering.html)
- [Anthropic — Effective harnesses for long-running agents](https://docs.anthropic.com)
- [OpenAI — Harness engineering: leveraging Codex](https://openai.com)

## 授權

Apache-2.0

---

<p align="center">
  <sub>Built by <a href="https://github.com/voidful">@voidful</a>：讓很多代理一起做同一個專案的開源 IDE。</sub>
</p>
