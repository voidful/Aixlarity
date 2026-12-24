# 練習 01：一次指揮很多代理

## 目標

指揮 10 個代理完成 30 張工單，觀察一個代理變成很多個時，harness 要多做哪些事：派工、驗收、整合、退回，以及中斷後接續。

這個練習使用照著腳本走的假代理，不需要帳號或 API 金鑰，也不花錢。

## 前提

- 已安裝 `aixlarity`（步驟在 [README](../../README.md#快速開始)）
- 電腦上有 `git`
- 使用 macOS 或 Linux。Windows 請在 WSL2 裡做，這個方式還沒有測試過

## 步驟

### Step 1：打開畫面

先建立一個練習用的專案，不要用你正在工作的專案：

```bash
mkdir recipes && cd recipes && git init
echo "# Recipes" > README.md && git add README.md && git commit -m "Start"
aixlarity ui
```

瀏覽器打開後，按 **I trust this project**，再按頁面下方的 **Open the demo**。

不想自己建專案的話，在任何 repository 以外的資料夾執行 `aixlarity ui`，按 **Try the demo**，Aixlarity 會替你準備一個。

### Step 2：先看計畫，還不要開始

- 外框是實線的工單可以馬上開始，虛線的在等別的工單。點一張虛線的，看它在等誰。
- 右欄的長條圖是「開幾個代理要多久」。點不同的數字，找出從第幾個開始，再多也快不了多少。

**想一想**：為什麼 30 張工單開 30 個代理，不會快 30 倍？

### Step 3：開始，然後處理三種狀況

按 **Start 10 agents**。示範會安排這些狀況：

| 工單 | 發生什麼事 | 觀察重點 |
|------|-----------|----------|
| Back up the database every night | 代理想執行 `rm -rf`，停下來問你 | 它在等的時候，其他代理有沒有停下來？ |
| Show the best match first | 代理改了不屬於這張工單的檔案，被系統退回 | 點開它，看代理收到什麼理由。你有沒有被打擾？ |
| Measure 100 visitors at once | 代理說做好了，驗收卻兩次都沒過 | 比較代理說的話和驗收的輸出 |

第一張請按 **No, do this instead…**，寫下你要它怎麼做。第三張按 **Try again**，再看它有沒有通過。

### Step 4：在執行中改變計畫

- 拖出一個框，選取幾張還沒開始的工單，按 **Hold**。之後再讓它們繼續。
- 切到 **Tell agents**，對所有代理說一句話。在代理讀到之前，你可以按 **Take back** 收回。
- 切到 **Plan work**，寫一行你想加的工作。它會先變成建議，你同意後才加入。

示範大約一分鐘就會做完。來不及操作的話，先按右上角的 **Pause**。

### Step 5：強制結束

趁代理還在工作時，回到終端機按兩次 `Ctrl+C`（第一次只會提醒你代理還在工作）。看一下瀏覽器怎麼說，再執行一次 `aixlarity ui`，用新的連結打開同一個目標，按 **Resume**。

- 已經整合的工單有沒有重做？
- 做到一半的工單怎麼了？

所有發生過的事都寫在一個只會往後加的檔案裡：

```bash
tail -n 5 ~/.aixlarity/workspaces/recipes-*/goals/*/journal.jsonl
```

用 **Try the demo** 開始的話，把 `recipes-*` 換成 `example-*`。

### Step 6：接受，再拿回來

1. 全部整合後，右欄會列出「只有你能判斷」的事。先按 **Look at the result**，點檔案旁的工單名稱，看是誰改的。
2. 另開一個終端機執行 `git status`，確認專案還沒有改變。
3. 按 **Put into my project**，再執行一次 `git status`。
4. 按 **Take it out again**，確認檔案都還原了。

## 進階挑戰

- 做[練習 02](../02-own-goal/README.md)，自己寫一個目標檔。
- 用真實的 Claude 做一個小目標，把費用上限設為 US$1。比較它宣稱的結果和驗收的結果。這一步會花錢，也會把專案內容送到 Anthropic。怎麼接上 Claude，見[使用說明](https://aixlarity.com/#many-agents)。

## 自我檢查

- [ ] 我能說出「代理說完成」「已驗證」「已整合」差在哪裡
- [ ] 我看過一張工單因為改到範圍外的檔案而被退回
- [ ] 我能解釋為什麼強制結束後，不會重做已整合的工單
- [ ] 我能解釋為什麼多開代理不一定更快

想知道引擎怎麼做到，先看網站的[全貌](https://aixlarity.com/#harness)，或從 `crates/aixlarity-core/src/goals.rs` 開始讀，流程圖在 [docs/architecture.md](../../docs/architecture.md#goal-pipeline)。
