# Aixlarity 手機版訂閱與成本 · Mobile subscriptions and costs

這份文件說明免費版與 Pro 的範圍、各商店上線前要驗證的事項，以及 500 人情境下的成本。程式支援按商店分別啟用訂閱，範例設定預設關閉。實際供應情況以使用者所在地的商店為準。以下試算不代表實際營收、商店交易或使用者滿意度。

The free plan remains available. Pro can be enabled independently per store and defaults to off in the sample configuration. Local store availability governs. The scenarios below estimate costs and revenue for 500 users. We have no measured conversion, live billing results or satisfaction scores from these simulations.

## 免費版與 Pro · Free and Pro

先服務每天交給多個 AI 代理跑長時間工作的開發者。例如早上交辦五個專案，中午在外面想知道哪個快用完預算、哪個被擋住，以及能否等現有工作做完就停止。這些人重視的是能否在幾秒鐘內做出決定。工作留在自己的電腦上，也能保留原有的 AI 方案。

[Happy](https://happy.engineering/) 已提供免費且開放原始碼的多模型工作區與手機版。[Claude Code Remote Control](https://code.claude.com/docs/en/remote-control) 已讓支援方案的使用者從手機接續電腦上的工作。只靠遠端查看，很難說服使用者每個月再付一筆錢。Aixlarity 可先驗證跨專案的狀態整合、權限限制、預算判讀和可靠的執行回報能否節省時間。

| 方案 · Plan | 台灣 · Taiwan | 美國 · US |
| --- | ---: | ---: |
| 免費版 · Free | NT$0 | US$0 |
| Pro 月繳 · Monthly | NT$150 | US$4.99 |
| Pro 年繳 · Yearly | NT$1,290 | US$39.99 |

免費版可連結一台電腦，查看連線狀態和一個目標的簡要進度，包括已整合的任務數、任務總數與百分比。Pro 到期後，免費版會顯示最早連結的一台電腦。其他連線仍可解除，恢復訂閱後就能再次查看。Pro 最多可同時連結五台，每個連線對應一個目標。Pro 可查看任務狀態、派工原因與預算，要求「暫停」或「做完手邊工作再停」。若電腦配對時已開放 `--allow-resume`，也能讓手動暫停且通過安全檢查的目標「繼續執行」。所有審查和授權都在電腦上進行。

Free covers one desktop link for one goal. See connectivity and basic progress, including integrated tickets, total tickets and the percentage complete. After Pro expires, Free shows the first linked desktop. You can still unlink other computers or restore Pro to see them again. Pro supports up to five links at once, ticket status, dispatch and budgets. Pro lets you pause immediately or let agents finish their current work before stopping. Resuming a manually paused goal requires prior desktop permission with `--allow-resume` and local safety checks. Reviews and approvals stay on the desktop.

月繳與年繳均自動續訂。上表為參考價，實際售價與幣別以 App Store 或 Google Play 顯示為準。按表中價格計算，台灣年繳較逐月付費省 NT$510，美國省 US$19.89。AI 方案和模型額度另計。未顯示訂閱選項或訂閱到期後，仍可使用免費版。團隊版仍在評估，未列為可購買方案。

Both plans renew automatically. Prices above are examples. The App Store or Google Play shows the actual local amount and currency. At these prices, a year costs NT$510 less in Taiwan or US$19.89 less in the US than twelve monthly payments. AI plans and model usage are separate. Free access continues if no offer is available or Pro expires. A team plan is under consideration.

## 回復購買與刪除帳號 · Restores and deletion

請用原本的 Aixlarity 帳號和商店帳號回復購買項目。Apple 或 Google 處理付款。連線服務用隨機帳號識別碼核對訂閱歸屬，保存加密的購買識別碼、識別碼雜湊值、商店、商品、狀態、到期與驗證時間。刪除帳號會移除服務保存的訂閱紀錄，原訂閱無法移轉到新帳號。**刪除帳號不會取消自動續訂。** 若不想再扣款，請先到原購買商店取消。商店另依各自規定保存交易紀錄。

Restore with the original Aixlarity and store accounts. Apple or Google processes the payment. The relay matches the random account ID to the purchase and records the encrypted purchase reference, hashed identifier, store, product, status, expiry and verification times. Deletion removes the relay’s purchase records. Subscriptions do not transfer to a new account. **Deleting the account does not cancel automatic renewal.** To avoid further billing, first cancel in the original store. Store records follow separate retention policies.

[管理 App Store 訂閱 · Manage App Store subscriptions](https://apps.apple.com/account/subscriptions) · [管理 Google Play 訂閱 · Manage Google Play subscriptions](https://play.google.com/store/account/subscriptions) · [使用條款 · Terms](https://mobile.aixlarity.com/terms) · [隱私權 · Privacy](https://mobile.aixlarity.com/privacy) · [Apple 標準授權合約 · Standard EULA](https://www.apple.com/legal/internet-services/itunes/dev/stdeula/)

## 500 名月活躍使用者的收入試算 · Revenue at 500 monthly users

假設全選月繳 NT$150。表內是扣除假設通路費後的月收入，仍需扣稅、退款、開發者帳號費、伺服器與人力。月活躍人數、付費轉換率和售價均為假設。

Assume every paying user chooses NT$150 per month. Figures in NT$ after hypothetical store fees exclude tax, refunds, developer fees, hosting and staff.

| 付費率 · Conversion | 付費人數 · Payers | 每月帳面收入 · Gross | 扣 15% 後 · Net at 15% | 扣 30% 後 · Net at 30% |
| ---: | ---: | ---: | ---: | ---: |
| 2% | 10 | 1,500 | 1,275 | 1,050 |
| 5% | 25 | 3,750 | 3,188 | 2,625 |
| 10% | 50 | 7,500 | 6,375 | 5,250 |

[Apple 自動續訂](https://developer.apple.com/app-store/subscriptions/)的標準分潤與訂閱持續時間有關，[小型企業方案](https://developer.apple.com/app-store/small-business-program/)須符合資格並加入。[Google Play 服務費](https://support.google.com/googleplay/android-developer/answer/112622)列有自動續訂的費率與市場差異。實際款項以各市場的合約與交易報表為準。即使轉換率達 10%，目前規模的收入仍很難支付一名全職人員的成本。先驗證每月重複使用的理由，比擴充付費方案更有價值。

## Cloudflare 用量試算 · Cloudflare capacity

電腦連線時約每 10 秒同步一次，手機只在前景每 10 秒更新一次。先忽略配對、登入、清理、重試、指令回報、索引和同帳戶其他服務，粗估用量。

Each desktop reports every 10 seconds. Each foreground phone polls every 10 seconds. The first two estimates assume one desktop hour and ten phone minutes per user per day. The third assumes continuous use. Pairing, retries, indexes, cleanup and other services are excluded.

| 每日情境 · Daily use | Worker 請求／日 · Requests | D1 進度更新／日 · Updates |
| --- | ---: | ---: |
| 50 人，每人電腦連線 1 小時、手機查看 10 分鐘 | 21,000 | 18,000 |
| 500 人，使用時間相同 | 210,000 | 180,000 |
| 500 人，電腦及手機都連續運作 24 小時 | 8,640,000 | 4,320,000 |

[Workers 免費額度](https://developers.cloudflare.com/workers/platform/limits/)每日 10 萬次請求。[D1 計價](https://developers.cloudflare.com/d1/platform/pricing/)免費額度每日讀取 500 萬列、寫入 10 萬列。達到上限會影響整個帳戶的服務。建議先開放約 50 人試用，觀察帳戶實際用量。任一項達每日 70% 時，先縮減閒置同步，保留暫停與解除配對的容量，再決定是否升級。這些是營運建議，尚未自動調整。緊急停止請在電腦端確認。

依 [Workers 計價](https://developers.cloudflare.com/workers/platform/pricing/)，若未來核准升級，每月最低 US$5。以 30 天計，500 人每日各連線一小時、手機查看十分鐘，約 630 萬次請求及 540 萬次更新，在付費方案每月包含的 1,000 萬次請求與 5,000 萬列寫入內。若每人全天都保持連線，約 2.592 億次請求與 1.296 億列更新。按每百萬次額外請求 US$0.30、每百萬列額外寫入 US$1 計，基本費加這兩項約 US$159.36／月。還須另計超出內含額度的 CPU 時間、讀取、儲存及其他用量。[信箱驗證](https://developers.cloudflare.com/email-service/platform/pricing/)暫不啟用，免費方案只能寄給已驗證的收件地址。

The free tier allows 100,000 Worker requests, 5 million D1 rows read and 100,000 rows written per day. In the 500-user scenario even part-time use exceeds the free tier. At the linked rates, the 30-day part-time estimate fits the paid plan’s included requests and writes. The continuous-use estimate is US$159.36 including the US$5 base fee, before extra CPU, reads, storage and other costs. Check the account’s measured usage before expanding.

## 各平台上線前的驗證 · Launch checks for each store

1. 先找 50 名願意測試的開發者，觀察第一次配對是否成功、多久看懂卡住的工作、是否誤以為已暫停、第二週是否還會回來。可用自願回報，預設不收集專案內容與行為追蹤。500 帳號模擬僅檢查隔離與控制邏輯。
2. 請同時管理多個專案的人試用「做完手邊工作再停」和電腦授權後的「繼續執行」。訪談時詢問哪些操作省下時間，以及願意付費的原因。若只有一次配對後就不再使用，先改善高價值提醒與跨專案摘要。推播尚未實作。
3. 依平台完成合約、稅務、商品、金鑰與簽署。依[設定說明](README.md)指定獨立的審查帳號，確認一般帳號無法使用測試交易。依 [Apple 沙盒審查說明](https://developer.apple.com/help/app-review/before-submitting-for-review/configure-in-app-purchases/)測試 App Store 購買，並以 [Google Play 授權測試人員](https://developer.android.com/google/play/billing/test)驗證 Android。分別測試購買、待付款、重裝後回復、換方案、續訂、退款、過期、帳號不符、刪除後重購與復原碼遺失。商店即時通知、異常告警與 Apple 憑證線上撤銷檢查仍待補齊。
4. 依 [Apple 審查規範](https://developer.apple.com/app-store/review/guidelines/)及 [Google Play 付款政策](https://support.google.com/googleplay/android-developer/answer/9858738)核對數位訂閱、持續服務價值、各地續訂價格和管理入口。核對 [Google 帳號刪除要求](https://support.google.com/googleplay/android-developer/answer/13327111)、App 內刪除、[網頁刪除](https://mobile.aixlarity.com/delete)、隱私權揭露與客服管道。刪除帳號不會取消商店續訂。
5. 確認用量預算、故障復原與續驗容量。預設排程每 15 分鐘最多檢查五筆，六小時上限 120 筆，重試會佔用名額。伺服器端離線測試使用模擬商店回應，尚須實測商店交易與實體裝置。

For each platform, complete the agreements, taxes, products, signing and store permissions. Configure a dedicated relay reviewer account per the [setup guide](README.md). Check that ordinary accounts reject test purchases. Test purchases, pending payments, restores, plan changes, renewals, refunds, expiry, account mismatches, deletion and loss of recovery access with the actual stores and devices. Verify privacy disclosures, cancellation and deletion links before submission. The default scheduler can recheck at most 120 receipts per six hours before retries. Store notifications, alerts and online Apple certificate revocation checks remain outstanding. Local tests use simulated store responses.
