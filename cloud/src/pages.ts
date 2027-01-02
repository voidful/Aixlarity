import { check, randomToken } from './common.ts';

// These examples describe the plans even when a storefront is unavailable.
// The app always obtains the current offer and checkout price from the store.
const plans = `<section class="plans" id="plans">
    <h2>免費版與 Aixlarity Pro<small lang="en">Free and Aixlarity Pro</small></h2>
    <p><strong>免費版</strong>可連結一台電腦，查看連線狀態和一個目標的簡要進度，包括已整合的任務數、總數與百分比。也能用離線示範體驗 Pro 功能。</p>
    <p lang="en"><strong>Free</strong> covers one desktop link for one goal. See connectivity and basic progress, including integrated tickets, total tickets and the percentage complete. No subscription is required to try Pro features in the offline demo.</p>
    <p><strong>Pro</strong> 最多可同時連結五台電腦，每個連線對應一個目標。詳細狀態與遠端操作需要 Pro。你可以查看任務狀態、等待原因、代理上限和預算，要求「暫停」或「做完手邊工作再停」。電腦事先授權並通過安全檢查後，也能讓手動暫停的目標「繼續執行」。</p>
    <p lang="en"><strong>Pro</strong> supports up to five desktop links at once, one goal per link. Detailed status and remote controls require Pro. See ticket status, reasons for waiting, agent limits and budgets. Choose Pause or Finish current work. Resume requires a manual pause, prior desktop permission and local safety checks.</p>
    <p>Pro 到期後，免費版會顯示最早連結的一台電腦。你仍可解除任一連結、管理帳號或回復購買項目。解除連結不會停止電腦上的工作。若使用較舊的手機版看不到簡要進度，請更新至 1.0.0 第 6 版或更新版本。</p>
    <p lang="en">After Pro expires, Free shows the first linked computer. You can still unlink any computer, manage your account or restore purchases. Unlinking leaves desktop work running. If an older app cannot show basic progress, update to 1.0.0 build 6 or later.</p>
    <table><caption>自動續訂參考價 · <span lang="en">Example auto-renewal prices</span></caption>
      <thead><tr><th scope="col">地區<br><span lang="en">Region</span></th><th scope="col">每月<br><span lang="en">Monthly</span></th><th scope="col">每年<br><span lang="en">Yearly</span></th></tr></thead>
      <tbody><tr><th scope="row">台灣<br><span lang="en">Taiwan</span></th><td>NT$150</td><td>NT$1,290</td></tr>
      <tr><th scope="row">美國<br><span lang="en">US</span></th><td>US$4.99</td><td>US$39.99</td></tr></tbody>
    </table>
    <p>支援訂閱的版本可在「帳號」選「查看商店價格」。是否開放購買、當地售價與幣別以 App Store 或 Google Play 顯示為準。Pro 不含 AI 方案或模型額度。沒有顯示訂閱選項時，仍可使用免費版。</p>
    <p lang="en">In supported versions, open Account and select See store prices. Availability, local prices and currency depend on the App Store or Google Play offer shown to you. AI plans and model usage are separate. You can keep using Free even if no offer appears.</p>
    </section>`;

const manage = `<p><a href="https://apps.apple.com/account/subscriptions">管理 App Store 訂閱 · <span lang="en">Manage App Store subscriptions</span></a><br>
    <a href="https://play.google.com/store/account/subscriptions">管理 Google Play 訂閱 · <span lang="en">Manage Google Play subscriptions</span></a></p>`;
const deletionWarning = `<p><strong>刪除帳號不會取消自動續訂。</strong>如果不想再扣款，請先到原購買商店取消訂閱。刪除後無法再用原帳號回復購買項目，既有訂閱也不會移轉至新帳號。</p>
    <p lang="en"><strong>Deleting your account does not cancel automatic renewal.</strong> To avoid further charges, cancel in the original store first. After deletion you cannot restore purchases with that account. Existing subscriptions do not transfer to a new account.</p>`;
const eula = `<a href="https://www.apple.com/legal/internet-services/itunes/dev/stdeula/">Apple 標準授權合約（EULA） · <span lang="en">Apple Standard EULA</span></a>`;

