// All labels come from this project. No imported string becomes HTML or a URL.
const byId = id => document.getElementById(id);
const labels = {
    install_options: '安裝方式', mobile_help: '手機版', android_help: 'Android 封閉測試',
    web_help: '網頁版', compare: '工具比較', plan_help: '免費版與 Pro 的差別',
    oversight_help: '互相監督', quota_help: '額度與預算', pairing_help: '手機配對',
    dispatch_help: '派工', waiting_help: '等待原因', trace_help: '追查卡關',
    report_help: '協作說明', review_help: '核對成果', handoff_help: '交接紀錄',
    instruction_help: '核對指示', approval_help: '授權要求', catch_up_help: '未讀進度',
    activity_help: '近期動態', feedback_link: '前往試用回饋表', 'shot-trace': '畫面示範 · 追查卡關',
    'shot-report': '畫面示範 · 協作說明', 'shot-overview': '畫面示範 · 其他目標',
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
    project: ['開啟專案', '確認選到一般資料夾時，畫面是否說明如何建立 Git 儲存庫。'],
    demo: ['開啟示範', '檢查範例專案能否順利開啟，以及錯誤時是否看得到重試方式。'],
    plan: ['送出規劃要求', '檢查使用者是否能辨識尚未登入的工具，以及必要的權限。'],
    goal: ['從工單建立目標', '檢查讀取檔案及貼上工單的格式提示和錯誤位置。'],
    dispatch: ['開始或繼續執行', '核對執行前的檢查結果、額度及解除暫停的指引。'],
    quota: ['調整預算或代理數量', '檢視可設定的範圍，以及變動後如何影響派工。'],
    direct: ['送出指示或修改計畫的要求', '檢查設定指示對象和判讀送達狀態的步驟。'],
    recap: ['查看未讀進度', '確認目標更新時仍可開啟未讀進度。'],
    report: ['查看協作說明', '確認大量工單的協作說明能否順利載入。'],
    review: ['檢視變更', '檢查版本已異動時，是否能重新載入最新的變更。'],
    accept: ['套用成果', '檢查衝突和版本變動時，是否清楚說明如何重新核對。'],
    oversight: ['要求互相監督', '檢查執行前的工具選擇、登入狀態和檢查失敗提示。'],
};
const appPains = { setup: '安裝與設定', repo: '開啟專案', login: '連結 AI 工具', waiting: '找出卡住的原因',
    approval: '判斷該不該允許操作', review: '核對成果' };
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
    const surface = byId('surface').value;
    const desktop = surface === 'desktop';
    byId('page').disabled = desktop;
    const r = summarize(data, byId('lang').value, desktop ? '' : byId('page').value, surface);
    const pain = id => (desktop && appPains[id]) || pains[id][0];
    byId('unit').textContent = desktop ? '桌面視窗開啟分析次數' : '納入分析的頁面瀏覽次數';
    byId('basis').textContent = desktop
        ? '每次開啟分析後，各類操作只計第一次結果。同類操作先失敗再成功才計入重試，可能是不同專案。'
        : '同一次頁面瀏覽，每個步驟的嘗試、卡關、重試成功各計一次。未觀察到成功時，無法判斷使用者是否放棄。';
    byId('action-title').textContent = desktop ? '哪些操作成功了？' : '使用者看過的功能說明與點過的連結';
    byId('action-info').textContent = desktop
        ? '包括後來重試成功的操作。送出規劃或派工要求成功，仍需另外確認代理是否完成任務。'
        : '開啟說明與點選連結只能表示興趣。無法據此確認下載完成、加入測試或訂閱。';
    for (const id of ['views', 'opens', 'answers']) byId(id).textContent = format(r[id]);
    const missingOpens = r.answers > r.opens || r.cancels > r.opens || r.opens > r.views;
    byId('coverage').textContent = missingOpens
        ? '分析、開啟或送出的次數無法對上。請先檢查篩選條件、匯出列數和日期範圍。'
        : r.cancels ? `曾取消填寫 ${format(r.cancels)} 次。取消後仍可重新開啟並送出。` : '';
    const problems = byId('problems');
    problems.replaceChildren();
    const showRates = !data.partial && !data.thresholded;
    const ratio = (n, total) => total && showRates ? '（' + (100 * n / total).toFixed(1) + '%）' : '';
    for (const { key, attempts, blocked, recovered, consistent } of r.problems.sort((a, b) => b.blocked - a.blocked || b.attempts - a.attempts)) {
        if (desktop && !attempts && consistent) continue;
        const issue = element('div', '', 'issue');
        const [title, action] = issues[key];
        issue.append(element('strong', title));
        if (consistent && attempts) {
            issue.append(element('p', `嘗試 ${format(attempts)} 次，遇到問題 ${format(blocked)} 次${ratio(blocked, attempts)}，其中重試成功 ${format(recovered)} 次${ratio(recovered, blocked)}。`));
            if (blocked && showRates) issue.append(element('p', action));
        } else issue.append(element('p', consistent ? '尚未觀察到嘗試。' : '事件數量不一致，這個步驟暫不顯示比率。請檢查日期、篩選條件與匯出列數。'));
        problems.append(issue);
    }
    if (!problems.childElementCount) problems.append(element('p', '尚未觀察到操作。'));
    chart('pains', r.pains, pain);
    chart('needs', r.needs, id => needs[id][0]);
    const filter = byId('pair-filter');
    filter.replaceChildren(new Option('全部回覆', ''), ...r.pains.map(([id, count]) =>
        new Option(`${pain(id)} · ${format(count)} 筆`, id)));
    filter.disabled = !r.answers;
    const drawPairs = () => {
        const note = byId('pair-count');
        if (filter.value) {
            const { total, rows } = pairedNeeds(r, filter.value);
            note.textContent = `共 ${format(r.answers)} 筆回覆，其中 ${format(total)} 筆選了「${pain(filter.value)}」。下方只列出這 ${format(total)} 筆回覆選的需求。`;
            chart('pairs', rows, id => needs[id][0]);
        } else {
            note.textContent = r.answers ? `共 ${format(r.answers)} 筆回覆。箭頭左邊是遇到的問題，右邊是同一筆回覆選的需求。` : '';
            chart('pairs', r.pairs, id => {
                const [problem, need] = id.split('/');
                return pain(problem) + ' → ' + needs[need][0];
            });
        }
    };
    filter.onchange = drawPairs;
    drawPairs();
    chart('actions', r.actions, id => desktop ? issues[id][0] : labels[id] ?? id);
    byId('results').hidden = false;
}
byId('lang').onchange = byId('page').onchange = draw;
byId('surface').onchange = () => {
    byId('page').value = '';
    draw();
};
byId('source').onchange = async event => {
    const file = event.target.files[0];
    if (!file) return;
    byId('results').hidden = true;
    byId('lang').disabled = byId('page').disabled = byId('surface').disabled = true;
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
        const surfaces = new Set(data.rows.map(row => row.surface));
        for (const opt of byId('surface').options) opt.disabled = !surfaces.has(opt.value);
        byId('surface').value = surfaces.has('site') ? 'site' : 'desktop';
        for (const page of [...new Set(data.rows.filter(row => row.surface === 'site').map(row => row.page))].sort()) {
            byId('page').add(new Option(pageLabels[page] ?? page, page));
        }
        status.textContent = `納入 ${format(data.rows.length)} 列彙整資料。`;
        if (data.excluded) status.textContent += ` 已排除 ${format(data.excluded)} 列不符格式或範圍的資料。`;
        if (data.thresholded) status.textContent += ' Google 可能已隱藏未達門檻的資料，暫不顯示比率。';
        if (data.partial) status.textContent += ' 匯出資料可能不完整，暫不顯示比率。請縮短日期範圍後重新匯出，或改用彙整 API。';
        if (data.excluded || data.thresholded || data.partial) status.className = 'warn';
        if (!data.rows.length) {
            status.textContent += ' 目前無法判斷使用者有哪些需求。請確認日期、欄位與事件設定。';
            return;
        }
        byId('lang').disabled = byId('surface').disabled = false;
        draw();
    } catch {
        status.className = 'warn';
        status.textContent = '無法讀取。請確認匯出檔是完整、未抽樣的 GA4 彙整報表，欄位符合說明且小於 16 MB。';
    }
};
