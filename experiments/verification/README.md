# 從使用者操作找測試

[八篇長文與設計取捨](methods.md) · [從目標追查實際交付](../../.aixlarity/skills/explain-team/SKILL.md)

例如，修正「明明說要等我確認，卻直接動工」，先查 `consent`。如果還動到分工估算，可用檔名查出其他受影響的操作。路徑只涵蓋已登錄的行為，不會推斷任意程式碼的影響範圍。

```sh
python3 -B experiments/verification/verify.py
python3 -B experiments/verification/verify.py consent
python3 -B experiments/verification/verify.py --path crates/aixlarity-cli/ui/planning.js
python3 -B experiments/verification/verify.py history --json
python3 -B experiments/verification/verify.py --check
python3 -B experiments/verification/test_verify.py
```

預設只列出執行步驟。`--check` 只核對操作路徑、原始碼與腳本是否存在。正式執行要指定一或多條路徑，或明確選擇全部。請在可信任的專案副本執行。測試腳本會啟動本機程式、建立暫存資料、執行 Git 指令並在回送位址上啟動測試服務。

```sh
python3 -B experiments/verification/verify.py proof keys handoff oversight --run
python3 -B experiments/verification/verify.py --path crates/aixlarity-cli/ui/result.js --run
python3 -B experiments/verification/verify.py --all --release --run
```

## 環境與範圍

| 操作路徑 | 需要的工具 | 如何判斷 |
| --- | --- | --- |
| `start`、`keys`、`proof`、`handoff`、`oversight` | Python 3.10 以上、Git、Rust，事先備妥 Cargo 相依套件。執行工單需要可用的沙箱 | 用臨時專案、模擬代理或固定輸入驗證真實的執行程式。這組不需要付費帳號。 |
| `consent`、`history`、`compare`、`apply` | 上述工具及 Python Playwright 的 Chromium、WebKit、Firefox | 同時核對瀏覽器、執行程式和檔案狀態。`compare` 逐項核對 24 種雙視窗或大檔案操作，`apply` 另記錄過早送出時的請求數與提示。只在臨時專案套用與復原。 |
| `quota` | Python Playwright 和三種瀏覽器 | 使用實際介面和模擬額度。只檢查選擇與送出的參數。用 `keys` 另測伺服器。 |
| `site` | 上述瀏覽器。先執行 `node docs/build.mjs` 與 `node docs/validate.mjs` | 檢查兩種語言、四頁、三種寬度和三種引擎。測試時禁止對外傳送草稿。 |
| `phone` | 已準備好 [Flutter](../../mobile/README.md) 與 [Node.js 相依套件](../../cloud/README.md)，另需 Rust 執行程式 | 以暫存 Miniflare、測試用訂閱及本機專案交叉驗證 8 種組合。另依[手機測試說明](../mobile/README.md)驗證安裝檔。 |

## 查閱證據

每次執行都使用新資料夾。可用 `--out` 指定尚未建立的路徑。紀錄檔 `receipt.json` 包含測試項目、結束碼、檔案雜湊與整體狀態。用到 Rust 的路徑會由 Cargo 離線建置，選用該次建置回報的執行檔。畫面與案例明細放在對應的子資料夾。只在終端機輸出結果的路徑，會從通過的項目中擷取固定格式的結果存入 `summary.txt`，不保存一般執行紀錄。

```sh
python3 -B experiments/verification/verify.py consent keys --run --out target/check-001
python3 -B experiments/verification/verify.py --audit target/check-001
```

`--audit` 只讀取紀錄，重新核對登錄的原始碼、檔案與案例結果。這有助於察覺原始碼已更新、截圖遺失或測試結果不完整。只比對先前執行時留下的證據，不會替你重建程式、檢查電腦上其他安裝檔或認證紀錄的作者。若要確認新的版本，請用新的路徑再跑一次。

- `passed` 代表該輪測試符合登錄的條件。模擬結果無法說明真人滿意度、服務商帳單或正式版狀態。
- `failed` 代表至少一個指令失敗。先還原失敗操作，分辨產品問題與測試環境問題。
- `incomplete` 代表證據不足、測試還沒結束，或列管檔案在執行前後不同。先查看第一個缺少的結果，修正後換新資料夾重跑。覆蓋範圍限於登錄的來源和執行檔，未追蹤所有間接依賴。

[flows.py](flows.py) 是操作與原始碼的對照表。[verify.py](verify.py) 負責執行與核對檔案。[evidence.py](evidence.py) 逐項核對使用者看得到的結果。修改案例時，先讓錯誤版本在該條件下失敗，再更新腳本與 [test_verify.py](test_verify.py)。這套做法參考 Lauren Tan 的 [pstack 驗證指南](https://github.com/cursor/plugins/blob/aa9d1dfec8a1e0a24e6cd71fb4f85d8ce66e75cb/pstack/docs/guide/06-verify-and-ship.md) 與 [Loops You Can Trust](https://x.com/poteto/status/2069824386283319343)。