// A deleted account cannot sign back in. Separate active records from the
// provider's time-travel window so the two public notices stay consistent.
const retention = `<p>刪除的資料會立即從使用中的資料庫移除。防濫用計數器分開保存，最長一天到期，系統每 15 分鐘清理一次。Cloudflare D1 的復原紀錄在免費方案保留 7 天，付費方案為 30 天。</p>
    <p lang="en">Deleted records are immediately removed from the active database. Separate rate-limit counters expire within a day. Cleanup runs every 15 minutes. Cloudflare D1 keeps recovery history for 7 days on the free plan and 30 days on paid plans.</p>
    <p><a href="https://developers.cloudflare.com/d1/platform/limits/">Cloudflare D1 復原期限 · Recovery limits</a></p>`;

const pages: Record<string, [string, string, string]> = {
  '/': [
    '手機遠端控制',
    'Mobile companion',
    `<p>用手機免費查看一個目標的整合進度。想知道任務卡在哪裡，或需要遠端暫停時，請使用 Pro。</p>
    <p lang="en">Track integration progress for one goal for free. With Pro, see why tickets are waiting and request a pause from your phone.</p>
    <h2>開始配對 · Pair your computer</h2>
    <ol><li>在手機 App 建立帳號，將復原碼存入密碼管理工具，點選配對。<br>Create an account in the app, keep the recovery code in your password manager and start pairing.</li>
    <li>在電腦開啟專案，使用 0.7.0 以上的指令列工具。將第二行的 FULL_GOAL_ID 換成第一行列出的完整目標 ID。<br>Open the project with CLI version 0.7.0 or later. Replace FULL_GOAL_ID with the complete ID from the first command.<code>aixlarity goal list</code><code>aixlarity mobile FULL_GOAL_ID</code></li>
    <li>在終端機輸入手機配對碼，確認兩端帳號完全相同，再輸入 yes。按 Ctrl-C 就會結束連線。<br>Enter the pairing code at the prompt. Type yes only if the accounts match. Press Ctrl-C to disconnect.</li></ol>
    <p>配對後請讓電腦保持連線。只有要讓 Pro 帳號從手機繼續執行時，才在第二行指令最後加上 <b>--allow-resume</b>。繼續執行可能會用到 AI 額度。審查與授權一律留在電腦上。</p>
    <p lang="en">Keep your computer online. Add <b>--allow-resume</b> to the second command only if you want Pro to resume work remotely. Resuming can use your AI allowance. Reviews and approvals stay on the desktop.</p>
    ${plans}
    <p><a href="/terms#renewal">自動續訂、取消與回復購買項目 · <span lang="en">Renewal, cancellation and restore</span></a></p>
    <h2>沒收到更新？<small lang="en">Missing an update?</small></h2>
    <p>先確認電腦未進入睡眠，終端機的手機連線指令也仍在執行。接著在手機的「總覽」點一下「重新整理」。如果你已要求暫停，請查看電腦是否回覆已暫停。</p>
    <p lang="en">Check that the computer is awake and the connection command is still running, then tap Refresh in Overview. After requesting a pause, look for the computer’s reply to confirm it took effect.</p>
    <p><a href="https://github.com/voidful/Aixlarity/tree/main/mobile">手機版原始碼與建置說明 · Source and build guide ↗</a></p>`,
  ],
  '/privacy': [
    '隱私權說明',
    'Privacy',
    `<p>手機連線為選用功能。Cloudflare 代為處理請求，Aixlarity 可讀取傳送的資料。連線使用 HTTPS，未提供端對端加密。</p>
    <p>我們儲存隨機帳號、復原碼與登入憑證的雜湊值，以及裝置別名、連線時間、最近一次進度、依派工原因統計的任務數與額度、遠端指令及執行結果。請勿在別名中加入機密。電腦端不會傳送程式碼、檔案路徑、工作名稱或提示詞。用來限制請求頻率的網路位址雜湊值會定期清除。</p>
    <p>登入效期為 30 天。配對碼 5 分鐘後失效，已連線的裝置離線滿一天後會自動清除。使用電子郵件登入時，我們會保存信箱地址，驗證碼效期為 10 分鐘。可在手機<a href="/unlink">解除配對</a>，或<a href="/delete">刪除帳號</a>及其關聯資料。</p>
    <div lang="en"><p>Optional pairing uses Cloudflare and HTTPS. Aixlarity can read relay data. There is no end-to-end encryption. We store an account ID, hashed credentials, device alias, connection times, latest counts by stage and scheduling reason, budget, and the latest action and result. Avoid secrets in aliases. The bridge omits code, paths, task names and prompts. Temporary rate limits use hashed IP buckets.</p>
    <p>Sessions last 30 days. Pairing codes expire in 5 minutes. Device records are cleaned up after a day offline. If you use email sign-in, we store your email address. Verification codes expire in 10 minutes. <a href="/unlink">Unpair in the app</a> or <a href="/delete">delete your account</a> and associated records.</p></div>
    <h2>購買與驗證資料<small lang="en">Purchases and verification</small></h2>
    <p>訂閱 Pro 時，App 會把隨機產生的 Aixlarity 帳號識別碼交給 Apple 或 Google，以核對訂閱歸屬。付款由商店處理，Aixlarity 不會取得信用卡號。購買或回復購買項目時，App 會把商店名稱、商品代碼及 Apple 交易編號或 Google Play 購買權杖傳給連線服務。</p>
    <p lang="en">When you subscribe, the app sends your random Aixlarity account ID to Apple or Google to identify the subscriber. The store handles payment. Aixlarity never receives your card number. For purchases and restores, the app sends the store, product ID and Apple transaction ID or Google Play purchase token to the relay.</p>
    <p>為了驗證、回復購買項目和定期確認續訂或退款，服務會向原商店查詢，並在 Cloudflare D1 保存與帳號連結的商店、商品、加密的購買識別碼、交易識別碼雜湊值、訂閱狀態、到期與驗證時間。這些紀錄可保留至刪除帳號，商店另依其規定保存交易紀錄。</p>
    <p lang="en">The relay checks with the original store to verify and restore purchases and to recheck renewals and refunds. Cloudflare D1 stores the store and product, encrypted purchase reference, hashed purchase identifier, status, expiry and check times linked to your account. These records may remain until account deletion. Stores retain their own transaction records under their policies.</p>
    ${deletionWarning}
    ${manage}
    ${retention}`,
  ],
  '/terms': [
    '使用條款',
    'Terms',
    `<p>僅限連線至你有權操作的專案。配對前核對帳號，妥善保管復原碼。任何取得復原碼的人都能登入及刪除帳號。遺失復原碼無法補發。請勿分享配對碼或復原碼。</p>
    <p>服務有使用量限制，可能中斷或延遲。送出要求後，電腦可能仍在執行工作並產生模型費用。需要立即處理時，請直接在電腦確認。</p>
    <div lang="en"><p>Use only projects you are authorized to control. Check the account before pairing. Protect your codes. Anyone with a recovery code can sign in or delete the account. Lost codes cannot be reissued.</p>
    <p>The service has usage limits and may be delayed or unavailable. Sending an action does not guarantee execution. Model charges may continue after a pause request. Verify urgent actions at the desktop.</p></div>
    ${plans}
    <h2 id="renewal">續訂、取消與回復購買項目<small lang="en">Renewal, cancellation and restore</small></h2>
    <p>確認購買後，由 Apple 帳號或 Google Play 扣款，依你選擇的方案按月或按年自動續訂，直到你取消為止。若不續訂，請在當期結束至少 24 小時前到 App Store 取消，或在下次扣款日前到 Google Play 取消。請到原購買商店確認續訂日與到期日。</p>
    <p lang="en">Your Apple Account or Google Play is charged when you confirm. Plans renew automatically each month or year until canceled. To avoid renewal, cancel in the App Store at least 24 hours before the current period ends or in Google Play before the next billing date. Check the original store for renewal and expiry dates.</p>
    ${manage}
    <p>換機或重裝後，請用原本的 Aixlarity 帳號與商店帳號登入，在「帳號」選「回復購買項目」。如果商店已扣款，請先回復購買項目，避免重複付費。Pro 到期後仍可使用免費版。</p>
    <p lang="en">After reinstalling or changing phones, sign in with your original Aixlarity and store accounts. Open Account and choose Restore purchases. If you were charged, restore before buying again. Free features remain available after Pro expires.</p>
    ${deletionWarning}
    <p>透過 App Store 下載的 App 適用下列授權合約。<br><span lang="en">The following license applies to App Store downloads.</span><br>${eula}</p>`,
  ],
  // Someone following a data-removal link should never land on a form
  // that erases their entire account.
  '/unlink': [
    '移除一台電腦的資料',
    'Remove one desktop’s data',
    `<p>到 App 的「裝置」找到該電腦，選「解除連結」並確認。系統會移除這台電腦的連線資料、最近進度與操作紀錄，保留你的帳號。</p>
    <p lang="en">Open Devices, find the computer, select Unlink and confirm. This removes the connection, latest progress and action record for that computer. Your account stays active.</p>
    <p>解除連結會讓該電腦的連線憑證立即失效。其他裝置和本機專案不受影響，電腦端已啟動的工作會繼續執行。</p>
    <p lang="en">Unlinking immediately invalidates that desktop’s connection token. Other devices and local files are unaffected. Running work continues on the desktop.</p>
    ${retention}`,
  ],
  '/delete': [
    '刪除帳號',
    'Delete account',
    `<p><a href="/unlink">只想移除一台電腦並保留帳號？<br>Remove a desktop and keep your account</a></p>
    <p>永久刪除 Aixlarity 帳號、登入連線、裝置配對、進度、加密的購買識別碼與訂閱權益紀錄。電腦上的工作仍會繼續。商店另依其規定保存交易紀錄。</p>
    <p lang="en">Permanently remove your account, sessions, devices, snapshots, encrypted purchase references and entitlement records. Desktop work continues. Stores retain their own transaction records under their policies.</p>
    ${deletionWarning}
    ${manage}
    <p>在下方輸入復原碼，勾選確認後按「永久刪除」。也可以在 App 的「帳號」選「刪除帳號」。</p>
    <p lang="en">Enter your recovery code, check the box and select Delete permanently. In the app you can also open Account and select Delete account.</p>
    <form id="erase" autocomplete="off">
    <label>復原碼 · Recovery code<input type="password" id="recovery" required maxlength="43" autocomplete="off"></label>
    <div id="email"></div>
    <label><input type="checkbox" required> 我了解無法復原 · I understand this is permanent</label>
    <button type="submit">永久刪除 · Delete permanently</button></form>
    <p id="notice" role="status"></p>
    ${retention}`,
  ],
};

