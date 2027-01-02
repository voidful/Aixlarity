---
name: verify-aixlarity
description: "從使用者操作查找並執行 Aixlarity 的本機驗證。Use when changing Aixlarity itself, or checking whether its workflow still works."
license: Apache-2.0
metadata:
  aixlarity:
    tags: [verification, regression, workflow]
    related_skills: [explain-team, tdd, systematic-debugging]
---

# 驗證 Aixlarity 的操作流程

先用一句話寫出使用者會做什麼、畫面或檔案應該怎麼變、哪一件事絕對不能發生。只查專案中與這個決定有關的部分。

在專案根目錄執行 `python3 -B experiments/verification/verify.py` 查看操作路徑。用 `--path crates/aixlarity-cli/ui/planning.js` 查詢特定檔案，或直接指定 `history` 查看步驟、預期結果與復原方式。查不到時，請先檢查實際入口，補上可重現的反例與測試。

1. 對照使用者的語言、裝置、登入狀態與操作順序，先重現一個失敗。不要用真實金鑰、商店帳號或正在工作的專案。
2. 在可信任的原始碼與本機測試環境中，對選取的路徑加上 `--run`。例如 `python3 -B experiments/verification/verify.py proof history --run`。需要額外工具時先看 `experiments/verification/README.md`。
3. 開啟本次輸出資料夾的 `receipt.json`。用 `python3 -B experiments/verification/verify.py --audit 資料夾路徑` 比對目前的原始碼與已保存的結果。另核對測試時使用的執行檔、畫面和舊版失敗的步驟。檢查窄畫面、鍵盤與中斷後恢復，確認沒發生越權操作。只回報必要的狀態、證據位置與限制。
4. 若檔案在測試期間變更、證據缺漏或無法重現，標示「尚未驗證」。同一個問題再次發生時，把反例補進對應測試。不要放寬驗收條件。

需要解釋特定目標時，改用 `explain-team` 查閱原始紀錄。模擬結果、真人回饋、真機驗證及正式上架要分開說明。
