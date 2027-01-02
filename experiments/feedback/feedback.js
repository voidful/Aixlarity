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
// Preserve the original choices and key order. Reviewers may already have
// checked a digest of a v1 response, including one without a comparison.
const legacyQuestions = {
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

const schemaName = 'aixlarity.feedback.v2';
const releases = ['0.27.0', '0.26.3', '0.26.2', '0.26.0', '0.25.0', '0.24.1', '0.24.0', '0.23.0', '0.22.1', '0.22.0', '0.21.0', '0.20.0', '0.19.0', '0.18.0', '0.17.0', '0.16.0', '0.15.0', '0.14.0', '0.13.0', '0.12.1', '0.12.0', '0.11.0', '0.10.0', '0.9.0', '0.8.0', '0.7.0', '0.6.0', '0.5.0', '0.4.0', '0.3.0', '0.2.1', '0.2.0']
    .map(version => ['app-v' + version, 'Release ' + version, '發行版 ' + version]);
// The stores can receive different builds. Keep the newest first for the
// guide links, and retain older builds so reviewed responses stay valid.
const previews = { ios: [9, 8, 7, 6, 5, 4, 3, 2, 1], android: [9, 8, 7, 6, 5, 3, 2, 1] };
function previewOption(build) {
    return [`mobile-1.0.0-${build}`, `Preview 1.0.0 (${build})`, `預覽版 1.0.0（${build}）`];
}
const unspecified = [
    ['source', 'Custom build from source', '自行從原始碼建置的版本'],
    ['unknown', 'Other version or not sure', '其他版本或不確定'],
];
function companion(surface) {
    return surface === 'ios' || surface === 'android';
}

// Do not accept a project path, a private revision or arbitrary URL as a build.
function builds(surface) {
    if (companion(surface)) return [...previews[surface].map(previewOption), ...unspecified];
    if (['desktop', 'browser', 'cli'].includes(surface)) return [...releases, ...unspecified];
    return unspecified;
}

function extend(name, additions) {
    const [section, en, zh, choices] = legacyQuestions[name];
    return [section, en, zh, [...choices.slice(0, -1), ...additions, choices.at(-1)]];
}

const questions = {
    surface: extend('surface', [
        ['ios', 'iOS companion preview', 'iOS 手機預覽版'],
        ['android', 'Android companion preview', 'Android 手機預覽版'],
    ]),
    build: ['project', 'Which Aixlarity build did you use?', '這次用的是哪個 Aixlarity 版本？',
        [...releases, ...Array.from(new Set(Object.values(previews).flat()), previewOption), ...unspecified]],
    source: legacyQuestions.source,
    connection: ['project', 'Did your own goal appear on your phone?', '手機有顯示你自己的目標嗎？', [
        ['linked', 'Yes, I saw my goal', '有，我看到了自己的目標'],
        ['attempted', 'I tried but could not connect', '試著連結自己的目標，但沒成功'],
    ]],
    domain: legacyQuestions.domain,
    task: extend('task', [
        ['monitor', 'Track agents or check progress', '追蹤代理或查看進度'],
        ['steer', 'Pause, finish or resume work', '暫停、收尾或繼續工作'],
    ]),
    progress: legacyQuestions.progress,
    action: legacyQuestions.action,
    blocker: extend('blocker', [
        ['pairing', 'Linking a desktop', '連結電腦'],
        ['sync', 'Stale updates or missing replies', '進度沒有更新或指令沒有回應'],
    ]),
    outcome: legacyQuestions.outcome,
    satisfaction: legacyQuestions.satisfaction,
    // These identify the tool the person used on the other copy of their
    // task. They are independent of the executors available in Aixlarity.
    alternative: extend('alternative', [
        ['grok', 'Grok Build', 'Grok Build'],
        ['muse', 'Muse Code', 'Muse Code'],
    ]),
    otherSatisfaction: legacyQuestions.otherSatisfaction,
    choice: legacyQuestions.choice,
};

function applies(name, answers) {
    if (name === 'connection') return companion(answers.surface) && answers.source === 'real';
    if (name === 'choice' || name === 'otherSatisfaction')
        return !!answers.alternative && answers.alternative !== 'none';
    return true;
}

function parse(text) {
    try {
        // JSON.parse keeps only the last value of a repeated key. Otherwise
        // a contradictory consent, comparison or review decision could be
        // silently discarded before checking the normalized answer digest.
        let keys = 0;
        const data = JSON.parse(text, (_, value) => {
            if (value && typeof value === 'object' && !Array.isArray(value)) keys += Object.keys(value).length;
            return value;
        });
        // In valid JSON every colon outside a string introduces one member.
        // Compare with the decoded count to catch escaped spellings too.
        let members = 0, quoted = false;
        for (let i = 0; i < text.length; i++) {
            if (quoted && text[i] === '\\') i++;
            else if (text[i] === '"') quoted = !quoted;
            else if (!quoted && text[i] === ':') members++;
        }
        return members === keys ? data : null;
    } catch { return null; }
}

// Reject unknown fields (including pasted notes or contact details). Returning
// the keys in schema order makes a review digest independent of JSON formatting.
function validate(record, { archived = false } = {}) {
    if (!record || ![schemaName, 'aixlarity.feedback.v1'].includes(record.schema) || record.consent !== true ||
        typeof record.id !== 'string' || !/^[0-9a-f]{32}$/.test(record.id)) return null;
    const fields = record.schema === schemaName ? questions : legacyQuestions;
    const normalized = { schema: record.schema, id: record.id, consent: true };
    for (const [name, field] of Object.entries(fields)) {
        if (!applies(name, record)) continue;
        const choices = name === 'build' ? builds(record.surface) : field[3];
        // Old exports keep the original machine value and therefore their digest.
        // The form and the relay only accept currently offered choices.
        const retired = name === 'surface' && record.surface === 'ide' &&
            (archived || record.schema === 'aixlarity.feedback.v1');
        if (!retired && !choices.some(([value]) => value === record[name])) return null;
        normalized[name] = record[name];
    }
    return Object.keys(normalized).length === Object.keys(record).length ? normalized : null;
}

function start() {
    const get = id => document.getElementById(id);
    const form = get('survey');
    const preview = get('preview');
    const payload = get('payload');
    const address = get('privateAddress');
    const online = window.privateFeedback?.(get, copy);
    const id = Array.from(crypto.getRandomValues(new Uint8Array(16)), n => n.toString(16).padStart(2, '0')).join('');
    const requested = new URLSearchParams(location.search).get('lang');
    let zh = /^zh/i.test(requested || navigator.language);
    const original = Array.from(document.querySelectorAll('[data-zh]'), node => [node, node.textContent]);

    function options(control, choices) {
        const selected = control.value;
        control.replaceChildren(new Option(zh ? '請選擇' : 'Choose one', ''));
        for (const [value, english, chinese] of choices) control.add(new Option(zh ? chinese : english, value));
        if (choices.some(([value]) => value === selected)) control.value = selected;
    }

    function updateBuilds() {
        const { surface, build, source } = form.elements;
        build.disabled = !surface.value;
        options(build, builds(surface.value));
        get('mobileHelp').hidden = !companion(surface.value);
        if (companion(surface.value)) source.setAttribute('aria-describedby', 'mobileHelp');
        else source.removeAttribute('aria-describedby');
    }

    function translate() {
        document.documentElement.lang = zh ? 'zh-TW' : 'en';
        document.title = zh ? '分享你的 Aixlarity 使用經驗' : 'Share your experience with Aixlarity';
        get('home').href = zh ? 'https://aixlarity.com/' : 'https://aixlarity.com/en/';
        get('language').lang = zh ? 'en' : 'zh-TW';
        get('language').textContent = zh ? 'English' : '繁體中文';
        for (const [node, en] of original) node.textContent = zh ? node.dataset.zh : en;
        get('status').textContent = get('addressStatus').textContent = '';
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
            if (name !== 'build') options(control, choices);
        }
        updateBuilds();
        online?.language(zh);
    }

    function toggleQuestions() {
        const answers = Object.fromEntries(new FormData(form));
        for (const name of ['connection', 'otherSatisfaction', 'choice']) {
            const control = form.elements.namedItem(name);
            control.parentElement.hidden = control.disabled = !applies(name, answers);
            if (control.disabled) control.value = '';
        }
    }

    translate();
    form.elements.source.parentElement.before(get('mobileHelp'));
    // An optional fragment can save two selections. Fragments stay off the
    // server, and a link can never answer the study questions or grant consent.
    const hint = new URLSearchParams(location.hash.slice(1));
    const { surface, build, connection, alternative } = form.elements;
    // A copied link may have accumulated conflicting hints. Leave an
    // ambiguous selection to the participant, just as with an unknown build.
    const one = name => hint.getAll(name).length === 1 ? hint.get(name) : null;
    const suggested = one('surface');
    const version = one('build');
    if (questions.surface[3].some(([value]) => value === suggested)) {
        surface.value = suggested;
        updateBuilds();
        if (builds(surface.value).some(([value]) => value === version)) build.value = version;
    }
    toggleQuestions();
    get('language').onclick = () => {
        zh = !zh;
        translate();
    };
    surface.onchange = () => {
        build.value = connection.value = '';
        updateBuilds();
        toggleQuestions();
    };
    form.elements.source.onchange = toggleQuestions;
    alternative.onchange = () => {
        form.elements.otherSatisfaction.value = form.elements.choice.value = '';
        toggleQuestions();
    };
    form.onsubmit = event => {
        event.preventDefault();
        const answers = Object.fromEntries(new FormData(form));
        const record = validate({ ...answers, schema: schemaName, id, consent: answers.consent === 'on' });
        if (!record) return;
        payload.value = JSON.stringify(record, null, 2);
        get('download').href = URL.createObjectURL(new Blob([payload.value], {type: 'application/json'}));
        const real = record.source === 'real';
        for (const panel of [get('privateShare'), get('share')]) {
            panel.hidden = !real;
            panel.open = false;
        }
        // Keep the recipient outside the survey and the exported JSON. A
        // read-only field also works offline without a registered mail app.
        address.value = real ? 'support@eric-lam.com' : '';
        online?.show(record);
        get('practice').hidden = real;
        get('status').textContent = get('addressStatus').textContent = '';
        form.hidden = true;
        preview.hidden = false;
        get('previewTitle').focus();
    };
    get('edit').onclick = () => {
        if (online?.hasAttempt()) return;
        online?.show();
        URL.revokeObjectURL(get('download').href);
        get('download').removeAttribute('href');
        address.value = payload.value = '';
        preview.hidden = true;
        form.hidden = false;
        form.elements.source.focus();
    };
    async function copy(field, status, success, fallback) {
        try {
            await navigator.clipboard.writeText(field.value);
            status.textContent = success;
        } catch {
            field.focus();
            field.select();
            status.textContent = fallback;
        }
    }
    get('copy').onclick = () => copy(payload, get('status'),
        zh ? '已複製回覆。' : 'Response copied.',
        zh ? '已選取內容，請手動複製。' : 'Response selected. Please copy it manually.');
    get('copyAddress').onclick = () => copy(address, get('addressStatus'),
        zh ? '已複製信箱地址，尚未寄出。' : 'Email address copied. Nothing sent.',
        zh ? '已選取信箱地址，請手動複製。' : 'Email address selected. Please copy it manually.');
    form.hidden = false;
}

if (typeof module !== 'undefined') module.exports = { validate, questions, builds, parse, schemaName };
if (typeof document !== 'undefined') start();
