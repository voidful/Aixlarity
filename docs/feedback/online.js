'use strict';

// Only the public site loads this file. Local copies of the questionnaire
// keep their network policy of connect-src 'none'. No identifiers in URLs,
// storage, cookies or telemetry. The participant holds the only withdrawal key.
function privateFeedback(get) {
    if (location.origin !== 'https://aixlarity.com' || window.top !== window.self || !crypto.subtle) return;
    const send = get('send'), consent = get('confirmSend'), code = get('withdrawCode');
    const remove = get('withdraw'), agree = get('confirmWithdrawal'), typed = get('withdrawInput');
    const hex = bytes => Array.from(bytes, n => n.toString(16).padStart(2, '0')).join('');
    const canonical = () => typed.value.trim().toLowerCase();
    let record, key, sent, expiry, withdrawal, zh, busy = false;
    const say = (tw, en) => zh ? tw : en;

    async function post(route, body) {
        const controller = new AbortController();
        const timeout = setTimeout(() => controller.abort(), 15000);
        try {
            return await fetch('https://feedback.aixlarity.com/v1/' + route, {
                method: 'POST', mode: 'cors', credentials: 'omit', cache: 'no-store',
                referrerPolicy: 'no-referrer', redirect: 'error', signal: controller.signal,
                headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body),
            });
        } finally {
            clearTimeout(timeout);
        }
    }

    function draw() {
        const uncertain = sent === 'unknown', received = sent === 'received', removed = sent === 'removed';
        const locked = uncertain || received || removed;
        consent.disabled = agree.disabled = typed.disabled = busy;
        send.disabled = busy || !consent.checked || received || removed;
        remove.disabled = busy || !agree.checked || !canonical();
        get('edit').disabled = busy;
        get('edit').hidden = locked;
        get('previewTitle').hidden = locked || sent === 'pending';
        get('online').hidden = !record;
        get('sendActions').hidden = received || removed;
        get('receipt').hidden = removed;
        get('onlineInfo').hidden = received || removed;
        get('useCode').hidden = !received && !uncertain;
        get('useCode').disabled = busy;
        // Only offer another channel after a definite failure. A lost
        // acknowledgment might already represent a stored response.
        const fallback = sent === 'refused' || sent === 'full';
        get('saveInstead').hidden = !fallback;
        if (fallback) get('saveOriginal').href = get('download').href;
        else get('saveOriginal').removeAttribute('href');
        if (record) {
            for (const panel of [get('privateShare'), get('share')]) panel.hidden = locked || busy;
        }
        const date = expiry && new Date(expiry * 1000).toLocaleString(zh ? 'zh-TW' : 'en', { dateStyle: 'medium', timeStyle: 'short' });
        get('sendStatus').textContent = ({
            pending: say('正在送出，請稍候。', 'Sending your response…'),
            received: say('已收到。回覆保留至 ' + date + '。請妥善保管撤回碼。', 'Received. Retained until ' + date + '. Keep your withdrawal code safe.'),
            removed: say('已撤回這筆回覆。', 'This response has been withdrawn.'),
            unknown: say('連線中斷，無法確認是否收到。請保留撤回碼，可再次送出相同回覆，不會重複計算。', 'Delivery unconfirmed. Keep your code. You can retry the same response without creating a duplicate.'),
            full: say('目前收到較多回覆，請稍後重試，或下載檔案。', 'The inbox is busy. Try later or download your response.'),
            refused: say('服務未接受這份回覆，可能還不支援你使用的版本。', 'Response not accepted. The service may not support this version yet.'),
        })[sent] || '';
        get('withdrawStatus').textContent = ({
            pending: say('正在撤回…', 'Withdrawing…'),
            done: say('已撤回，後續分析將排除這筆回覆。', 'Withdrawn. This response is excluded from future analyses.'),
            absent: say('找不到這筆回覆。請確認撤回碼，或檢查是否已撤回或到期。', 'Response not found. Check your code. It may already be withdrawn or expired.'),
            bad: say('撤回碼應以 ax1- 開頭，後面有 32 個英數字元。', 'Use the code starting with ax1- followed by 32 hexadecimal characters.'),
            retry: say('無法確認是否撤回。請保留撤回碼，稍後再試。', 'Withdrawal unconfirmed. Keep the code and try again later.'),
        })[withdrawal] || '';
    }

    function show(answer) {
        if (get('saveCode').hasAttribute('href')) URL.revokeObjectURL(get('saveCode').href);
        get('saveCode').removeAttribute('href');
        consent.checked = false;
        record = answer?.source === 'real' ? answer : undefined;
        sent = expiry = undefined;
        key = code.value = record ? 'ax1-' + hex(crypto.getRandomValues(new Uint8Array(16))) : '';
        if (key) {
            const receipt = 'Aixlarity · 私人撤回碼 · Private withdrawal code\n' + key +
                '\nhttps://aixlarity.com/feedback/index.html#withdraw\n請勿公開 · Do not share\n';
            get('saveCode').href = URL.createObjectURL(new Blob([receipt], { type: 'text/plain' }));
        }
        draw();
    }

    async function submit() {
        if (!record || busy || !consent.checked || ['received', 'removed'].includes(sent)) return;
        const retrying = sent === 'unknown';
        busy = true;
        sent = 'pending';
        draw();
        try {
            const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key));
            const response = await post('responses', {
                permission: 'private-90d-v1', proof: hex(new Uint8Array(digest)), answer: record,
            });
            if (response.status === 200 || response.status === 201) {
                const data = await response.json();
                if (!Number.isSafeInteger(data?.expires) || data.expires <= 0) throw Error('Missing receipt');
                expiry = data.expires;
                sent = 'received';
            } else if (retrying || response.status >= 500) sent = 'unknown';
            else sent = response.status === 429 ? 'full' : 'refused';
        } catch {
            sent = 'unknown';
        } finally {
            busy = false;
            draw();
            get('onlineTitle').focus();
        }
    }

    function openWithdrawal() {
        get('withdrawPanel').open = true;
        agree.checked = false;
        withdrawal = undefined;
        draw();
        typed.focus();
    }

    async function withdraw() {
        if (busy || !agree.checked) return;
        const input = canonical();
        if (!/^ax1-[a-f0-9]{32}$/.test(input)) {
            withdrawal = 'bad';
            draw();
            return;
        }
        busy = true;
        withdrawal = 'pending';
        draw();
        try {
            const result = await post('withdrawals', { key: input });
            if (result.status === 204) {
                withdrawal = 'done';
                if (key === input) sent = 'removed';
                typed.value = '';
            } else withdrawal = result.status === 404 ? 'absent' : 'retry';
        } catch {
            withdrawal = 'retry';
        } finally {
            busy = agree.checked = false;
            draw();
        }
    }

    get('withdrawPanel').hidden = false;
    consent.checked = agree.checked = false;
    typed.value = '';
    consent.onchange = agree.onchange = draw;
    typed.oninput = () => {
        // A confirmation belongs to one exact code.
        agree.checked = false;
        withdrawal = undefined;
        draw();
    };
    get('useCode').onclick = () => { typed.value = key; openWithdrawal(); };
    remove.onclick = withdraw;
    send.onclick = submit;
    if (location.hash === '#withdraw') openWithdrawal();
    return {
        show, language(chinese) { zh = chinese; draw(); },
        hasAttempt() { return ['unknown', 'received', 'removed', 'pending'].includes(sent); },
    };
}
