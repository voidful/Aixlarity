# 實際任務回饋 · Task feedback

[English below](#english)

從目標畫面的 **?** 開啟**分享實際使用經驗**，或執行 `aixlarity feedback`。命令列只會列出連結，`--json` 另列介面和版本。表單可更改這兩個欄位。相同欄位出現兩次就不預填。自行編譯的程式會建議選擇「自行從原始碼建置的版本」。比較兩款工具前，可下載[離線紀錄表](https://aixlarity.com/participate/#compare)，保留在自己手邊。請勿把這份私人筆記附在回覆中。

直接用瀏覽器開啟 [index.html](index.html)。保留同一資料夾內的 feedback.js 和 feedback.css 就能離線填寫。選擇你最近一次實際任務，包括卡住或放棄的經驗。只有在相近條件下親自試過同一項任務，才比較其他工具。若試過多款，選其中最滿意的一款。

請先確認你使用的 **Aixlarity 介面與版本**，再選自己開發的產品類型。例如用 Android 預覽版追蹤網站修正進度，介面選「Android 手機預覽版」，產品選「網站或網頁應用程式」。手機瀏覽器開啟電腦頁面時選「瀏覽器」。嘗試連結自己的目標但配對失敗，仍可回報。只用過「離線試用」請選示範。版本不明可以選「其他版本或不確定」。

**預覽、複製、下載都不會送出回覆。** 你可以只在本機保留檔案。若要分享實際使用經驗，請選一種方式。示範和模擬結果請留在本機。

- **[官網私下送出](https://aixlarity.com/feedback/index.html?lang=zh-TW)。** 預覽實際回覆後，下載並私下保存獨立的撤回碼。另行同意後按「確認並私下送出」。免登入，保留 90 天，期間可[自行撤回](https://aixlarity.com/feedback/index.html?lang=zh-TW#withdraw)。隨機回覆代碼用來比對回覆。撤回碼可用來刪除你的回覆，請勿分享。[轉傳繁中邀請](https://aixlarity.com/participate/#invite)
- **私下寄送，免 GitHub 帳號。** 在預覽區選「下載 JSON」，再展開「用電子郵件私下分享」。自行開啟郵件程式，收件人填 `support@eric-lam.com`，只附上剛下載的 JSON，確認後再決定是否寄出。支援團隊會看到寄件地址、附件與自行填寫的內容，包含簽名檔。請移除不必要的個資，勿附上復原碼、配對碼、金鑰、專案資料或對話。若要撤回，請用同一個寄件信箱來信並註明原信日期。受邀者也可改用主辦人約定的私下管道。
- **自願公開。** 複製 JSON，開啟 GitHub 回饋表單，登入後自行貼上並送出。帳號和完整回覆都會公開，也可能被他人留存。

## 如何核對來源

1. 先決定這輪納入的版本、期間和參加條件。保留失敗經驗，勿依答案挑人。公開募集有自選偏差，請勿推論成全球使用者的偏好。以電子郵件收件時，只匯入回覆 JSON。請勿將寄件地址、信件內容或簽名檔寫入分析檔或核對清單。收到郵件本身無法證明是不同真人。
2. 只在儲存庫外保留必要的核對資料。將每份私下收到的 JSON 依序命名為 `private-1.json`、`private-2.json`。公開回覆可依議題編號命名為 `issue-123.json`，或另用 `--issues` 讀取已匯出的議題陣列。每則只需 `number`、`title`、`body`。請保留範本標題開頭和勾選同意的原文。同一份來源只匯入一次。
3. 執行下方指令產生待核對清單。主辦人核對原始回覆、本人實際使用的依據與同意狀態，例如已取得同意的觀察紀錄。以 `p1`、`p2` 等代號辨識不同的人。同一人跨管道沿用同一代號。每人事先約定一筆主要回覆，僅該筆填入 `person` 並將 `checkedRealUse` 改成 `true`。無法核對就保留 `false`。公開議題、隨機碼或雜湊值本身都無法證明是不同真人。若收到撤回要求，移除來源和相對應的核對列，再重新統計。
4. 用相同的來源檔和核對清單重新分析。回覆被修改、消失或與核對紀錄不符時，`review.stale` 會增加，該筆不列入。若同一人有多份相異的主要回覆，或同一回覆代碼對應多人，請先查清楚再重跑。不要覆寫已核對的清單。對外只公布適當彙整的結果，小樣本請合併或省略，切勿上傳原始檔、清單或可追溯個人的明細。事先約定保存期限，到期刪除私下資料。

核對比較結果時，確認本人確實在相近條件下使用過兩款工具處理同一項任務。沒有比較經驗的回覆仍保留在整體分母。若 JSON 內同一欄位重複出現，分析工具會排除該份回覆。若核對清單或整份議題匯出檔有重複欄位，分析會停止。請回查原始資料，勿自行挑選其中一個答案。

可以分別選擇 Muse Code 和 Grok Build。舊回覆中的 Cursor 與「其他」保留原分類。查看 `reviewed.byAlternative.muse.byTask.monitor` 可了解同一項進度追蹤任務的比較結果。`reviewed.byAlternative.grok.byDomain.web` 則只涵蓋網站產品。也可以從 `reviewed.byBuild["app-v0.10.0"].byAlternative` 查看指定版本。沒有對應回覆時不會產生該分類。請勿公開人數太少的分組。

## 官網收件與核對 · Reviewing website responses

參加有主辦人核對的試用時，受試者可在官網顯示「已收到」後選「只顯示試用核對碼」。這一步只在本機進行，不會再送出資料。核對畫面會隱藏答案和撤回碼。請在受試者另行同意後，私下比對這組 64 字元的核對碼和 `--online --draft` 清單裡的 `sha256`。應完整比對，不要只看開頭或結尾。這是經過欄位排序的回覆摘要，直接計算下載檔案的校驗碼會得到不同的結果。

比對相符只代表找到這份回覆。核對碼無法證明是不同真人、本人使用過產品或同意參與核對。請另行確認上述三點，再依前節程序填寫核對清單。請勿索取私人撤回碼、公開核對碼或要求受試者分享整份回覆畫面。

After a private submission is acknowledged, a consenting participant can choose **Show only the matching code**. Their browser hides the answers and withdrawal code and sends nothing further. Compare all 64 characters privately with the `sha256` column of `--online --draft`. The digest uses the normalized record in schema order. Hashing a formatted download produces a different value. A match only locates the response. Verify separate consent, observed use and unique participation before marking it reviewed. Never ask for a withdrawal code or a screenshot of the entire response. Keep codes private.

預設離線分析。經授權的主辦人可在已安裝 `cloud` 相依套件且登入 Wrangler 的電腦，加上 `--online`。每次都從獨立的回饋資料庫讀取仍有效的回覆。分析工具不會把原始資料寫入硬碟。輸出 `--draft` 時只列出核對用的編號、摘要值和空白核對欄位。官網編號以 `web-` 開頭。請勿用本機檔案替代或另存撤回碼。若同意參加核對的受試者出示自己的回覆檔，可在本機比對回覆摘要和實際參與依據。回覆代碼相同只代表同一份回覆。撤回後移除對應的私人核對紀錄，重新執行統計。

The analyzer stays offline by default. Authorized organizers with the cloud dependencies installed and a Wrangler login may add `--online` to any command. It reads current responses in memory through the private D1 view. A draft contains `web-N` receipts, digests and empty review fields. Match a consenting participant’s local JSON digest against their observed task separately. Never ask for withdrawal codes. Remove stale review rows after withdrawal and recompute. See [service handling and retention](../../cloud/feedback/README.md).

```sh
node experiments/feedback/analyze.mjs --online
```

## Commands · 操作指令

Node.js 20+ • offline • no API credentials. Run from the repository root. Use a private study folder outside this repository. Replace the path below. Omit either input flag if unused.

```sh
node experiments/feedback/analyze.mjs
STUDY="$HOME/aixlarity-study"
node experiments/feedback/analyze.mjs --responses "$STUDY/inbox" --issues "$STUDY/issues.json" --draft > "$STUDY/pending.json"
# Review pending.json privately and save the decisions as review.json.
node experiments/feedback/analyze.mjs --responses "$STUDY/inbox" --issues "$STUDY/issues.json" --review "$STUDY/review.json"
node experiments/feedback/analyze.mjs --responses "$STUDY/inbox" --issues "$STUDY/issues.json" --review "$STUDY/review.json" --summary zh-TW
```

用 `--summary zh-TW` 或 `--summary en` 查看本機摘要。進度和介入時機分開計算。選「看不出來」或「有時看得出來」的人列入分子，分母排除「沒遇到這種情況」。同一人兩題都遇到困難，排序時只計一次。摘要只列出至少 5 人的產品和任務組合，完整 JSON 仍含小樣本，兩者都只供主辦人私下檢視。

Use `--summary en` or `--summary zh-TW` for a local summary. Progress and intervention each count No and Sometimes and exclude Did not come up from their own denominator. A participant who struggled with both counts once when ranking scenarios. The summary lists product and task groups of at least five people. Full JSON also includes smaller groups. Keep both outputs private.

| 欄位 / Field | 如何解讀 | Interpretation |
| --- | --- | --- |
| `intake` | 收件數、格式或同意不符、示範、模擬、相同複本、回覆代碼相同但內容不同 | Incoming records, invalid or missing consent, demos, simulations, identical copies, conflicting codes |
| `selfReported.n` | 自述實際使用且回覆代碼無衝突的份數，包含已核對者。重新開啟表單會產生新的回覆代碼 | Distinct, unambiguous response codes claiming real use, including reviewed ones. Reloading generates a new code |
| `reviewed.n` | 主辦人核對、每人一筆的分母 | Denominator of distinct people checked by the organizer |
| `coordination.scenarios` | 依產品與任務分組，只計已核對的人。依看不清楚進度或介入時機的人數排序 | Verified participants by product and task, ranked by the number who struggled with progress or intervention |
| `paired` | 同一任務有比較工具的人數，含平手、皆不選與未決定 | Same-task comparisons, including ties, neither and unsure |
| `topRating` / `firstChoice` | 滿意度 5 分人數／比較後明確首選 Aixlarity 人數 | 5/5 satisfaction count / explicit Aixlarity preference among paired responses |
| `topAndPreferred` | 同時滿足 5 分、分數高於另一款工具、明確首選 | 5/5, higher than the alternative and explicitly preferred |
| `byDomain` / `byTask` / `bySurface` / `byAlternative` | 依產品、任務、介面、比較工具分組，含最大困難、進度辨識、介入時機與任務結果 | Breakdown by product, task, interface and alternative, including primary blocker, progress visibility, intervention and outcome |
| `byBuild` | 每個版本各自列出介面與比較工具的分母。`legacy` 為未詢問版本的舊表單，`source` 為自行建置，`unknown` 為其他或不確定 | Counts by Aixlarity build, with separate interface and alternative breakdowns. `legacy` marks forms predating this question, `source` custom builds, `unknown` other or unsure |
| `connection` | 僅計手機 App 嘗試連結自己目標的人。`linked` 是看到自己的目標，`attempted` 是未能連結 | Phone app users who saw their own goal (`linked`) or tried unsuccessfully to connect (`attempted`) |

分母為零時比例為 `null`。同時報告全部和有比較者的分母，勿將同意比較的人數當作全體。只有至少 500 位經核對的人全都符合 `topAndPreferred`，且沒有失效或爭議的核對紀錄，這一輪的 `goal.met` 才會成立。請一併報告尚未核對的數量。沒有輸入資料時，結果為 0 人。

`goal.met` 涵蓋整輪回覆，可能含多個版本。要描述單一版本達標，還需 `goal.singleBuildMet` 為真。這要求整輪已核對者都選擇同一個可辨識版本（`goal.singleBuild`）。版本由本人填寫，請在事先約定的核對流程中確認。新版表單採用 v2，舊版 v1 回覆與核對清單可以直接沿用，請勿補寫版本。手機版本只代表手機 App，未記錄配對電腦的版本。

## English

Open **?** in a goal and choose **Share feedback about a task**, or run `aixlarity feedback` for a link. The `--json` option includes the suggested interface and build. These fields are editable. Repeated hints stay blank. Local builds suggest the source option. The [offline worksheet](https://aixlarity.com/en/participate/#compare) is for your own notes. Keep it separate from any response.

Muse Code and Grok Build have separate options. Existing Cursor and Other responses keep their original category. Use `reviewed.byAlternative.muse.byTask.monitor` for progress monitoring or `reviewed.byAlternative.grok.byDomain.web` for web products. Use `reviewed.byBuild["app-v0.10.0"].byAlternative` to restrict comparisons to one release. Empty groups are absent. Keep small groups private.

Open [index.html](index.html) with its two sibling assets, feedback.js and feedback.css. Choose your most recent real task, even if it stalled. Compare only tools you personally used on that task under similar conditions. Choose the most satisfactory alternative if there were several.

Check the **Aixlarity interface and build** first. For example, when tracking a website fix from the Android companion, choose the Android preview and the web project category. Choose Browser if you used a phone browser. Failed attempts to connect your own goal count as experiences. Choose Demo if you only tried the offline demo. You can still respond without knowing the version.

**Previewing, copying and downloading send nothing.** You can keep the file locally. If you choose to share a real experience, use one method. Keep demos and simulations local.

- **[Private submission on the official site](https://aixlarity.com/feedback/index.html?lang=en).** Save the private withdrawal code separately. Review your real experience, consent and confirm. No sign-in. Responses expire after 90 days and you can [withdraw sooner](https://aixlarity.com/feedback/index.html?lang=en#withdraw). The private withdrawal code differs from the response ID. Never share the withdrawal code. [Copy the invitation](https://aixlarity.com/en/participate/#invite)
- **Private email, no GitHub account needed.** Choose Download JSON in the preview, then expand “Share privately by email”. Open your email app yourself, address a message to `support@eric-lam.com` and attach only the JSON you just downloaded. Review it before deciding whether to send it. Support will see your sender address, attachments and anything you write, including your signature. Remove unnecessary personal details and leave out recovery codes, pairing codes, keys, projects and chats. To request withdrawal, write from the same email account and mention the original date. Invited participants may use their organizer’s private channel instead.
- **Optional public post.** Copy the JSON, open the GitHub form, sign in, paste and submit manually. Your account and response will be public and others may retain copies.

1. Define the product version, study window and eligibility criteria before seeing answers. Include failures. Voluntary samples are subject to selection bias. Import only the response JSON from emailed feedback. Keep sender addresses, email messages and signatures out of the analysis and review sheet. An email alone cannot verify a distinct person.
2. Keep private data outside the checkout. Save private responses as `private-1.json`, `private-2.json`, etc. Use `issue-123.json` for a public response from issue 123, or supply an exported array with `number`, `title` and `body` via `--issues`. The importer expects the issue template title prefix, JSON block and checked public consent. Import each source once.
3. Run the commands above. Review the original receipt, consent and evidence of personal use, such as a consented observation. Assign the same local `person` alias (e.g. `p1`) across channels. Mark `checkedRealUse` true for one preselected primary response per person. Leave uncertain entries unchecked. Public posts, random codes and content hashes alone cannot verify unique people. For withdrawals, remove the source and its review row and rerun.
4. Preserve the reviewed sheet. Each checked receipt binds to a SHA-256 digest of its normalized answers. Edited or missing sources become stale and are excluded. Resolve conflicting people or multiple different approved responses per person before reporting. Agree on a deletion date, then remove private records. Publish only aggregates. Suppress small groups, raw responses and the review sheet.

For comparisons, check that the person used both tools on the same task under similar conditions. Keep unpaired responses in the overall denominator. An answer with duplicate JSON keys is excluded. Duplicate keys in a review sheet or the issue export itself stop the analysis. Check the original source before resolving any conflict.

Report both all-participant and paired denominators, plus unconfirmed receipts. Shares are fractions or `null` for empty groups. With no inputs the tool counts zero. The reviewed cohort meets the target only if at least 500 people were checked, every one meets `topAndPreferred`, and no reviewed sources are stale or disputed. This describes that cohort alone.

`goal.met` covers the whole cohort and may span versions. A single-build claim also requires `goal.singleBuildMet`. It holds only when everyone reviewed selected the same identified build (`goal.singleBuild`). Verify the reported build during the agreed review. The v2 reader accepts original v1 responses and review sheets unchanged. Leave legacy answers intact. Mobile builds describe the phone app only. The linked desktop version is not collected.

## 連結預填 · Optional link hints

主辦人可在連結末尾加入下列片段，預填可修改的介面與版本。僅能預填表單中的選項，請勿在網址中加入回覆代碼、撤回碼、帳號或其他個人資料。片段不會送到伺服器，也無法代填評分、實際使用或同意欄位。

Organizers can append one of these fragments to a form link to suggest an editable interface and build. Only listed selections are accepted. Keep response codes, withdrawal codes, accounts and other identifiers out of the URL. Fragments stay off the server and cannot fill in ratings, real-use claims or consent.

- 桌面版 · Desktop [0.25.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.25.0) · [0.24.1](index.html?lang=zh-TW#surface=desktop&build=app-v0.24.1) · [0.24.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.24.0) · [0.23.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.23.0) · [0.22.1](index.html?lang=zh-TW#surface=desktop&build=app-v0.22.1) · [0.22.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.22.0) · [0.21.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.21.0) · [0.20.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.20.0) · [0.19.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.19.0) · [0.18.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.18.0) · [0.17.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.17.0) · [0.16.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.16.0) · [0.15.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.15.0) · [0.14.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.14.0) · [0.13.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.13.0) · [0.12.1](index.html?lang=zh-TW#surface=desktop&build=app-v0.12.1) · [0.12.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.12.0) · [0.11.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.11.0) · [0.10.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.10.0) · [0.9.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.9.0) · [0.8.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.8.0) · [0.7.0](index.html?lang=zh-TW#surface=desktop&build=app-v0.7.0)
- iOS 預覽版 · iOS preview [1.0.0+7](index.html?lang=en#surface=ios&build=mobile-1.0.0-7) · [1.0.0+6](index.html?lang=en#surface=ios&build=mobile-1.0.0-6) · [1.0.0+5](index.html?lang=en#surface=ios&build=mobile-1.0.0-5) · [1.0.0+4](index.html?lang=en#surface=ios&build=mobile-1.0.0-4) · [1.0.0+3](index.html?lang=en#surface=ios&build=mobile-1.0.0-3) · [1.0.0+2](index.html?lang=en#surface=ios&build=mobile-1.0.0-2) · [1.0.0+1](index.html?lang=en#surface=ios&build=mobile-1.0.0-1)
- Android 預覽版 · Android preview [1.0.0+7](index.html?lang=en#surface=android&build=mobile-1.0.0-7) · [1.0.0+6](index.html?lang=en#surface=android&build=mobile-1.0.0-6) · [1.0.0+5](index.html?lang=en#surface=android&build=mobile-1.0.0-5) · [1.0.0+3](index.html?lang=en#surface=android&build=mobile-1.0.0-3) · [1.0.0+2](index.html?lang=en#surface=android&build=mobile-1.0.0-2) · [1.0.0+1](index.html?lang=en#surface=android&build=mobile-1.0.0-1)

## Offline checks · 離線檢查

```sh
node --test experiments/feedback/analyze.test.mjs
# Optional browser check using Python Playwright with installed Chrome.
python3 experiments/feedback/test_flow.py
node docs/build.mjs
python3 -B experiments/feedback/test_online.py --browser chromium
for browser in chromium firefox webkit; do
  python3 -B experiments/feedback/test_worksheet.py --browser "$browser"
done
```

離線紀錄表測試會停用 JavaScript，並在開啟檔案前封鎖 HTTP 和 HTTPS 請求。WebKit 的離線模擬也會擋下本機檔案，所以載入後才切換為離線。三種瀏覽器都要在離線狀態下填寫，整趟只能讀取紀錄表本身。測試資料不會加入回饋統計。

The worksheet test disables JavaScript and blocks HTTP and HTTPS before opening the file. WebKit’s offline emulator also blocks local files, so it switches offline immediately after loading. All three engines must be offline before filling the sheet. The sheet itself is the only allowed request. Test data stays out of the feedback counts.
