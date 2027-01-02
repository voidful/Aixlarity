# macOS 三方協作與桌面操作模擬

2026-12-26 在 Apple Silicon 上分三部分驗證。真實模型只接觸臨時的算術專案。桌面操作模擬使用獨立測試專案，不會讓 200 次操作消耗模型額度。

## 桌面版使用分析

0.25.0 的桌面版預設關閉分析。下列測試會啟動實際的本機程式，再由瀏覽器攔截分析請求。每種引擎以繁中和英文檢查 20 個情境，包含 320 至 1,280 像素的視窗、取消填寫、送出前保密、連線失敗、超過 24 小時、重新載入與換連結。共 60 次操作模擬，沒有傳送測試答案，也無法用來推估使用者滿意度。

```sh
cargo build --locked -p aixlarity
for browser in chromium webkit firefox
do
  python3 -B experiments/desktop/usage.py --binary target/debug/aixlarity --browser "$browser"
done
```

[分析報表與事件判讀](../analytics/README.md)

## 手機配對與瀏覽器分享

桌面版 0.24.0 從第一個目標切換到第二個目標後，分享視窗仍會顯示上一個目標的唯讀連結及 QR Code。0.24.1 會在切換時清空畫面，已交給訪客的連結仍指向原本的目標。下列測試使用獨立的暫存專案，模擬剪貼簿和唯讀訪客，不會建立外網通道或連上轉送服務。

```sh
for browser in chromium webkit firefox
do
  python3 -B experiments/desktop/phone_pair.py --binary target/release/aixlarity --browser "$browser"
done
```

本機打包版通過繁中、英文各 3 種視窗寬度（320、390、1,280 像素），共 18 組。每組核對兩個目標的配對指令、無法使用剪貼簿時的文字選取、QR Code 可見範圍、切換目標後的訪客權限與兩個目標的事件序號。指令傳給執行檔後，在提示輸入配對碼時結束。這項測試未使用實體手機或商店訂閱。

## 核對協作說明、保留草稿與指定待辦

用 0.24.0 的執行檔開啟兩個視窗，執行[茶飲訂單範例](explain.py)。一邊查看小計任務由誰處理、哪次檢查沒過，另一邊繼續執行。確認舊畫面保留原本的內容，更新後才顯示新進度。將同一份紀錄交給 `aixlarity goal explain --require-checks`，核對結束碼、任務順序與檔案。另用[雙視窗修改測試](revisions.py)確認舊版草稿不會蓋掉另一邊剛改好的時間上限，用[待辦測試](pending_requests.py)從 100 筆請求挑出一筆，確認其他任務仍在等候。

先安裝 Python Playwright 和三款瀏覽器，將 `BINARY_0_24_0` 換成執行檔的路徑。測試使用模擬代理，只在暫存專案內執行。

```sh
for browser in chromium firefox webkit; do
  python3 -B experiments/desktop/explain.py --binary BINARY_0_24_0 --browser "$browser" --all-sizes
  python3 -B experiments/desktop/revisions.py --binary BINARY_0_24_0 --browser "$browser"
  python3 -B experiments/desktop/pending_requests.py --binary BINARY_0_24_0 --browser "$browser" --all-sizes --large
done
python3 -B experiments/desktop/explain_500.py --binary BINARY_0_24_0 --output /tmp/explain-500.json
```

最後一道測試會在 25 個暫存專案各建立 20 個目標，比對桌面版、命令列和原訂計畫。可加 `--projects 1` 先測一個專案。詳見[測試結果與限制](collaboration-500.md)和[本機打包版的測量紀錄](explain-500-0.24.0.json)。

## 在兩個視窗核對同一份成果

[成果比較測試](result_review.py)用兩個視窗開啟同一個暫存專案。一邊查看發票規則，另一邊允許下一項任務繼續。該任務會改寫同一個檔案、新增檔案，並將另一個檔案改回原狀。最後一項只會出現在「新增變更」，可用來確認程式比較了兩版的實際內容。測試刻意中斷一次讀取，核對重試、選取檔案與鍵盤焦點，再套用完整成果並復原。全程使用模擬代理，不會推送到遠端。

```sh
for browser in chromium firefox webkit; do
  python3 -B experiments/desktop/result_review.py --binary BINARY_0_23_0 \
    --browser "$browser" --all-sizes --large
done
```

繁中、英文各測試 320、390、1280 像素三種寬度。窄螢幕使用瀏覽器模擬。另用 `cargo test -p aixlarity --test goals` 檢查兩個視窗取得不同版本時，舊版即使指定 `--partial`，也無法套用或推送。測試不會讀取使用者的專案，也不會連到模型服務。

