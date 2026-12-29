// All labels come from this project. No imported string becomes HTML or a URL.
const byId = id => document.getElementById(id);
const labels = {
    install_options: '安裝方式', mobile_help: '手機版', android_help: 'Android 封閉測試',
    web_help: '網頁版', compare: '工具比較', plan_help: '免費版與 Pro 的差別',
    oversight_help: '互相監督', quota_help: '額度與預算', pairing_help: '手機配對',
    dispatch_help: '派工', waiting_help: '等待原因', trace_help: '追查卡關',
    report_help: '協作報告', review_help: '核對成果', handoff_help: '交接紀錄',
    instruction_help: '核對指示', approval_help: '授權要求', catch_up_help: '未讀進度',
    activity_help: '近期動態', feedback_link: '前往試用回饋表', 'shot-trace': '畫面示範 · 追查卡關',
    'shot-report': '畫面示範 · 協作報告', 'shot-overview': '畫面示範 · 其他目標',
    'shot-dispatch': '畫面示範 · 派工預覽', 'shot-coordination': '畫面示範 · 團隊分工',
    'shot-recap': '畫面示範 · 進度回顧', 'shot-goal': '畫面示範 · 目標模式',
    'shot-timeline': '畫面示範 · 時間軸', 'shot-list': '畫面示範 · 工單清單', 'shot-team': '畫面示範 · 三位代理',
    try_demo: '開啟練習', try_quota: '試算派工', try_catch_up: '練習查看未讀進度', try_shop: '練習接手工單',
    play_group: '開啟 Android 測試群組', play_opt_in: '前往 Play 測試頁', play_store: '前往 Play 商店',
    mac_arm: '下載 Mac 版 · Apple 晶片', mac_intel: '下載 Mac 版 · Intel', releases: '查看所有版本',
    copy_install: '複製安裝指令', repo_valid: '送出符合格式的儲存庫名稱',
};
const issues = {
    search: ['搜尋不到章節', '檢查章節名稱是否貼近讀者的用語，並補上常用同義詞。'],
    repo: ['儲存庫名稱格式不符', '檢查格式提示是否夠清楚，試貼幾種常用的 GitHub 網址。'],
    copy: ['無法自動複製安裝指令', '確認手動複製提示好找，並測試瀏覽器拒絕剪貼簿權限時的操作。'],
};
const format = n => n.toLocaleString('zh-TW');
function element(tag, text, style) {
    const e = document.createElement(tag);
    e.textContent = text;
    if (style) e.className = style;
    return e;
}
function chart(id, rows, label) {
    const body = byId(id);
    body.replaceChildren();
    if (!rows.length) body.append(element('p', '這個範圍沒有可用的紀錄。'));
    for (const [key, count] of rows) {
        const row = element('div', '', 'rank');
        const line = element('i', '');
        line.style.setProperty('--part', (count / rows[0][1] * 100) + '%');
        row.append(element('span', label(key)), element('strong', format(count)), line);
        body.append(row);
    }
}

let data;
function draw() {
    const r = summarize(data, byId('lang').value, byId('page').value);
    for (const id of ['views', 'opens', 'answers']) byId(id).textContent = format(r[id]);
    const partial = r.answers > r.opens || r.cancels > r.opens || r.opens > r.views;
    byId('coverage').textContent = partial
        ? '瀏覽、開啟或送出的次數無法對上。請先檢查篩選條件、匯出列數和日期範圍。'
        : r.opens ? `有 ${format(r.cancels)} 次瀏覽曾取消填寫。取消後仍可重新開啟並送出。` : '';
    const problems = byId('problems');
    problems.replaceChildren();
    for (const { key, attempts, blocked, recovered } of r.problems.sort((a, b) => b.blocked - a.blocked)) {
        const issue = element('div', '', 'issue');
        const [title, action] = issues[key];
        const ratio = (n, total) => total ? '（' + (100 * n / total).toFixed(1) + '%）' : '';
        const consistent = recovered <= blocked && blocked <= attempts;
        issue.append(element('strong', title));
        if (consistent && attempts) {
            issue.append(element('p', `嘗試 ${format(attempts)} 次，遇到問題 ${format(blocked)} 次${ratio(blocked, attempts)}，其中重試成功 ${format(recovered)} 次${ratio(recovered, blocked)}。`));
            if (blocked) issue.append(element('p', action));
        } else issue.append(element('p', consistent ? '尚未觀察到嘗試。' : '事件數量不一致，請檢查日期、篩選條件與匯出列數。'));
        problems.append(issue);
    }
    chart('pains', r.pains, id => pains[id][0]);
    chart('needs', r.needs, id => needs[id][0]);
    chart('pairs', r.pairs, id => {
        const [pain, need] = id.split('/');
        return pains[pain][0] + ' → ' + needs[need][0];
    });
    chart('actions', r.actions, id => labels[id] ?? id);
    byId('results').hidden = false;
}
byId('lang').onchange = byId('page').onchange = draw;
byId('source').onchange = async event => {
    const file = event.target.files[0];
    if (!file) return;
    byId('results').hidden = true;
    byId('lang').disabled = byId('page').disabled = true;
    const status = byId('notice');
    status.textContent = '正在整理報表…';
    status.className = '';
    try {
        if (file.size > 16 * 1024 * 1024) throw new Error();
        const text = (await file.text()).trim();
        if (event.target.files[0] !== file) return;
        data = text.startsWith('{') ? fromApi(JSON.parse(text)) : fromExport(text);
        byId('lang').value = '';
        byId('page').replaceChildren(new Option('所有頁面', ''));
        for (const page of [...new Set(data.rows.map(row => row.page))].sort()) {
            byId('page').add(new Option(pageLabels[page] ?? page, page));
        }
        status.textContent = `納入 ${format(data.rows.length)} 列彙整資料。`;
        if (data.excluded) status.textContent += ` 已排除 ${format(data.excluded)} 列不符格式或範圍的資料。`;
        if (data.thresholded) status.textContent += ' Google 可能已隱藏未達門檻的資料。';
        if (data.excluded || data.thresholded) status.className = 'warn';
        if (!data.rows.length) {
            status.textContent += ' 目前無法判斷使用者有哪些需求。請確認日期、欄位與事件設定。';
            return;
        }
        byId('lang').disabled = byId('page').disabled = false;
        draw();
    } catch {
        status.className = 'warn';
        status.textContent = '無法讀取。請確認匯出檔是完整、未抽樣的 GA4 彙整報表，欄位符合說明且小於 16 MB。';
    }
};
