# Muse Code 與 Grok Build 的連線檢查

這是獨立的相容性實驗。兩款工具都在評估中，尚未開放在 Aixlarity 派工、審查或分配額度。下列指令適用於 macOS、Linux 與 WSL 2，使用 Node.js 20 以上版本。

```sh
node experiments/acp/check.mjs
node --test experiments/acp/check.test.mjs
```

第一行只檢查 PATH 裡的絕對目錄有沒有可執行檔。第二行以替身程式驗證兩種指令、資料分段、失敗與逾時。都不會啟動原廠程式。

若想驗證自己安裝的版本，先確認原廠執行檔的來源與絕對路徑，再自行替換以下路徑。這一步會啟動指定的程式。檢查工具在暫存目錄只送一次 ACP `initialize`，不轉交金鑰、建立工作階段或傳送專案內容。暫存目錄沒有系統沙箱的隔離能力。原廠程式仍有目前使用者的權限，也可能自行連網。

```sh
node experiments/acp/check.mjs --probe muse /absolute/path/to/muse
node experiments/acp/check.mjs --probe grok /absolute/path/to/grok
```

`acp-v1` 只代表收到符合預期的版本回覆。`version-mismatch` 表示協定版本不同。其他結果表示未能確認，可能與原廠的版本、設定或啟動環境有關。無論結果如何都不會在 Aixlarity 啟用工具。

若要一併檢查是否宣告可載入工作階段，把 `--probe` 換成 `--capabilities`。結果中 `isolated` 是使用上方檢查參數的暫存目錄。Muse Code 回應成功後，這個選項會再開一個暫存目錄，用預設的記錄設定重測一次，列為 `defaultLog`。兩次都只做初始化。若 `loadSession` 為 `null`，代表程式沒有明確回答。

## 原廠程式離線實測 · 2026-12-27

在 Apple 晶片 Mac 上，從原廠的穩定版下載來源取得執行檔，逐一核對 SHA-256 和開發者簽章。另用 macOS 沙箱禁止連網、讀取使用者家目錄及存取鑰匙圈。前兩列先跑上面的檢查，再讀取初始化回覆的 `agentCapabilities.loadSession`。第三列用相同的初始化要求，單獨確認關閉記錄的影響。每次都使用獨立暫存目錄，沒有登入、建立工作階段或派工。

| 原廠程式 | 啟動參數 | ACP 版本 | 宣告可載入工作階段 |
| --- | --- | --- | --- |
| Muse Code 1.5.5 | `acp --no-session-log` | 1 | 否 |
| Grok Build 2.0.25 | `--no-auto-update agent stdio` | 1 | 是 |
| Muse Code 1.5.5 | `acp` | 1 | 是 |

同一版 Muse Code 的回覆會隨啟動參數改變。日後若要提供中斷續作，必須先確認這次連線的能力與使用者允許保留的記錄。這次沒有實際還原工作階段，也沒有驗證帳戶餘額或訂閱。

## 開放目標模式派工前要確認的事

- [Muse Code 的 ACP 介面](https://meta-models.github.io/muse-code-sdk/next/guides/editors-acp/)使用 `muse acp`，能否啟動取決於版本與設定。以 `muse login` 登入。檢查時不信任工作區、不儲存工作階段。開放派工前要確認沙箱內能否沿用登入，並確認權限詢問能交回使用者。[方案用量](https://dev.meta.ai/docs/muse-code/subscriptions)要分別考慮五小時與每週限制。
- [Grok Build 的 ACP 介面](https://docs.grok.com/build/cli/headless-scripting)使用 `grok agent stdio`。檢查時關閉自動更新。開放派工前要確認 [`grok login`](https://docs.grok.com/build/cli/reference) 的登入資料能否隔離、取消能否停止工作，以及如何辨識[不同方案的額度](https://docs.grok.com/build/agents-window/help/models-and-usage/usage-limits)。
- 兩者都要用隔離的測試專案，檢查拒絕高風險操作、限制寫入範圍、斷線後不重複派工及避免透支。不能從握手結果推算可用額度，或在登入失效時自動切到付費金鑰。

## English

This is an independent compatibility check for Muse Code and Grok Build on macOS, Linux and WSL 2 with Node.js 20+. Neither tool is available for ticket execution, review or quota allocation. The first two commands check absolute PATH directories and run offline stand-ins. They never launch the vendor programs.

The optional `--probe` commands start a trusted executable you specify by absolute path. They send only an ACP initialization request from a temporary directory without passing API keys, creating sessions or sending your project. The directory is not an OS sandbox. The executable runs with your privileges and may contact its vendor. The probe does not print vendor diagnostics.

Replace `--probe` with `--capabilities` to read the advertised `loadSession` flag. The first temporary run is labelled `isolated`. For Muse Code, a successful greeting triggers one further initialization with default logging in a fresh directory, labelled `defaultLog`. A null value means no explicit answer.

An `acp-v1` response only confirms the protocol version. A mismatch or missing reply does not establish incompatibility with all versions. Before enabling either tool, verify local login isolation, permission denials, write boundaries, cancellation, reconnect behavior and quota handling. For Muse, check both usage windows. For Grok, distinguish plan types. Never infer remaining usage from a greeting or silently switch to a paid key.

On December 27, 2026, the signed Apple silicon builds above replied with ACP v1 in separate macOS sandboxes with networking, home directories and Keychain access denied. We verified both vendor checksums and signatures. A separate inspection of the handshake found that Muse Code 1.5.5 advertised `loadSession` by default and disabled it with `--no-session-log`. Grok Build 2.0.25 advertised it with the tested arguments. Check each connection before promising a restart. We did not sign in, restore a session, dispatch work or verify subscription balances.