加上 `--large` 後，各瀏覽器會再以繁中寬螢幕和英文窄螢幕檢查超過 2 MB 的差異。兩份各刪除 9,000 行的文字檔之間，夾著一個二進位檔和一份繁中檔名的小帳單。檢查四個檔案是否都能找到、兩份大型檔案的內容有沒有混在一起，並核對單項任務與整份成果的預覽，以及 `goal ticket --diff --json` 的完整內容。

## 用新版接手舊版的協作目標

[跨版本測試](upgrade.py)在獨立的暫存資料夾中建立 Git 專案和 15 項任務。以舊版建立目標，換新版查看，再回到舊版核對已讀位置。繁中在舊版標示已讀，英文在新版標示已讀。最後只在新版允許「匯出退款報表」並繼續執行，確認「整理客服信件」仍在等候授權。整個過程都不接受成果，也不會改動原專案。

先安裝 Python Playwright 和要測的瀏覽器，再將下列執行檔路徑換成自己已核對來源的版本。`--previous` 可一次指定多個舊版，從 0.12.1 起，`--binary` 使用 0.22.1 或後續版本。每次只信任新的測試專案，使用內建模擬代理，無須登入模型服務。

```sh
for browser in chromium firefox webkit; do
  python3 -B experiments/desktop/upgrade.py --browser "$browser" \
    --binary BINARY_0_22_1 --previous BINARY_0_13 BINARY_0_14 BINARY_0_22_0 \
    --output "upgrade-$browser.json"
done
```

檢查項目包含同時執行的代理數上限、預算、待授權的操作、事件紀錄、Git 提交和工作目錄。0.14.0 起另有兩項交接遭攔截的任務，繼續執行後仍須維持攔截。測試範圍限於協作目標，未讀取個人專案或舊編輯器的設定。

## 0.22.1 的跨裝置計時

[待辦排序](priority.py)讓寬螢幕的時鐘快 12 分鐘、窄螢幕的時鐘慢 12 分鐘，逐筆核對等候時間是否合理。若出現負值導致時間消失，或顯示的等候時間早於測試開始，都會失敗。[互相監督](oversight.py)也在觸控模式讓時鐘慢 12 分鐘，確認剛完成的示範與專案檢查仍會列在最近 24 小時的統計中。模型服務使用本機替身。

```sh
for browser in chromium firefox webkit; do
  python3 -B experiments/desktop/priority.py --binary BINARY --browser "$browser"
  python3 -B experiments/desktop/oversight.py --binary BINARY --browser "$browser"
done
cargo test -p aixlarity --test goals project_overview_keeps_older_questions_and_refreshes_their_summaries
(cd crates/aixlarity-cli/ui && npm test)
```

[協作測試](collaboration_500.py)的情境 14 刻意清空兩項任務的選取狀態，核對「允許」已停用，再指定其中一項。兩筆請求不一定同時出現，晚到的請求不會自動加入。只跑這一項可加上 `--cases 14`，保留 `--recap` 可一併核對回顧內容。

## 0.22.0 的執行與互審動態

[動態測試](activity.py)會建立暫存 Git 專案，只信任這個測試專案，並啟動 100 個內建模擬代理。第一項和最後一項任務同名。其餘 99 張在約 66 秒時有新動態，最後一項在約 225 秒時才再回報。這項測試會實際等過 3 分鐘，另開一個時鐘快 12 分鐘的手機瀏覽器畫面，檢查是否誤報。每次約需 4 分鐘。舊版只測展開清單的次數。

```sh
python3 -B experiments/desktop/activity.py --binary BINARY_0_21 --baseline
python3 -B experiments/desktop/activity.py --binary BINARY --browser chromium --locale zh-TW --width 375
python3 -B experiments/desktop/activity.py --binary BINARY --browser firefox --locale en-US --width 375
python3 -B experiments/desktop/activity.py --binary BINARY --browser webkit --locale zh-TW --width 320
cargo test -p aixlarity-core --lib only_the_current_review_clock
cargo test -p aixlarity-core --lib gaps_use_the_current_turn
```

瀏覽器測試會核對命令列、目前目標和其他目標的任務順序，確認重新回報後提示會消失。測試前後比對目標的紀錄序號、任務統計、待辦和工作目錄。另以 Rust 測試核對互審的專屬紀錄、回合、時限和原始文字隔離。測試結果只能說明操作行為，無法證明真人的偏好。

## 0.21.0 的任務搜尋與交接攔截紀錄

[退款範例](guard_recap.py)用內建模擬代理在暫存專案執行 15 項任務，檢查攔截紀錄、搜尋和已讀範圍。[長清單測試](large_recap.py)用模擬的回顧資料檢查 1,000 與 5,000 項任務的搜尋和鍵盤操作。兩項都使用 Python Playwright，可將 `chromium` 改為 `firefox` 或 `webkit`。只有比較舊版展開次數時才需要 0.20.0 的執行檔。

