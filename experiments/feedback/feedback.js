'use strict';

// The browser and the offline reader must agree on both the choices and the
// questions skipped when there is no comparison. No free-form project details.
const clarity = [
    ['yes', 'Yes', '看得出來'],
    ['partial', 'Sometimes', '有時看得出來'],
    ['no', 'No', '看不出來'],
    ['na', 'Did not come up', '沒遇到這種情況'],
];
const rating = [
    ['1', '1 · Very dissatisfied', '1 · 非常不滿意'],
    ['2', '2 · Dissatisfied', '2 · 不滿意'],
    ['3', '3 · Neutral', '3 · 普通'],
    ['4', '4 · Satisfied', '4 · 滿意'],
    ['5', '5 · Very satisfied', '5 · 非常滿意'],
];
const questions = {
    source: ['project', 'Which experience are you describing?', '這次回覆來自哪種經驗？', [
        ['real', 'I used it on my own real task', '我親自用在實際任務上'],
        ['demo', 'Demo or tutorial', '示範或教學練習'],
        ['simulation', 'Simulation or automated test', '模擬或自動化測試'],
    ]],
    domain: ['project', 'What were you working on?', '你做的是哪一類產品？', [
        ['web', 'Website or web app', '網站或網頁應用程式'],
        ['mobile', 'Mobile app', '手機或平板應用程式'],
        ['desktop', 'Desktop app', '桌面應用程式'],
        ['backend', 'Backend or API', '後端服務或 API'],
        ['tools', 'Developer tools or libraries', '開發工具或程式庫'],
        ['data', 'Data, AI or research', '資料分析、AI 或研究'],
        ['infra', 'Infrastructure or operations', '基礎架構或維運'],
        ['games', 'Games or creative tools', '遊戲或創作工具'],
        ['hardware', 'Hardware or embedded systems', '硬體或嵌入式系統'],
        ['content', 'Documentation or education', '文件或教學內容'],
        ['other', 'Other', '其他'],
    ]],
    task: ['project', 'What was your main task?', '這次主要想完成什麼？', [
        ['build', 'Build a new product', '從頭開發產品'],
        ['feature', 'Add a feature', '新增功能'],
        ['fix', 'Find or fix a bug', '找出或修正錯誤'],
        ['review', 'Review changes', '審查程式碼變更'],
        ['test', 'Write or run tests', '撰寫或執行測試'],
        ['refactor', 'Refactor or migrate', '重構或移轉'],
        ['release', 'Integrate or deploy', '整合或部署'],
        ['other', 'Other', '其他'],
    ]],
    surface: ['project', 'Where did you use Aixlarity?', '你主要在哪裡使用 Aixlarity？', [
        ['desktop', 'Desktop app', '桌面版'],
        ['browser', 'Browser', '瀏覽器'],
        ['cli', 'Command line', '命令列'],
        ['ide', 'IDE sidebar', 'IDE 側邊欄'],
        ['other', 'Other', '其他'],
    ]],
    progress: ['experience', 'Could you tell who was doing what?', '你看得出每個代理在做什麼嗎？', clarity],
    action: ['experience', 'Could you tell when to step in?', '你看得出何時需要自己介入嗎？', clarity],
    blocker: ['experience', 'What caused the most difficulty?', '這次遇到的最大困難是什麼？', [
        ['none', 'No major difficulty', '沒遇到明顯困難'],
        ['setup', 'Setup or sign-in', '安裝、設定或登入'],
        ['plan', 'Splitting or assigning tasks', '拆解或分派任務'],
        ['status', 'Understanding progress', '掌握進度'],
        ['drift', 'Agents ignoring instructions', '代理偏離指示'],
        ['conflict', 'Overlapping edits or conflicts', '重複修改或發生衝突'],
        ['approval', 'Approvals or permissions', '核准或權限設定'],
        ['quota', 'Usage limits or cost', '額度或費用'],
        ['slow', 'Slow progress or stalls', '進度緩慢或停滯'],
        ['review', 'Review or test quality', '互審或測試品質'],
        ['recover', 'Stopping or resuming work', '停止或繼續工作'],
        ['quality', 'Quality of the result', '成果品質'],
        ['access', 'Language or accessibility', '語言或無障礙使用'],
        ['other', 'Other', '其他'],
    ]],
    outcome: ['experience', 'How did the task end?', '最後完成了嗎？', [
        ['done', 'Completed', '順利完成'],
        ['rework', 'Completed after manual fixes', '自行修正後完成'],
        ['ongoing', 'Still in progress', '還在進行中'],
        ['stopped', 'Stopped before completion', '未完成就停止'],
        ['blocked', 'Could not start', '無法開始'],
    ]],
    satisfaction: ['tools', 'Satisfaction with Aixlarity', '你對 Aixlarity 的滿意度', rating],
    alternative: ['tools', 'Another tool used on this task', '同一項任務還用過哪款工具？', [
        ['none', 'No comparable experience', '沒有可比較的經驗'],
        ['antigravity', 'Antigravity', 'Antigravity'],
        ['claude', 'Claude Code', 'Claude Code'],
        ['codex', 'Codex', 'Codex'],
        ['conductor', 'Conductor', 'Conductor'],
        ['copilot', 'GitHub Copilot', 'GitHub Copilot'],
        ['cursor', 'Cursor', 'Cursor'],
        ['emdash', 'Emdash', 'Emdash'],
        ['gemini', 'Gemini CLI', 'Gemini CLI'],
        ['vscode', 'VS Code Agents window', 'VS Code Agents 視窗'],
        ['other', 'Another tool or workflow', '其他工具或工作流程'],
    ]],
    otherSatisfaction: ['tools', 'Satisfaction with that alternative', '你對另一款工具的滿意度', rating],
    choice: ['tools', 'Which would you choose next time?', '下次做相同任務，你會優先選哪一款？', [
        ['alternative', 'The other tool', '另一款工具'],
        ['aixlarity', 'Aixlarity', 'Aixlarity'],
        ['tie', 'Either equally', '兩款都一樣'],
        ['neither', 'Neither', '兩款都不選'],
        ['unsure', 'Not sure', '還不確定'],
    ]],
};

