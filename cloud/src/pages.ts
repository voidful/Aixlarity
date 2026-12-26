import { check, randomToken } from './common.ts';

// A deleted account cannot sign back in. Separate active records from the
// provider's time-travel window so the two public notices stay consistent.
const retention = `<p>刪除的資料會立即從使用中的資料庫移除。防濫用計數器分開保存，最長一天到期，系統每 15 分鐘清理一次。Cloudflare D1 的復原紀錄在免費方案保留 7 天，付費方案為 30 天。</p>
    <p lang="en">Deleted records are immediately removed from the active database. Separate rate-limit counters expire within a day. Cleanup runs every 15 minutes. Cloudflare D1 keeps recovery history for 7 days on the free plan and 30 days on paid plans.</p>
    <p><a href="https://developers.cloudflare.com/d1/platform/limits/">Cloudflare D1 復原期限 · Recovery limits</a></p>`;

const pages: Record<string, [string, string, string]> = {
  '/': [
    '手機遠端控制',
    'Mobile companion',
    `<p>在手機上查看多個 AI 的工作進度、等候原因、待處理事項和預算。離開電腦時，也能傳送暫停要求。</p>
    <p lang="en">Track progress, scheduling delays, attention requests and budget from your phone. Ask agents to pause while you are away.</p>
    <h2>開始配對 · Pair your computer</h2>
    <ol><li>在手機 App 建立帳號，將復原碼存入密碼管理工具，點選配對。<br>Create an account in the app, keep the recovery code in your password manager and start pairing.</li>
    <li>在電腦開啟專案，使用 0.7.0 以上的指令列工具。將第二行的 FULL_GOAL_ID 換成第一行列出的完整目標 ID。<br>Open the project with CLI version 0.7.0 or later. Replace FULL_GOAL_ID with the complete ID from the first command.<code>aixlarity goal list</code><code>aixlarity mobile FULL_GOAL_ID</code></li>
    <li>在終端機輸入手機配對碼，確認兩端帳號完全相同，再輸入 yes。按 Ctrl-C 就會結束連線。<br>Enter the pairing code at the prompt. Type yes only if the accounts match. Press Ctrl-C to disconnect.</li></ol>
    <p>目前免費，可連結一台電腦查看進度並要求暫停。電腦必須保持連線。離線試用的多台裝置與進階操作只供示範。<br>Link one computer for free to check progress and request a pause. Keep it online. Multiple computers and extra controls are available in the offline demo only.</p>
    <h2>沒收到更新？<small lang="en">Missing an update?</small></h2>
    <p>先確認電腦沒有進入睡眠，且終端機內的連線程式仍在執行，再到手機「總覽」點選「重新整理」。若已要求暫停，請以電腦回覆的結果為準。</p>
    <p lang="en">Check that the computer is awake and the connection command is still running, then tap Refresh in Overview. After requesting a pause, look for the computer’s reply to confirm it took effect.</p>
    <p><a href="https://github.com/voidful/Aixlarity/tree/main/mobile">手機版原始碼與建置說明 · Source and build guide ↗</a></p>`,
  ],
  '/privacy': [
    '隱私權說明',
    'Privacy',
    `<p>手機連線為選用功能。Cloudflare 代為處理請求，Aixlarity 可讀取傳送的資料。連線使用 HTTPS，未提供端對端加密。</p>
    <p>我們儲存隨機帳號、復原碼與登入憑證的雜湊值，以及裝置別名、連線時間、最近一次進度、依派工原因統計的工單數與額度、遠端指令及執行結果。請勿在別名中加入機密。電腦端不會傳送程式碼、檔案路徑、工作名稱或提示詞。限流用的網路位址雜湊值會定期清除。</p>
    <p>登入效期為 30 天。配對碼 5 分鐘後失效，已連線的裝置離線滿一天後會自動清除。可在手機<a href="/unlink">解除配對</a>，或<a href="/delete">刪除帳號</a>及其關聯資料。啟用信箱或訂閱後，驗證身分與付款狀態會另用到電子郵件或加密的購買識別碼。商店依其規定保存交易紀錄。</p>
    <div lang="en"><p>Optional pairing uses Cloudflare and HTTPS. Aixlarity can read relay data. There is no end-to-end encryption. We store an account ID, hashed credentials, device alias, connection times, latest counts by stage and scheduling reason, budget, and the latest action and result. Avoid secrets in aliases. The bridge omits code, paths, task names and prompts. Temporary rate limits use hashed IP buckets.</p>
    <p>Sessions last 30 days. Pairing codes expire in 5 minutes. Device records are cleaned up after a day offline. <a href="/unlink">Unpair in the app</a> or <a href="/delete">delete your account</a> and associated records. When enabled, email sign-in uses an email address and billing uses encrypted purchase references. Store transaction retention is separate.</p></div>
    ${retention}`,
  ],
  '/terms': [
    '使用條款',
    'Terms',
    `<p>僅限連線至你有權操作的專案。配對前核對帳號，妥善保管復原碼。任何取得復原碼的人都能登入及刪除帳號。遺失復原碼無法補發。請勿分享配對碼或復原碼。</p>
    <p>服務有使用量限制，可能中斷或延遲。送出要求後，電腦可能仍在執行工作並產生模型費用。需要立即處理時，請直接在電腦確認。手機連線目前免費。日後若啟用自動續訂，請在原商店管理或取消，刪除帳號不會取消訂閱。</p>
    <div lang="en"><p>Use only projects you are authorized to control. Check the account before pairing. Protect your codes. Anyone with a recovery code can sign in or delete the account. Lost codes cannot be reissued.</p>
    <p>The service has usage limits and may be delayed or unavailable. Sending an action does not guarantee execution. Model charges may continue after a pause request. Verify urgent actions at the desktop. Pairing is currently free. If subscriptions become available, manage or cancel renewal at the original store. Account deletion does not cancel renewal.</p></div>`,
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
    <p>刪除 Aixlarity 帳號、所有登入連線、已配對的裝置、進度與訂閱權限紀錄，無法復原。電腦上的工作會繼續。若有訂閱，請先到原商店取消。</p>
    <p lang="en">Permanently remove your account, sessions, devices, snapshots and entitlement records. Desktop work continues. Cancel any subscription at its store first.</p>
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
    footer{border-top:1px solid #405968;margin-top:3em;padding-top:2em;font-size:14px}
    label{display:block;margin:1.2em 0}input:not([type=checkbox]),button{display:block;padding:.8em;width:100%;font:inherit;border-radius:.5em;border:0}input[type=checkbox]{width:1.2em;height:1.2em}button{background:#67e6d1;color:#102536;font-weight:700;cursor:pointer}button[type=submit]{background:#ffbf82}
    </style><main><header><a href="/"><i></i>Aixlarity</a>Mobile</header>
    <h1>${zh}<small lang="en">${en}</small></h1>
    ${content.replace('<div id="email"></div>', email ? mail : '')}
    <section id="support"><h2>聯絡開發者<small lang="en">Contact the developer</small></h2>
    <p><a href="https://github.com/voidful/Aixlarity/issues/new">回報使用問題 · Report a problem on GitHub</a></p>
    <p>GitHub 上的回報會公開顯示。請只提供 App 版本、作業系統與重現步驟。需要協助或有隱私權問題，請來信 <a href="mailto:support@eric-lam.com">support@eric-lam.com</a>。切勿提供復原碼、配對碼或專案資料。</p>
    <p lang="en">GitHub issues are public. Include only the app version, operating system and steps to reproduce. For privacy questions or help, email <a href="mailto:support@eric-lam.com">support@eric-lam.com</a>. Never send recovery codes, pairing codes or project data.</p></section>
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
