# 貢獻指南 / Contributing Guide

感謝你對 Aixlarity 的興趣！這是一個教學專案，歡迎各種形式的貢獻。

## 貢獻方式

### 🟢 最容易開始的貢獻

- **修正錯字或翻譯問題**：文件全站繁體中文，如果發現用詞不自然或簡體用語，歡迎提 PR。
- **補充練習題**：在 `exercises/` 目錄新增動手練習。
- **新增 Skill**：在 `.aixlarity/skills/` 目錄新增可重用技能，格式參考 `code-review/SKILL.md`。

### 🟡 中等難度

- **新增教學章節**：網站只講兩個主題：怎麼做多代理協作的 harness，以及代理的工具使用。在 `docs/chapters/` 新增 HTML 章節，並更新 `manifest.json`。
- **改善現有章節**：補充原始碼對照、修正文實落差。
- **英文翻譯**：目前文件以繁中為主，歡迎翻譯重要章節。

### 🔴 需要 Rust 經驗

- **接上另一家代理**：在 `crates/aixlarity-core/src/goals/` 實作 `Executor`，做法見[接上一家代理](https://aixlarity.com/executors/)。
- **改善派工、驗收或沙箱**：同一個資料夾，先讀 `goals.rs` 開頭的模組說明。
- **內建代理的工具**：在 `crates/aixlarity-core/src/tools/` 實作 `Tool`。
- **寫測試**：為現有功能補充單元測試。

## 開發環境設定

```bash
# 克隆
git clone https://github.com/voidful/Aixlarity.git
cd Aixlarity

# 編譯
cargo build

# 測試
cargo test

# Lint
cargo clippy
cargo fmt --check

# 預覽文件網站
python3 -m http.server 8000 --directory docs
```

或使用 GitHub Codespaces（零設定）：點 repo 頁面的 "Code" → "Codespaces" → "Create codespace"。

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

新增章節時：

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

macOS 版要讓使用者下載後直接打開，維護者需要在 GitHub Actions 設定 `MACOS_CERTIFICATE_P12`、`MACOS_CERTIFICATE_PASSWORD`、`APPLE_ID`、`APPLE_APP_SPECIFIC_PASSWORD` 和 `APPLE_TEAM_ID`，發布流程才會簽章並送交 Apple 公證。

## PR 規範

- 一個 PR 做一件事。不要混合文件修改和程式碼修改。
- 如果修改了 Rust 程式碼，確保 `cargo test` 和 `cargo clippy` 都通過。
- 如果新增了教學內容，確保文實相符：不要寫「已完成」的功能描述來形容還在規劃中的特性。

## 授權

所有貢獻都會以 Apache-2.0 授權釋出。
