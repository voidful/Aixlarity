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

中文介面、說明文件和版本說明都採用台灣用語。按鈕用「建立任務」、「查看進度」這樣的短句。說明功能時，要寫清楚誰會做什麼，例如「另一個 AI 會審查變更」。錯誤訊息要交代哪一步失敗、哪些變更已生效，以及接下來可以怎麼做。用詞與句型可參考 [localization-tw](https://github.com/voidful/localization-tw)、[Michelin](https://github.com/voidful/michelin) 和 [Apple 台灣的 Pages 介紹](https://www.apple.com/tw/pages/)。

| 情境 | 建議用詞 |
| --- | --- |
| 分工 | 一個目標可以拆成多項任務，再指派給代理。以「項」計數，例如「下一批可以開始 3 項任務」。 |
| 工作進度 | 代理回報完成 → 單獨檢查通過 → 已整合 → 已套用到專案。最後一步才會修改原專案。 |
| 審查與權限 | 代理審查程式碼，使用者核准或拒絕指令。別把核准寫成檢查通過。 |
| 服務與費用 | 用「已連線」表示狀態。「用量暫時受限」和「達到預算上限」要分開說明。 |
| 檔案與資料 | 用「檔案、資料夾、儲存、載入、預設」。程式內容寫「程式碼」，交易、商品和錯誤識別碼可用「代碼」。 |
| 按鈕與選單 | 原生 macOS 視窗用「檔案夾」、「拷貝」、「按一下」。共用網頁介面用「資料夾」、「複製」、「點選」。描述手機觸控時用「點一下」。系統選單名稱照畫面書寫。 |

保留既有英文版、技術名稱、指令、路徑、介接欄位和真實執行紀錄。翻譯顯示文字前先區分系統訊息與使用者輸入。服務商名稱、任務、檔名和工具回應都要照原文顯示。

```bash
node --test experiments/locale/taiwan.test.mjs
node experiments/locale/taiwan.mjs
AIXLARITY_LANG=zh-TW cargo test -p aixlarity --test taiwan
```

桌面版與瀏覽器共用 `crates/aixlarity-cli/ui/`，更新按鈕和提示後請執行 `(cd crates/aixlarity-cli/ui && npm test)`。macOS 選單翻譯在 `packaging/macos/zh-Hant.lproj/`。Linux 選單的繁中項目使用 `[zh_TW]`，可用 `desktop-file-validate packaging/linux/aixlarity.desktop` 檢查格式。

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

### 更新社群分享預覽圖

預覽圖使用中英文首頁的標誌、標題與協作時間軸。先安裝 Python Playwright、Chromium 和支援台灣繁體中文的字型，例如 Noto Sans CJK TC。執行下列指令後，請分別檢視 `docs/assets/aixlarity-card.png` 與 `docs/assets/aixlarity-card-en.png`，確認字型、換行和任務內容。第二次建置會依圖片內容更新各頁的分享網址。

```bash
node docs/build.mjs
python3 -B experiments/desktop/social_cards.py
node docs/build.mjs
node docs/validate.mjs
```

## 驗證多代理協作

從[操作路徑與測試對照表](experiments/verification/README.md)查詢改動會影響的流程。例如 `python3 -B experiments/verification/verify.py --path crates/aixlarity-cli/ui/planning.js` 會列出先看計畫、額度估算與官網預覽。加上 `--run` 才會執行測試。

先用範例專案或模擬代理檢查分工、用量上限、交接與復原。下列測試不用登入模型服務。

```bash
cargo build -p aixlarity
cargo test -p aixlarity --test supervised_goal
python3 -B experiments/desktop/handoff_checks.py --binary target/debug/aixlarity --suite controls
python3 -B experiments/desktop/supervision_checks.py --binary target/debug/aixlarity
```

改到指示追蹤、互審或使用者核准時，請確認旁觀者權限與專案擁有者分開，過期的核准無法套用到新的變更。[桌面版測試說明](experiments/desktop/README.md)列出跨瀏覽器的操作步驟和已知限制。

若改到手機遠端操作或訂閱，請依[手機版](mobile/README.md)和[中繼服務](cloud/README.md)說明準備測試環境，再分別執行 `(cd mobile && flutter test)` 和 `(cd cloud && npm run check && npm test)`。提交紀錄請分開列出模擬測試、真機驗證和商店交易結果。

## PR 規範

- 一個 PR 聚焦一項變更，並附上相關測試和說明文件。
- 如果修改了 Rust 程式碼，確保 `cargo test` 和 `cargo clippy` 都通過。
- 教學內容須符合實作進度。尚未實作的功能請標明「規劃中」。

## 授權

所有貢獻都會以 Apache-2.0 授權釋出。
