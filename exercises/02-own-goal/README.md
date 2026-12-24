# 練習 02：自己寫一個目標

## 目標

讀懂一個目標檔，看系統怎麼抓到代理的兩種錯誤，再把它改成自己的。

這裡的代理是假的：工單的 `instructions` 不是給模型看的說明，而是它照著做的腳本。所以每次的結果都一樣，也不花錢。

## 步驟

### Step 1：先讀，再猜

打開 [goal.json](goal.json)。裡面有四張工單：先說好價格怎麼寫，再同時寫價目表和折扣，最後印出收據。

腳本一行是一個動作。沒有標記的行，在工單第一次開始時執行；開頭有 `[2]` 的，只在第二次嘗試時執行。

執行之前，先猜猜看：

- 哪兩張工單會同時進行？
- 哪兩張第一次不會通過？各是為什麼？

### Step 2：執行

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

### Step 3：看誰說了謊

```bash
aixlarity goal ticket prices
aixlarity goal ticket discounts
```

- `prices` 第一次說「All prices are in the list.」，檢查卻發現少了 bread。
- `discounts` 順手改了 `README.md`，不在它的範圍裡，所以被退回。

兩張都在第二次通過。你沒有介入，因為系統已經把原因告訴代理。

再看所有發生過的事：

```bash
cat ~/.aixlarity/workspaces/shop-*/goals/*/journal.jsonl
```

找出 `prices` 失敗的那一行（`"type":"checked"`）。裡面的 `message` 就是代理收到的話。

### Step 4：確認專案還沒變

```bash
git status --short
aixlarity goal diff
```

第一個指令什麼都不會印出，第二個列出四個新檔案。確定要的話，執行 `aixlarity goal accept`；反悔時執行 `aixlarity goal undo`。

### Step 5：把它改壞

複製一份 `goal.json`，一次改一個地方，換一個 `title` 後再執行。腳本寫在 `instructions` 裡，行與行之間用 `\n` 分開：

| 改什麼 | 觀察 |
|--------|------|
| 刪掉 `prices` 裡兩行 `[2]` 開頭的腳本 | 代理第二次交回一樣的結果。接下來由誰處理？ |
| 把 `discounts` 的 `write` 改成 `["shop"]` | `prices` 和 `discounts` 還會同時進行嗎？ |
| 刪掉 `receipt` 的 `depends_on` | 它的檢查會過嗎？為什麼？ |
| 在 `prices` 的腳本最前面加一行 `ask rm -rf build` | 它會印出兩個指令讓你選。用 `deny` 那一個拒絕，再執行 `aixlarity goal resume` 繼續。其他工單有沒有等你？ |

### Step 6：寫自己的

選一件你專案裡的小事，寫成兩到四張工單。先用假代理確認工單的形狀對了：誰等誰、誰改哪些檔案、檢查在動工前會不會失敗。

確定之後，把 `executor` 改成 `claude`，並把 `instructions` 改寫成真正的說明。這一步會花錢，也會把專案內容送到 Anthropic，建議先在 `limits` 設 `"budget_usd": 1`。

## 自我檢查

- [ ] 我能說出一張工單的檢查，為什麼要在動工前失敗
- [ ] 我知道改到範圍外和檢查失敗時，代理各收到什麼訊息
- [ ] 我能從 `journal.jsonl` 說出一張工單經過哪些步驟
- [ ] 我寫的工單，每一張都有自己的檔案

欄位的完整說明在網站的[切工單](https://aixlarity.com/tickets/)，格式的定義在 `crates/aixlarity-core/src/goals/spec.rs`。
