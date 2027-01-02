# 練習 02：自己寫一個目標

## 目標

讀懂一個目標檔，看系統怎麼抓到代理的兩種錯誤，再把它改成自己的。

這個練習使用模擬代理，直接執行任務 `instructions` 裡的腳本。每次執行的結果相同，也不會使用模型額度。

## 步驟

### 第 1 步　找出可以同時做的工作

開啟 [goal.json](goal.json)。四項任務先約定價格格式，再分頭處理價目表和折扣，最後產生收據。

腳本一行是一個動作。沒有標記的行，在任務第一次開始時執行；開頭有 `[2]` 的，只在第二次嘗試時執行。

執行之前，先猜猜看：

- 哪兩項任務會同時進行？
- 哪兩項任務第一次不會通過？各是為什麼？

### 第 2 步　執行

建立一個練習用的專案，並允許 Aixlarity 在裡面執行指令：

```bash
mkdir shop && cd shop && git init
echo "# Shop" > README.md && git add README.md && git commit -m "Start"
aixlarity trust set trusted "$PWD"
```

把 `goal.json` 的路徑換成你電腦上的位置：

```bash
aixlarity goal run ~/Aixlarity/exercises/02-own-goal/goal.json --yes
```

大約 11 秒就會做完。

### 第 3 步　核對代理回報和驗收結果

```bash
aixlarity goal ticket prices
aixlarity goal ticket discounts
```

- `prices` 第一次說「All prices are in the list.」，檢查卻發現少了 bread。
- `discounts` 順手改了 `README.md`，不在它的範圍裡，所以被退回。

兩項任務都在第二次通過。你沒有介入，因為系統已經把原因告訴代理。

再看所有發生過的事：

```bash
cat ~/.aixlarity/workspaces/shop-*/goals/*/journal.jsonl
```

找出 `prices` 失敗的那一行（`"type":"checked"`）。裡面的 `message` 就是代理收到的話。

### 第 4 步　確認專案還沒變

```bash
git status --short
aixlarity goal diff
```

第一個指令什麼都不會印出，第二個列出四個新檔案。確定要的話，執行 `aixlarity goal accept`；反悔時執行 `aixlarity goal undo`。

### 第 5 步　刻意讓驗收失敗

複製一份 `goal.json`，一次改一個地方，換一個 `title` 後再執行。腳本寫在 `instructions` 裡，行與行之間用 `\n` 分開：

| 改什麼 | 觀察 |
|--------|------|
| 刪掉 `prices` 裡兩行 `[2]` 開頭的腳本 | 代理第二次交回一樣的結果。接下來由誰處理？ |
| 把 `discounts` 的 `write` 改成 `["shop"]` | `prices` 和 `discounts` 還會同時進行嗎？ |
| 刪掉 `receipt` 的 `depends_on` | 它的檢查會過嗎？為什麼？ |
| 在 `prices` 的腳本最前面加一行 `ask rm -rf build` | 先執行 `aixlarity goal waits --source prices`，看看哪些任務在等你回覆。選擇畫面上的 `deny` 指令拒絕這項請求，再執行 `aixlarity goal resume` 繼續。 |

### 第 6 步　寫自己的

選一件你專案裡的小事，寫成兩到四項任務。先用模擬代理確認每項任務在等誰、能改哪些檔案，以及工作開始前驗收是否會失敗。

確定之後，把 `executor` 改成 `claude`，並把 `instructions` 改寫成真正的說明。這一步會花錢，也會把專案內容送到 Anthropic，建議先在 `limits` 設 `"budget_usd": 1`。

## 自我檢查

- [ ] 我能說出一項任務的檢查，為什麼要在動工前失敗
- [ ] 我知道改到範圍外和檢查失敗時，代理各收到什麼訊息
- [ ] 我能從 `journal.jsonl` 說出一項任務經過哪些步驟
- [ ] 我寫的任務，每一項都有自己的檔案

欄位的完整說明在網站的[拆分任務](https://aixlarity.com/tickets/)，格式的定義在 `crates/aixlarity-core/src/goals/spec.rs`。