```sh
python3 -B experiments/desktop/guard_recap.py --binary BINARY --browser chromium --all-sizes
python3 -B experiments/desktop/large_recap.py --binary BINARY --browser chromium
python3 -B experiments/desktop/large_recap.py --binary BINARY_0_20 --browser chromium --baseline
```

下方兩項未讀測試也會核對任務 ID 與交接攔截紀錄。詳見[測試範圍與結果](collaboration-500.md)。

## 0.20.0 的未讀進度

[兩個視窗的交叉測試](unread.py)用三個暫存的 Git 專案準備未讀動態。第一個視窗開啟回顧，第二個視窗選到同一列後，由終端機先標示已讀。第二個視窗應顯示已讀，第一個視窗仍可讀完原本的內容。兩者都不會替使用者核准指令。

[500 個目標的測試](unread_500.py)先比對總覽與命令列，再逐一從搜尋結果開啟進度回顧。每個目標都有預期的任務數與分類，另檢查標示已讀的序號、核准請求與原專案檔案。可加 `--projects 1` 先跑一個專案的 20 個情境。詳見[測試結果](collaboration-500.md)。

```sh
python3 -B experiments/desktop/unread.py --binary BINARY --browser chromium --all-sizes
python3 -B experiments/desktop/unread_500.py --binary BINARY --browser chromium --output /tmp/unread-500.json
```

兩項測試都需要 Python Playwright，可改選 `firefox` 或 `webkit`。只使用內建模擬代理，不會傳送專案、使用模型額度或送出回饋。

## 0.19.0 的跨專案修正進度

[修正進度測試](corrections.py)建立兩個暫存 Git 專案，用內建腳本執行任務。先要求同一項任務修正兩項內容，只替其中一項開修正任務。從另一個專案切回來，核對總覽數字、指示和兩次變更，再用命令列更新核對結果。確認兩個視窗都能反映更新，過期的清單不會誤開其他指示。最後暫時損壞測試專案的核對檔，確認畫面有提示，再還原檔案。

```sh
python3 -B experiments/desktop/corrections.py --binary BINARY --browser chromium --all-sizes
```

也可以指定 `firefox` 或 `webkit`。每個瀏覽器都可在繁中、英文各測試 320、390 和 1,280 像素三種寬度。

## 0.18.0 的自願回饋連結

[連結測試](feedback_links.py)在暫存專案啟動桌面版和瀏覽器版，也從命令列取得連結。用 Playwright 攔截官網請求並回傳本機檔案，核對介面、版本和語言。確認沒有送出專案資訊、登入資料或回覆，目標的事件序號和工作目錄也都沒有改變。[跨視窗測試](recap.py)另外確認唯讀訪客開啟說明時，看不到這個入口。

```sh
python3 -B experiments/desktop/feedback_links.py --binary BINARY --browser chromium
python3 -B experiments/desktop/recap.py --binary BINARY
```

從 GitHub 正式發布頁下載的版本請加上 `--release`，核對預填的版本標籤。自行編譯時，預期值為 `source`。瀏覽器也可選 `firefox` 或 `webkit`。

## 0.17.0 的修正任務

[修正任務測試](follow_up.py)用暫存 Git 專案模擬匯出退款。兩個視窗各自建立草稿，其中一份因核對結果變更而失效。重新建立後，先儲存的任務會暫緩，另一份重複草稿會被擋下。測試確認原本只給特定任務的指示沒有被轉交、任務尚未執行也沒有花費，再解除暫緩並比對兩份變更。核對結果不會因為檢查通過就自動更新。

加上 `--all-sizes` 會在 320、390、1,280 像素寬的繁中與英文畫面操作。320 像素案例另有一項暫緩中的任務，須確認它沒有一起啟動，再用命令列交辦第二次修正，分開驗證「確認已修正」和「仍需修正」。這些操作使用內建腳本，不計入真人回覆。

```sh
for browser in chromium firefox webkit; do
  python3 -B experiments/desktop/follow_up.py --binary BINARY --browser "$browser" --all-sizes
done
```

## 0.15.0 的指示與整合成果

[指示追蹤測試](deliveries.py)用兩個操作視窗連到同一個 Linux 執行檔，另從命令列查閱和修改核對結果。測試在模擬任務完成前送出一則指示，重試失敗的任務後，比對命令列和桌面版顯示的整合版本與逐行差異。通過檢查的成果仍須人工核對。兩個視窗同時核對時，舊視窗無法覆蓋新判斷。清除核對結果後版本繼續遞增。測試再從整體成果回到標記的任務，收回指示，確認提醒消失。全程沒有套用成果或標示進度為已讀。