const deletion = `
const el=id=>document.getElementById(id)
async function post(path,data){
  try{
    const r=await fetch('/v1/'+path,{method:'POST',redirect:'error',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)})
    return r.ok && (await r.json()).ok===true
  }catch{return false}
}
el('erase').onsubmit=async e=>{
  e.preventDefault()
  const data=el('mail')?.value?{email:el('mail').value,code:el('otp').value}:{recovery:el('recovery').value}
  const ok=await post('delete',data)
  if(ok)el('erase').remove()
  el('notice').textContent=ok?'帳號已刪除 · Account deleted':'刪除失敗，請確認驗證資料後再試 · Check your credentials and try again.'
}
if(el('mail')){
  el('mail').oninput=()=>{el('recovery').required=!el('mail').value}
  el('send').onclick=async()=>{
    el('notice').textContent=await post('auth/start',{email:el('mail').value})?'請查收驗證信 · Check your inbox':'請稍後再試 · Try again later'
  }
}`;
const mail = `<label>或使用信箱 · Or email<input id="mail" type="email"></label>
  <button id="send" type="button">寄送驗證碼 · Send code</button>
  <label>驗證碼 · Verification code<input id="otp" inputmode="numeric" maxlength="6"></label>`;

export function page(path: string, email: boolean) {
  check(Object.hasOwn(pages, path), 'not_found', 404);
  const [zh, en, content] = pages[path];
  const nonce = randomToken();
  return new Response(
    `<!doctype html><html lang="zh-Hant-TW"><meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>${zh} · ${en} — Aixlarity</title>
    <style nonce="${nonce}">
    *{box-sizing:border-box}body{margin:0;background:#0b1e30;color:#efeff4;font:17px/1.7 system-ui,sans-serif}
    main{max-width:760px;margin:auto;padding:5vh 6vw 9vh}header,footer{display:flex;gap:1.2rem;align-items:center;flex-wrap:wrap}
    header a{font-size:21px;font-weight:720;color:white;text-decoration:none}header{margin-bottom:7vh}
    i{display:inline-block;width:26px;height:26px;border:4px solid #52ded0;border-radius:50%;vertical-align:middle;margin-right:.6em}
    i:after{content:"";display:block;width:38px;margin:8px -10px;border-top:2px solid #52ded0}
    h1{font-size:clamp(2em,6vw,3em);line-height:1.17;letter-spacing:-.035em}small{display:block;margin-top:.5em;color:#6edbce;font-size:.52em;letter-spacing:0}
    p,li{color:#d3e1e8;margin:1em 0}ol{padding-left:1.35em}li::marker,a{color:#70e6d7}a{overflow-wrap:anywhere}
    code{display:block;overflow-wrap:anywhere;background:#122f44;padding:.6em 1em;margin:.5em 0;border-left:3px solid #50daaf}
    h2{margin-top:2em;line-height:1.3}strong,b{color:white}b{overflow-wrap:anywhere}
    table{width:100%;font-size:clamp(.86rem,3.9vw,1rem);border-collapse:collapse;font-variant-numeric:tabular-nums}
    caption{text-align:left;padding:.75em 0;font-weight:650}td,th{border-bottom:1px solid #365269;padding:.65em .25em;text-align:right}
    th:first-child{text-align:left}thead{color:#70e6d7;background:#122f44}table span{font-size:.9em}
    footer{border-top:1px solid #405968;margin-top:3em;padding-top:2em;font-size:14px}
    label{display:block;margin:1.2em 0}input:not([type=checkbox]),button{display:block;padding:.8em;width:100%;font:inherit;border-radius:.5em;border:0}input[type=checkbox]{width:1.2em;height:1.2em}button{background:#67e6d1;color:#102536;font-weight:700;cursor:pointer}button[type=submit]{background:#ffbf82}
    </style><main><header><a href="/"><i></i>Aixlarity</a>Mobile</header>
    <h1>${zh}<small lang="en">${en}</small></h1>
    ${content.replace('<div id="email"></div>', email ? mail : '')}
    <section id="support"><h2>聯絡開發者<small lang="en">Contact the developer</small></h2>
    <p><a href="https://github.com/voidful/Aixlarity/issues/new">回報使用問題 · Report a problem on GitHub</a></p>
    <p>GitHub 上的回報會公開顯示。請只提供 App 版本、作業系統與重現步驟。需要協助或有隱私權問題，請來信 <a href="mailto:support@eric-lam.com">support@eric-lam.com</a>。切勿提供復原碼、配對碼、收據、購買權杖或專案資料。</p>
    <p lang="en">GitHub issues are public. Include only the app version, operating system and steps to reproduce. For privacy questions or help, email <a href="mailto:support@eric-lam.com">support@eric-lam.com</a>. Never send recovery codes, pairing codes, receipts, purchase tokens or project data.</p></section>
    <footer><a href="/privacy">隱私權 · Privacy</a><a href="/terms">條款 · Terms</a>
    <a href="/delete">刪除帳號 · Delete account</a><a href="https://aixlarity.com/">Aixlarity ↗</a></footer></main>
    ${path === '/delete' ? '<script nonce="' + nonce + '">' + deletion + '</script>' : ''}</html>`,
    {
      headers: {
        'Content-Type': 'text/html;charset=utf-8',
        'Cache-Control': 'no-store',
        'Referrer-Policy': 'no-referrer',
        'Content-Security-Policy': `default-src 'none'; script-src 'nonce-${nonce}'; style-src 'nonce-${nonce}'; connect-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'`,
      },
    },
  );
}
