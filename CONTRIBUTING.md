# 貢獻指南 / Contributing Guide

感謝你對 Aixlarity 的興趣！這是一個教學專案，歡迎各種形式的貢獻。

## 貢獻方式

### 🟢 最容易開始的貢獻

- **修正錯字或翻譯問題**：網站以台灣繁體中文為主，產品和使用說明另有英文版。歡迎針對不自然的用詞提出 PR。
- **補充練習題**：在 `exercises/` 目錄新增動手練習。
- **新增 Skill**：在 `.aixlarity/skills/` 目錄新增可重用技能，格式參考 `code-review/SKILL.md`。

### 🟡 中等難度

- **新增教學章節**：網站只講兩個主題：怎麼做多代理協作的 harness，以及代理的工具使用。在 `docs/chapters/` 新增 HTML 章節，並更新 `manifest.json`。
- **改善現有章節**：補充原始碼對照、修正文件與實作不符之處。
- **英文翻譯**：目前文件以繁中為主，歡迎翻譯重要章節。

### 🔴 需要 Rust 經驗

- **接上另一家代理**：在 `crates/aixlarity-core/src/goals/` 實作 `Executor`，做法見[接上一家代理](https://aixlarity.com/executors/)。
- **改善派工、驗收或沙箱**：同一個資料夾，先讀 `goals.rs` 開頭的模組說明。
- **內建代理的工具**：在 `crates/aixlarity-core/src/tools/` 實作 `Tool`。
- **寫測試**：為現有功能補充單元測試。

## 開發環境設定

```bash
# 下載原始碼
git clone https://github.com/voidful/Aixlarity.git
cd Aixlarity

# 編譯
cargo build

# 測試
cargo test

# 檢查程式碼
cargo clippy
cargo fmt --check

# 預覽文件網站
node docs/build.mjs
python3 -m http.server 8000 --directory docs
```

也可以在 GitHub 儲存庫依序選擇「Code」→「Codespaces」→「Create codespace」。

## 台灣繁體中文用詞

中文介面、說明文件和版本說明都採用台灣用語。編修時可參考 [Michelin](https://github.com/voidful/michelin) 的台灣繁體中文文案指南。先看讀者要做什麼，再決定怎麼寫。錯誤訊息要交代哪一步失敗、哪些變更已生效，以及接下來可以怎麼做。

| 情境 | 建議用詞 |
| --- | --- |
| 工作進度 | 代理回報完成 → 單獨檢查通過 → 已整合 → 已套用到專案。最後一步才會修改原專案。 |
| 審查與權限 | 代理審查程式碼，使用者核准或拒絕指令。別把核准寫成檢查通過。 |
| 服務與費用 | 用「已連線」表示狀態。「用量暫時受限」和「達到預算上限」要分開說明。 |
| 檔案與資料 | 用「檔案、資料夾、儲存、載入、預設」。程式內容寫「程式碼」，交易、商品和錯誤識別碼可用「代碼」。 |

保留既有英文版、技術名稱、指令、路徑、介接欄位和真實執行紀錄。翻譯顯示文字前先區分系統訊息與使用者輸入。服務商名稱、任務、檔名和工具回應都要照原文顯示。

```bash
node --test experiments/locale/taiwan.test.mjs
node experiments/locale/taiwan.mjs
AIXLARITY_LANG=zh-TW cargo test -p aixlarity --test taiwan
```

在 Linux 上可執行 `python3 -B experiments/locale/linux_editor.py` 檢查較早的編輯器版。測試只在暫存資料夾模擬安裝、移除和 WSL 啟動提示。它會檢查原有的 `aixlarity` 指令有沒有被覆寫或刪除。若已安裝 `desktop-file-validate`，也會檢查選單檔。編輯 `.desktop` 檔時，請保留其他語言的翻譯，繁中選單使用 `[zh_TW]`。

若已建置 Electron 開發版、`aixlarity-ide/out` 和 Rust 發行版，可執行 `node aixlarity-ide/test/aixlarity/taiwan-window.mjs`。測試會用獨立的暫存資料夾開啟繁中與英文視窗，檢查多個對話、鍵盤操作、金鑰狀態和工作區權限。它不會向模型傳送訊息。

自動檢查只找常見用詞。送出前請在實際畫面讀一遍，確認數字、權限、限制和按鈕名稱都與程式行為一致。

## Skill 貢獻格式

新增 Skill 時請遵循以下格式（與 [Hermes Agent](https://github.com/NousResearch/hermes-agent) 相容）：

```markdown
---
name: your-skill-name
description: "一句話描述何時使用這個 skill"
version: 1.0.0
author: Your Name
license: Apache-2.0
metadata:
  aixlarity:
    tags: [tag1, tag2]
    related_skills: [existing-skill-name]
---

# Skill Title

## Core Principle
一句話核心原則。

## When to Use
何時啟用。

## Process
具體步驟。
```

## 教學章節貢獻格式

新增章節請依序完成以下步驟。

1. 在 `docs/chapters/` 建立 `your-chapter-id.html`。
2. 使用現有章節的 HTML 結構（`chapter-header` → `content-body`）。上一頁、下一頁和本章內容會自動產生。
3. 在 `docs/chapters/manifest.json` 的適當位置加上一項，包含給搜尋結果看的標題和說明。
4. 章節最後註明對應的原始碼。例子要用實際執行過的輸出。
5. 網站的內容改在 `docs/chapters/`，改完執行 `node docs/build.mjs` 產生網頁，兩邊一起 commit。再執行 `node docs/validate.mjs`，它會檢查網頁是不是最新的，以及章節、練習、原始碼和圖片的連結。

## 編輯器版（VS Code fork）

[開發計畫](https://aixlarity.com/roadmap/)裡目前沒有 `aixlarity-ide/` 的新功能，以修正問題為主。修改後執行：

```bash
cd aixlarity-ide
npm run test-aixlarity-quality     # 文件、原始碼和功能的檢查，CI 也會執行
npm run test-aixlarity-contracts   # 各個模型的行為
npm run test-aixlarity-ui          # 啟動 Electron 實際操作
npm run test-aixlarity-submission  # 發布前的檢查
```

macOS 版要讓使用者下載後直接開啟，維護者需要在 GitHub Actions 設定 `MACOS_CERTIFICATE_P12`、`MACOS_CERTIFICATE_PASSWORD`、`APPLE_ID`、`APPLE_APP_SPECIFIC_PASSWORD` 和 `APPLE_TEAM_ID`，發布流程才會簽章並送交 Apple 公證。

## PR 規範

- 一個 PR 做一件事。不要混合文件修改和程式碼修改。
- 如果修改了 Rust 程式碼，確保 `cargo test` 和 `cargo clippy` 都通過。
- 教學內容須符合實作進度。尚未實作的功能請標明「規劃中」。

## 授權

所有貢獻都會以 Apache-2.0 授權釋出。