function fields(paired) {
    return Object.keys(questions).filter(name => paired || !['otherSatisfaction', 'choice'].includes(name));
}

// Reject unknown fields (including pasted notes or contact details). Returning
// the keys in schema order makes a review digest independent of JSON formatting.
function validate(record) {
    if (!record || record.schema !== 'aixlarity.feedback.v1' || record.consent !== true ||
        typeof record.id !== 'string' || !/^[0-9a-f]{32}$/.test(record.id)) return null;
    const normalized = { schema: record.schema, id: record.id, consent: true };
    for (const name of fields(record.alternative !== 'none')) {
        if (!questions[name][3].some(([value]) => value === record[name])) return null;
        normalized[name] = record[name];
    }
    return Object.keys(normalized).length === Object.keys(record).length ? normalized : null;
}

function start() {
    const get = id => document.getElementById(id);
    const form = get('survey');
    const preview = get('preview');
    const payload = get('payload');
    const id = Array.from(crypto.getRandomValues(new Uint8Array(16)), n => n.toString(16).padStart(2, '0')).join('');
    const requested = new URLSearchParams(location.search).get('lang');
    let zh = /^zh/i.test(requested || navigator.language);
    const original = Array.from(document.querySelectorAll('[data-zh]'), node => [node, node.textContent]);

    function translate() {
        document.documentElement.lang = zh ? 'zh-TW' : 'en';
        document.title = zh ? '分享你的 Aixlarity 使用經驗' : 'Share your experience with Aixlarity';
        get('home').href = zh ? 'https://aixlarity.com/' : 'https://aixlarity.com/en/';
        get('language').lang = zh ? 'en' : 'zh-TW';
        get('language').textContent = zh ? 'English' : '繁體中文';
        for (const [node, en] of original) node.textContent = zh ? node.dataset.zh : en;
        get('status').textContent = '';
        for (const [name, [section, en, tw, choices]] of Object.entries(questions)) {
            let control = form.elements.namedItem(name);
            if (!control) {
                const label = document.createElement('label');
                control = document.createElement('select');
                control.name = name;
                control.required = true;
                label.append(document.createElement('span'), control);
                get(section).append(label);
            }
            control.previousElementSibling.textContent = zh ? tw : en;
            const selected = control.value;
            control.replaceChildren(new Option(zh ? '請選擇' : 'Choose one', ''));
            for (const [value, english, chinese] of choices) control.add(new Option(zh ? chinese : english, value));
            control.value = selected;
        }
    }

    function toggleComparison() {
        const other = form.elements.alternative.value;
        for (const name of ['otherSatisfaction', 'choice']) {
            const control = form.elements.namedItem(name);
            control.parentElement.hidden = control.disabled = !other || other === 'none';
            control.value = '';
        }
    }

    translate();
    toggleComparison();
    get('language').onclick = () => {
        zh = !zh;
        translate();
    };
    form.elements.alternative.onchange = toggleComparison;
    form.onsubmit = event => {
        event.preventDefault();
        const answers = Object.fromEntries(new FormData(form));
        const record = validate({ ...answers, schema: 'aixlarity.feedback.v1', id, consent: answers.consent === 'on' });
        if (!record) return;
        payload.value = JSON.stringify(record, null, 2);
        get('download').href = URL.createObjectURL(new Blob([payload.value], {type: 'application/json'}));
        get('share').hidden = record.source !== 'real';
        get('practice').hidden = !get('share').hidden;
        get('share').open = false;
        get('status').textContent = '';
        form.hidden = true;
        preview.hidden = false;
        get('previewTitle').focus();
    };
    get('edit').onclick = () => {
        URL.revokeObjectURL(get('download').href);
        get('download').removeAttribute('href');
        payload.value = '';
        preview.hidden = true;
        form.hidden = false;
        form.elements.source.focus();
    };
    get('copy').onclick = async () => {
        try {
            await navigator.clipboard.writeText(payload.value);
            get('status').textContent = zh ? '已複製，尚未送出。' : 'Copied. Nothing sent.';
        } catch {
            payload.focus();
            payload.select();
            get('status').textContent = zh ? '已選取內容，請手動複製。' : 'Response selected. Please copy it manually.';
        }
    };
    form.hidden = false;
}

if (typeof module !== 'undefined') module.exports = { validate, questions };
if (typeof document !== 'undefined') start();