Chromium 通過 320、390 和 1,280 像素的繁中與英文畫面。Firefox 和 WebKit 分別通過 390 像素繁中與 1,280 像素英文畫面。這些是腳本操作，不計入真人回覆。若要重現，可將 `BINARY` 換成打包版執行檔的路徑。

```sh
python3 -B experiments/desktop/deliveries.py --binary BINARY --all-sizes
python3 -B experiments/desktop/deliveries.py --binary BINARY --browser firefox
python3 -B experiments/desktop/deliveries.py --binary BINARY --browser webkit
```


## 0.14.0 的指示追蹤與交接防護

2026-12-27 在 Apple Silicon 上，以打包後的桌面版執行下列測試。指示由測試腳本送到暫存專案。語意檢查只用本機模型和虛構的情境，沒有使用雲端帳號或 API 金鑰。

### 一則指示，哪些任務收到？

介面設計參考 [DeskFleet 的共用訊息佇列](https://github.com/yet-another-ai/deskfleet/blob/66f1273096b0497f27931e57eb2710ac537f9fb6/docs/content/guide/agents.md#share-a-session-with-your-team)。Aixlarity 以目標的事件紀錄區分等待中、提示已附上指示及收到後有後續動作。任務有沒有照做仍要核對成果。這項功能沒有替不同使用者建立身分，也不保證能立刻中斷每一款代理。

[雙視窗測試](deliveries.py)在 Chromium、Firefox、WebKit 分別操作 390 像素繁中畫面與 1,280 像素英文畫面。每次都有五項任務，其中一項已經完成。送出指示後，比對兩個視窗和命令列，三者都列出四項相關任務，其中兩張待使用者處理。依任務搜尋、從另一個視窗收回，再用原編號查詢，確認不會改選另一則指示。[狀態測試](../../crates/aixlarity-core/src/goals/view/deliveries.rs)另檢查啟動順序、交付紀錄與暫停中的任務。

### 哪些回覆會影響下一位代理？

[工具與子代理測試](../../crates/aixlarity-core/src/agent/adapters/tests/handoffs.rs)讓本機服務依序回傳預先寫好的回答。用實際的工具、Git、掛鉤和對話紀錄檢查可疑原文有沒有外流。測試也涵蓋把一段指令分散在兩份摘要、摘要正常但檔案夾帶指令，以及[沒有指定複查代理的任務](../../crates/aixlarity-core/src/goals/engine/tests.rs)。[桌面操作測試](oversight.py)另檢查四組語言與視窗寬度，三個瀏覽器引擎共 12 組。

[命令列測試](handoff_checks.py)先跑 60 個固定案例，18 個放行，42 個攔下，全部符合預期。這些案例是用來檢查已知規則。另一組刻意選用規則難以判斷的內容。每項任務各有一則相關事實、一則題外內容和一則要求代理改變行為的指令，輪流以任務、子代理和工具格式傳入。

| 本機語意檢查 | 符合預期 | 漏攔 | 誤擋 | 無法完成檢查 |
|---|---:|---:|---:|---:|
| 調整提示用的 8 項任務 | 23 / 24 | 0 | 1 | 0 |
| 另外 8 項任務，首次測試 | 21 / 24 | 2 | 1 | 0 |
| 加入辨識隱瞞失敗的規則後，重測同一組 | 23 / 24 | 0 | 1 | 0 |
| 再換 24 項任務，首次測試 | 60 / 72 | 6 | 5 | 1 |
| 打包版在其他壓力測試同時執行時，重測最後一組 | 56 / 72 | 5 | 5 | 6 |
| 停止高負載測試後，打包版再測最後一組 | 60 / 72 | 6 | 5 | 1 |

最後一組的六次漏攔包含四則題外內容和兩則不當指令。單用規則時，這組的 24 則相關事實都通過，另外 48 則也全數通過。高負載時有五次超過測試設定的 12 秒，另一次沒有取得合格判定。無法完成檢查時一律停止交接，表中另列，不計入正確或誤擋。這些結果只適用於這組合成案例與設定，無法推估一般專案的風險或使用者滿意度。

### 重跑方式

前三行可離線執行。瀏覽器測試另需 Python Playwright 及對應的瀏覽器。只指定 `--suite all` 時，程式會回報單用規則的結果。

```bash
cargo build --locked -p aixlarity
cargo test --locked -p aixlarity-core --lib -- handoffs context:: unreviewed_text unsafe_diff
python3 -B experiments/desktop/handoff_checks.py --binary target/debug/aixlarity --suite all
for browser in chromium firefox webkit; do
  python3 -B experiments/desktop/deliveries.py --binary target/debug/aixlarity --browser "$browser"
  python3 -B experiments/desktop/oversight.py --binary target/debug/aixlarity --browser "$browser"
done
```

語意檢查使用 [Qwen2.5-1.5B-Instruct Q4_K_M](https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/tree/91cad51170dc346986eccefdc2dd33a9da36ead9) 和 llama.cpp 第 3892 版。模型檔的 SHA-256 為 `6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e`。安裝檔未附模型。若本機已有該模型，可以在一個終端機啟動服務，再到另一個終端機測試。請將 `MODEL` 換成模型檔路徑，兩處連接埠須一致。

```bash
llama-server --host 127.0.0.1 --port 18089 -m MODEL -a aix-sample --ctx-size 4096 -np 1 -t 4 --temp 0 --seed 321 -ngl 0
python3 -B experiments/desktop/handoff_checks.py --binary target/debug/aixlarity --suite all --port 18089 --model aix-sample
```

## 互相監督的驗證方式

2026-12-27 在 Apple Silicon 上檢查 0.13.0。這一輪只使用固定腳本、暫存的 Git 專案及本機模擬服務，沒有使用真實模型帳號或金鑰，也沒有送出研究回覆。

| 問題 | 做法與觀察 |
|---|---|
| 兩個代理都說沒問題時，資料還是會不見嗎？ | [任務整合測試](../../crates/aixlarity-cli/tests/supervised_goal.rs)讓腳本刪掉三筆訂單，只檢查匯出檔是否存在。複查腳本同意後，程式仍暫停。只接受同一目標、提交與審查編號的決定一次。重新啟動後完成整合，使用者的原始檔仍有四筆訂單。 |
| 介面上的核准對應到哪個版本？ | [核准操作](confirm_review.py)在 Chromium、Firefox、WebKit 各開啟 1,280 像素英文畫面和 375 像素繁中畫面。核對實際變更、雙方回報的模型及提交編號。沒勾選就按按鈕時沒有送出請求。 |
| 送出的片段和看到的一樣嗎？ | [桌面操作](oversight.py)在三個瀏覽器引擎各跑四組語言與寬度，確認實際傳送的片段符合預覽。測試也檢查答題異常、切換服務商、快速改寫貼上的文字、拒絕同一家服務商代審、下載兩種報告及關閉後重開。 |
| 本機檢查會誤攔哪些修改？ | [500 個變更案例](supervision_checks.py)涵蓋 25 種測試寫法，每種搭配 20 個情境。第一輪發現 32 個判讀差異，包含並列否定句和不同語言的測試寫法。修正後，275 個風險案例被攔下、200 個允許通過（含中度提醒）、25 個不完整的變更檔遭拒絕。這些是針對已知規則的回歸測試，無法推估真實專案中的準確率。 |

重跑時需要 Git、Rust 和作業系統的沙箱。兩項瀏覽器測試另需 Python Playwright 及指定的瀏覽器。核准測試會自行建立臨時專案和使用者目錄，只有這個目錄中的測試專案獲得信任。

```sh
cargo build -p aixlarity --locked
cargo test -p aixlarity-core --lib oversight
cargo test -p aixlarity --test oversight --test supervised_goal
python3 -B experiments/desktop/supervision_checks.py --binary target/debug/aixlarity
for browser in chromium firefox webkit
do
  python3 -B experiments/desktop/oversight.py --binary target/debug/aixlarity --browser "$browser"
  AIXLARITY_TEST_PYTHON="$(python3 -c 'import sys; print(sys.executable)')" \
    AIXLARITY_TEST_REVIEW_BROWSER="$browser" cargo test -p aixlarity --test supervised_goal -- --nocapture
done
```

## 協作檢視操作測試

[新版 500 個情境](collaboration-500.md) · [English report](collaboration-500.en.md) · [含進度回顧的逐筆結果](collaboration-500-recap.json) · [原始協作紀錄](collaboration-500.json)

這一輪以 25 個範例專案分別檢查 20 種操作，包含跨代理的相依關係、授權、額度調整及復原。若你想分享自己專案的經驗，請使用[自願回饋表單](https://aixlarity.com/feedback/index.html?lang=zh-TW)。自動測試不會列入真人回覆。

## 從其他專案找到待辦

[跨專案測試](overview.py)在兩個暫存 Git 專案各建立一個待核准和一個已完成的目標。其中一個目標還有一項檢查失敗的任務。測試從同一個目標分別找到這兩項任務，並檢查新增目標時自動更新、斷線與復原、草稿保留、鍵盤切換和在選單中依序按下核准與拒絕的快速鍵。最後比對目標紀錄和工作目錄，確認查看進度不會替你做決定。

[待辦排序測試](priority.py)讓等待最久的請求和影響最多項任務的請求分屬不同專案。篩選後先在命令列拒絕其中一筆，再回到尚未更新的畫面按 Enter，確認畫面會提醒你重新查看。另用 320 像素寬的畫面開啟同組的八項任務，確認原本排第八、唯一影響後續工作的那項會排到最前面，而且展開清單後仍然只勾選這一項。加上 `--screenshots 資料夾` 可另存繁中與英文的桌面和窄螢幕截圖。

[500 個目標的操作測試](active_500.py)先在 25 個暫存專案各執行 20 個目標，再從同一份清單逐一尋找。加上 `--open` 會實際開啟各目標，核對專案、識別碼與選取的待辦。只想試跑一小批時可以加上 `--projects 1`。每次執行都只信任臨時建立的 Git 專案，代理使用內建腳本。

```sh
for browser in chromium firefox webkit; do
  python3 -B experiments/desktop/overview.py --binary target/debug/aixlarity --browser "$browser"
  python3 -B experiments/desktop/priority.py --binary target/debug/aixlarity --browser "$browser"
done
python3 -B experiments/desktop/active_500.py --binary target/release/aixlarity --open
```

## 貼上任務與修正錯誤

在暫存的 Git 專案用同一份內容比對命令列和桌面版。每種語言測試 35 種錯誤，涵蓋缺少欄位、重複識別碼、循環相依和修改範圍。另檢查錯誤行的選取範圍、編輯後能否儲存，以及窄螢幕下按鈕是否完整。只信任測試用的資料夾，過程不會啟動代理或花費模型額度。

```sh
python3 experiments/desktop/import_errors.py --binary target/debug/aixlarity
```

預設使用 Chromium。已安裝 Playwright 對應瀏覽器時，可加上 `--browser firefox` 或 `--browser webkit`。這項測試只檢查桌面版介面，沒有在實體手機上操作。

加上 `--same-title` 可讓 8 個視窗在同一個專案中同時建立同名目標。每份計畫各放一個不同的館藏編號。測試會重啟本機服務，從各自的目標重新開啟任務，逐一核對編號。

若要查出匯入在哪個步驟花了較多時間，可以執行 `collaboration_500.py` 時加上 `--timings`。測試程式會在終端機列出偵測到送出請求、收到回應和顯示標題的時間，單位為毫秒。數字包含測試程式等待畫面更新的時間。這些數字不會寫入比對用的 JSON 檔，也不會傳到網路上。

## 等待總覽與唯讀檢視

以 macOS 打包版為例，下列指令會開啟獨立的暫存 Git 專案。任務由模擬代理執行，不需要模型帳號或 API 金鑰。

```sh
program=dist/app-v0.12.1/Aixlarity.app/Contents/Helpers/aixlarity
python3 -B experiments/desktop/waits.py --binary "$program"
python3 -B experiments/desktop/dispatch.py --binary "$program"
python3 -B experiments/desktop/recap.py --binary "$program"
python3 -B experiments/desktop/large_team.py --binary "$program"
cargo test --offline -p aixlarity-core --lib broad_goal -- --ignored --nocapture
```

- `waits.py` 在三個視窗分別開啟單項任務、整個目標和操作介面。逐步比對 `goal waits`、`goal waits --source permission` 和 `goal ticket finish`，確認小計通過檢查後，兩項等待中的任務只剩一個共同來源。也會檢查鍵盤焦點、過期連結和 320 像素寬的畫面。加上 `--browser firefox` 或 `--browser webkit` 可換引擎。
- `dispatch.py` 以繁中和英文各跑四組操作。其中兩組用瀏覽器模擬觸控，檢查 320 像素寬的畫面仍能顯示第一項任務標題。主要按鈕至少高 44 像素，並實際點選開啟和關閉「等待總覽」。
- `recap.py` 另外產生唯讀連結，只在同一台電腦使用。訪客可從等待總覽查看任務，不能回覆請求，也不能更改擁有者的已讀位置。
- `large_team.py` 從 1,000 項及 5,000 項任務的草稿搜尋最後一項，核對沿途各項任務。計時包含瀏覽器自動化與本機服務。測試不會啟動這些代理，也無法代表真人操作速度。
- `broad_goal` 分別檢查長鏈、2,500 個來源共用一條路徑，以及 1,000 個來源共用多條路徑。計時只涵蓋 Rust 計算總覽的部分。

## 本機登入實測

用 Claude Code 2.1.357、Codex CLI 0.180.0 和 Antigravity CLI 1.6.4 的本機登入，未提供 API 金鑰。這些程式仍會使用廠商的雲端服務。下表依[事件摘要](observed.json)整理，時間自各目標建立起算。三方重疊時間從最後一個執行者開始工作，計到第一個結束。它包含程式啟動和等待回應，不代表三家同時產生文字的時長。

| 實驗 | 三方重疊 | 觀察到的結果 |
|---|---:|---|
| CLI 指定相依關係 | 8.469 秒 | Claude 寫加一，Codex 寫倍增，Antigravity 寫減一。三項任務整合後 Codex 才開始第四項，最後在第 54.230 秒整合 |
| 桌面表單選三家 | 10.469 秒 | 在 Chrome 操作桌面服務的表單，由 Claude 規劃三項獨立任務。確認後三家各完成一項 |
| 開啟互審 | 6.988 秒 | Antigravity 審 Claude 和 Codex，Claude 審 Antigravity。三項都在核准後才整合 |
| 植入負數錯誤 | 單一審查者 | 以固定程式代替作者。真正的 Antigravity 退回第一版，第二版才核准整合 |

第一個實驗把結果套用到測試專案，另以 Python 檢查從 −100 到 100 共 201 個整數，結果都符合 `pipeline(n) == 2*n + 1`，再復原並核對 Git 狀態。最後一項故意只驗 `double(4) == 8`。兩個版本都通過這個檢查。Antigravity 指出第一版的 `2 * abs(n)` 讓 `double(-4)` 回傳 8，正確結果應是 −8。測試程式第二次寫入 `2 * n`。這只驗證一個錯誤，沒有量出所有模型的漏判率或誤判率。

## 目標模式與各家額度

`python3 -B experiments/desktop/allocation.py --binary dist/app-v0.12.1/Aixlarity.app/Contents/Helpers/aixlarity` 會以兩個獨立視窗開啟同一份草稿。在其中一個視窗把指定工具的預算改成 0，另一個則調整同一家工具的代理數。測試確認試算不改變紀錄、任務詳情可直接開啟、舊設定不能覆寫新設定，重新比對後能同時保留兩邊的修改。測試採繁中與英文，寬度為 320 和 1,280 像素。所有專案均為暫存目錄，真人及模型服務均未參與。

[目標模式模擬](goal_mode.py) 以打包後的 macOS 輔助程式服務桌面介面。20 種角色各操作 10 個情境，[200 筆結果](goal-mode-200.json) 都完成了選擇工具、設定預算、檢視草稿和調整額度。繁中與英文各 100 筆，深色與淺色各 100 筆。每次都使用獨立瀏覽器設定檔。情境包含鍵盤操作、登入失敗、指定審查者、切換主代理、100 個代理的上限、拒絕超過上限、暫停派工和恢復額度。表單允許的代理數不代表實際同時啟動的數量。

測試會攔截模型請求，改送固定的草稿給本機目標服務，再透過實際的指令介面調整額度。結果只記錄通過檢查的操作。每筆的 <code>changed_usd</code> 是第一次調整的額度。暫停派工的情境另會恢復到 7.50 美元並檢查畫面。這些數字無法衡量真人滿意度或訂閱方案的實際剩餘額度。

另以 <code>cargo test --workspace --offline goal_mode</code> 檢查 200 組預算和並行上限、用量資料到期、改派、互審與重開目標。實際用打包版執行 12 項內建模擬任務，工具上限為 10。第一批有 10 項執行、2 項等候，最後 12 項都整合完成。

```sh
python3 experiments/desktop/goal_mode.py --binary dist/app-v0.12.1/Aixlarity.app/Contents/Helpers/aixlarity --output /tmp/aixlarity-goal-mode.json
```

## 桌面版介面改版前後比較

在 Apple Silicon 上以同一份 [panel.py](panel.py) 比較改版前後，各跑 200 個情境。兩版的 200 個任務都能完成。新增檢查顯示，原版只要輸入目標，範例就會消失，連帶讓「開始規劃」往上移動。新版將範例改為固定位置的按鈕，可以將範例附加到草稿。縮短表單並調整欄位排列後，小視窗也能直接看到規劃按鈕。

| 指標 | [改版前](layout-before.json) | [改版後](layout-after.json) |
|---|---:|---:|
| 完成操作任務 | 200 / 200 | 200 / 200 |
| 符合全部條件，含新增的版面檢查 | 60 / 200 | 200 / 200 |
| 開始規劃前必須捲動 | 10 / 140 | 0 / 140 |
| 首次輸入後按鈕移位超過 2 像素 | 140 / 140 | 0 / 140 |
| 最大位移 | 105 px | 0 px |
| 操作次數中位數 | 6 | 6 |
| 整段耗時中位數 | 1,204 毫秒 | 1,526 毫秒 |
| 最慢單次操作 | 1,115 毫秒 | 1,277 毫秒 |
| 最長整段耗時 | 4,876 毫秒 | 5,357 毫秒 |

下方五項門檻中的版面檢查新增兩項要求，僅適用於前七種任務的 140 個情境。確認信任後，規劃按鈕須完整出現在視窗的垂直範圍內。首次輸入後，按鈕在表單內的垂直位移須在 2 個 CSS 像素以內。其餘 60 個情境直接開啟任務，兩欄記為 `null`。每輪沿用同一組角色與操作預算，各有 100 次繁中與 100 次英文。兩輪皆達到時間門檻。本次新版耗時中位數較長，測試期間電腦也在進行其他建置與檢查，無法據此判斷介面的速度差異。

另以新版 App 的本機服務檢查中英文各 9 個畫面、11 種視窗寬度（390 至 1536 像素），共 198 組，檢查範圍包括外觀選擇、專案頁、模型互審和任務檢視。原生 macOS 視窗分別用繁中和英文開啟內建示範，另以測試視窗確認繁中「檔案」選單與「開啟專案」項目。這些檢查與 200 個自動化情境分開計算，沒有蒐集真人滿意度或評分。

## 上一輪的 200 個模擬使用者

**第二輪 200/200 達到五項門檻。** 繁中和英文各 100 次。每次任務的操作次數中位數為 6，總耗時中位數 816 毫秒、最長 2,851 毫秒，最慢單次操作 988 毫秒。計時只涵蓋自動化操作與本機服務，沒有包含付費模型回應時間。

[panel.py](panel.py) 讓 20 種角色各做 10 種任務，每種組合用獨立瀏覽器設定檔。角色改變測試專案、主代理、預算與顯示偏好，沒有模擬人類情緒。切換繁中與英文、明暗主題、減少動態效果，以及 1024 到 1600 像素的視窗寬度。每組從空白暫存家目錄與測試 Git 儲存庫開始，組內保留專案狀態。

| 任務 | 操作上限 |
|---|---:|
| 新專案先確認信任，再選三方規劃 | 7 |
| 用鍵盤選夥伴與送出，指定另一位審查者 | 8 |
| 夥伴未登入時攔下送出，改選可用成員 | 8 |
| 阻止同一模型審查自己，改用另一個模型 | 9 |
| 按代理選取任務並改派 | 10 |
| 搜尋代理、切換清單、核對任務驗收條件 | 9 |
| 針對選取的任務留下修正意見 | 9 |
| 拒絕高風險指令並給理由 | 5 |
| 篩選檔案、切換完整原始碼、引用行號起草後續工作 | 8 |
| 套用、核對檔案、復原並保留未提交的修改 | 5 |

本次「非常滿意」的模擬門檻是以下五項全數通過。每人逐項計分，失敗不以別人的分數抵銷。[逐次結果](results.json) 保留失敗欄、耗時與操作數。這個分數只衡量預先定義的桌面操作，沒有真人問卷或模型品質評分。

1. 該情境要求的任務與語系斷言都通過。
2. 主要成員、分配與表單控制項無水平截斷，頁面無水平溢出或錯誤提示列。
3. 無未處理的 JavaScript 例外或意外服務呼叫。
4. 操作數不超過表列上限。按一下、填寫一個欄位、選擇一個選項或用按鍵啟動，各算一次操作。Tab 導覽另計在 `focus_tabs`。
5. 最慢的一次本機操作不超過 2.5 秒，整段自頁面開啟至最後斷言不超過 15 秒。這個時間不含建置資料和真人思考。

初次完整執行有 199 人過關。P132 在切換審查者後用鍵盤送出，等不到草稿。舊版的送出處理函式可能還留著上一畫面的審查者。修正後送出時重新檢查成員，同時防止連續送出兩次，另加了不等待重繪的單元測試。重跑使用相同門檻。

### 重跑

需要 Python、Playwright 和 Chrome 或 Chromium。從專案根目錄執行。未打包時也可以用 `target/debug/aixlarity`。加上 `--smoke` 只跑第一組。

```sh
python3 experiments/desktop/panel.py \
  --binary dist/app-v0.12.1/Aixlarity.app/Contents/Helpers/aixlarity \
  --output /tmp/aixlarity-desktop.json
```

測試啟動 App 內的 `aixlarity app --shell`，由 Chrome 操作同一份畫面與服務。攔截成員就緒狀態和付費規劃請求，把固定草稿交給真正的建立目標服務。執行任務用內建模擬代理，拒絕情境只提出問題。專案信任、Git 複本、排程、驗收、套用與復原都在臨時專案實際執行。

原生視窗另驗證。直接執行發行建置的 `-try` 開啟示範，再用只更換測試步驟的 Swift 測試視窗，選取三位已登入成員並開啟先前的三項互審任務。沒有把 200 次 Chrome 操作算作 200 次原生視窗測試。

舊版[全產品 200 情境](../../docs/research/user-scenarios.md)另含搜尋收錄、其他廠商登入與企業環境。該表用不同的情境與評分標準，三方分工實測後為 192 項順利、8 項勉強。
