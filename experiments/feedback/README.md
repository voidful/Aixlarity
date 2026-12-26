# 實際任務回饋 · Task feedback

[English below](#english)

直接用瀏覽器開啟 [index.html](index.html)。保留同一資料夾內的 feedback.js 和 feedback.css 就能離線填寫。選擇你最近一次實際任務，包括卡住或放棄的經驗。只有在相近條件下親自試過同一項任務，才比較其他工具。若試過多款，選其中最滿意的一款。

**預覽、複製、下載都不會送出回覆。** 受邀者可依約定的私下管道交給主辦人。自願公開的人可以預覽後開啟 GitHub 回饋表單，自行貼上 JSON 並送出。這一步需要登入，帳號和完整回覆都會公開，也可能被他人留存。請勿分享專案、個資、對話或金鑰。

## 如何核對來源

1. 先決定這輪納入的版本、期間和參加條件。保留失敗經驗，勿依答案挑人。公開募集有自選偏差，請勿推論成全球使用者的偏好。
2. 只在儲存庫外保留必要的核對資料。將每份私下收到的 JSON 依序命名為 `private-1.json`、`private-2.json`。公開回覆可依議題編號命名為 `issue-123.json`，或另用 `--issues` 讀取已匯出的議題陣列。每則只需 `number`、`title`、`body`。請保留範本標題開頭和勾選同意的原文。同一份來源只匯入一次。
3. 執行下方指令產生待核對清單。主辦人核對原始回覆、本人實際使用的依據與同意狀態，例如已取得同意的觀察紀錄。以 `p1`、`p2` 等代號辨識不同的人。同一人跨管道沿用同一代號。每人事先約定一筆主要回覆，僅該筆填入 `person` 並將 `checkedRealUse` 改成 `true`。無法核對就保留 `false`。公開議題、隨機碼或雜湊值本身都無法證明是不同真人。若收到撤回要求，移除來源和相對應的核對列，再重新統計。
4. 用相同的來源檔和核對清單重新分析。回覆被修改、消失或與核對紀錄不符時，`review.stale` 會增加，該筆不列入。若同一人有多份相異的主要回覆，或同一代碼對應多人，請先查清楚再重跑。不要覆寫已核對的清單。對外只公布適當彙整的結果，小樣本請合併或省略，切勿上傳原始檔、清單或可追溯個人的明細。事先約定保存期限，到期刪除私下資料。

## Commands · 操作指令

Node.js 20+ • offline • no API credentials. Run from the repository root. Use a private study folder outside this repository. Replace the path below. Omit either input flag if unused.

```sh
node experiments/feedback/analyze.mjs
STUDY="$HOME/aixlarity-study"
node experiments/feedback/analyze.mjs --responses "$STUDY/inbox" --issues "$STUDY/issues.json" --draft > "$STUDY/pending.json"
# Review pending.json privately and save the decisions as review.json.
node experiments/feedback/analyze.mjs --responses "$STUDY/inbox" --issues "$STUDY/issues.json" --review "$STUDY/review.json"
```

| 欄位 / Field | 如何解讀 | Interpretation |
| --- | --- | --- |
| `intake` | 收件數、格式或同意不符、示範、模擬、相同副本、相同代碼卻內容不同 | Incoming records, invalid or missing consent, demos, simulations, identical copies, conflicting codes |
| `selfReported.n` | 自述實際使用且代碼無衝突的回覆，包含已核對者。重新開啟會產生新碼 | Distinct, unambiguous response codes claiming real use, including reviewed ones. Reloading generates a new code |
| `reviewed.n` | 主辦人核對、每人一筆的分母 | Denominator of distinct people checked by the organizer |
| `paired` | 同一任務有比較工具的人數，含平手、皆不選與未決定 | Same-task comparisons, including ties, neither and unsure |
| `topRating` / `firstChoice` | 滿意度 5 分人數／比較後明確首選 Aixlarity 人數 | 5/5 satisfaction count / explicit Aixlarity preference among paired responses |
| `topAndPreferred` | 同時滿足 5 分、分數高於另一款工具、明確首選 | 5/5, higher than the alternative and explicitly preferred |
| `byDomain` / `byTask` / `bySurface` / `byAlternative` | 依產品、任務、介面、比較工具分組，含最大困難、進度辨識、介入時機與任務結果 | Breakdown by product, task, interface and alternative, including primary blocker, progress visibility, intervention and outcome |

分母為零時比例為 `null`。同時報告全部和有比較者的分母，勿將同意比較的人數當作全體。只有至少 500 位經核對的人全都符合 `topAndPreferred`，且沒有失效或爭議的核對紀錄，這一輪的 `goal.met` 才會成立。請一併報告尚未核對的數量。沒有輸入資料時，結果為 0 人。

## English

Open [index.html](index.html) with its two sibling assets, feedback.js and feedback.css. Choose your most recent real task, even if it stalled. Compare only tools you personally used on that task under similar conditions. Choose the most satisfactory alternative if there were several.

**Previewing, copying and downloading send nothing.** Invited participants can use their organizer’s private channel. Public sharing is voluntary. The GitHub form needs sign-in and manual pasting and submission. Your account and response will be public and others may retain copies. Leave out personal details, projects, chats and credentials.

1. Define the product version, study window and eligibility criteria before seeing answers. Include failures. Voluntary samples are subject to selection bias.
2. Keep private data outside the checkout. Save private responses as `private-1.json`, `private-2.json`, etc. Use `issue-123.json` for a public response from issue 123, or supply an exported array with `number`, `title` and `body` via `--issues`. The importer expects the issue template title prefix, JSON block and checked public consent. Import each source once.
3. Run the commands above. Review the original receipt, consent and evidence of personal use, such as a consented observation. Assign the same local `person` alias (e.g. `p1`) across channels. Mark `checkedRealUse` true for one preselected primary response per person. Leave uncertain entries unchecked. Public posts, random codes and content hashes alone cannot verify unique people. For withdrawals, remove the source and its review row and rerun.
4. Preserve the reviewed sheet. Each checked receipt binds to a SHA-256 digest of its normalized answers. Edited or missing sources become stale and are excluded. Resolve conflicting people or multiple different approved responses per person before reporting. Agree on a deletion date, then remove private records. Publish only aggregates. Suppress small groups, raw responses and the review sheet.

Report both all-participant and paired denominators, plus unconfirmed receipts. Shares are fractions or `null` for empty groups. With no inputs the tool counts zero. The reviewed cohort meets the target only if at least 500 people were checked, every one meets `topAndPreferred`, and no reviewed sources are stale or disputed. This describes that cohort alone.

## Offline checks · 離線檢查

```sh
node --test experiments/feedback/analyze.test.mjs
# Optional browser check using Python Playwright with installed Chrome.
python3 experiments/feedback/test_flow.py
```

The tests create temporary fixtures only. 測試資料僅供測試，不會加入回饋統計。
