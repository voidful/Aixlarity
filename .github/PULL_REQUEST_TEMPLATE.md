## 變更目的 / Summary

這次改善了哪一段協作流程？使用者會看到什麼變化？

## 驗證 / Validation

請勾選實際執行的項目，並註明哪些情境尚未驗證。

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `(cd crates/aixlarity-cli/ui && npm test)`
- [ ] `node docs/validate.mjs`
- [ ] `node experiments/locale/taiwan.mjs`
- [ ] `(cd cloud && npm run check && npm test)`
- [ ] `(cd mobile && flutter test)`

## 協作與權限 / Collaboration and permissions

- [ ] 任務相依性、額度限制與核准範圍符合預期。
- [ ] 分開標示模擬代理、真實模型與真人操作的結果。
- [ ] 截圖、執行紀錄和安裝套件已排除金鑰、連線網址和專案私密內容。
- [ ] 使用說明與實際功能一致，並已更新相關測試。

## 可重現的結果 / Evidence

請附上重現步驟、預期結果和實際結果。
