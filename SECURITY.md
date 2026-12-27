# 安全性問題回報與處理

Aixlarity 目前處於 1.0 版以前的開發階段，安全性修正會優先合併至 `main`。

## 如何私下回報

若專案已啟用 GitHub 私下回報功能，請從儲存庫的 Security 頁面提交。若無法使用，請先開一則只詢問安全聯絡方式的議題。請勿在公開議題中貼出可重現漏洞的細節、金鑰、配對碼、復原碼、登入連結、購買憑證或含有專案資料的操作紀錄。

私下回報時，請附上受影響的版本、作業系統、處理器架構、使用入口、重現步驟及實際影響。請使用測試專案和虛構資料，移除個人資訊與憑證。

## 需要特別檢查的部分

- 工作區信任、角色權限、MCP、外掛、掛鉤與工具核准。
- 多代理的工作目錄隔離、工單權限、沙箱、預算、驗收和整合。
- 子代理與工具回傳內容、指示交付、交接防護及工作階段重播。
- 桌面和瀏覽器的連線網址、旁觀者權限、模型服務憑證與本機語意檢查。
- 手機配對、帳號復原、遠端操作、訂閱驗單和權益還原。
- 自願回饋的同意、撤回、資料保留期限以及匯出權限。

修正時請附上可重現的測試，涵蓋允許和拒絕兩種情境。測試方式見[貢獻指南](CONTRIBUTING.md)。

## Reporting a vulnerability

Security fixes target `main` first. Use private vulnerability reporting in GitHub's Security tab when available. If it is unavailable, open a minimal public issue asking for a secure contact method. Keep reproduction details private.

Include the affected release or commit, OS, architecture, entry point, steps and impact in the private report. Use synthetic data. Remove credentials, access links, recovery and pairing codes, purchase tokens, recordings and private project details.

Include regression tests for authorized and unauthorized paths. Pay particular attention to agent permissions and isolation, untrusted handoffs, review and acceptance, local and guest access, mobile controls, subscription verification and voluntary feedback.
