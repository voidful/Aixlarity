// Only these public paths and short codes can reach Analytics. Never use a
// page title, link label, query string or form value as an event parameter.
const chinese = 'home many-agents supervision web-version compare faq roadmap participate android learn harness tickets scheduling judging teamwork recovery steering scale tools sandbox executors subagents refs';
const english = 'home many-agents supervision compare faq participate android harness';
const paths = new Map();
for (const [prefix, names] of [['/', chinese], ['/en/', english]]) {
    for (const name of names.split(' ')) paths.set(name === 'home' ? prefix : prefix + name + '/', name);
}
export const pageName = pathname => paths.get(pathname);

export const pains = Object.freeze({
    setup: ['下載或安裝', 'Downloading or installing'],
    copy: ['複製安裝指令', 'Copying an install command'],
    repo: ['輸入儲存庫網址', 'Entering a repository address'],
    search: ['找不到需要的說明', 'Finding the right instructions'],
    login: ['登入或連結代理', 'Signing in or connecting an agent'],
    plan: ['設定目標或看懂計畫', 'Setting a goal or reading the plan'],
    quota: ['分配額度', 'Allocating usage limits'],
    waiting: ['不知道卡在哪一步', 'Knowing what is holding up the work'],
    approval: ['不知道該不該允許操作', 'Deciding whether to approve an action'],
    review: ['確認成果是否符合需求', 'Checking whether the result meets my needs'],
    testing: ['加入 Android 封閉測試', 'Joining the Android closed test'],
    mobile: ['手機配對或查看進度', 'Pairing a phone or checking progress'],
    price: ['看不懂免費版與 Pro 的差別', 'Understanding Free and Pro'],
    other: ['其他步驟', 'Another step'],
    new: ['還沒開始使用', 'I have not started yet'],
    none: ['目前都很順利', 'Nothing so far'],
});
export const needs = Object.freeze({
    setup: ['更簡單的安裝與設定', 'Simpler setup'],
    providers: ['支援更多 AI 工具', 'Support for more AI tools'],
    examples: ['可直接照做的範例', 'Step-by-step examples'],
    quota: ['更清楚的額度與費用估算', 'Clearer usage and cost estimates'],
    progress: ['一眼看出進度與卡住的原因', 'Progress and blockers at a glance'],
    oversight: ['及早發現代理偏離目標', 'Earlier warnings when an agent goes off track'],
    handoff: ['看懂分工與交接過程', 'Clearer assignments and handoffs'],
    review: ['更容易核對成果與測試結果', 'Easier review of changes and tests'],
    recovery: ['中斷後能接著做', 'Resuming interrupted work'],
    alerts: ['需要我處理時再通知', 'Alerts when I need to act'],
    testing: ['更容易加入 Android 測試', 'Easier access to Android testing'],
    mobile: ['更方便的手機操作', 'Better controls on a phone'],
    price: ['更符合用量的方案', 'Plans that better fit my usage'],
    other: ['其他改善', 'Something else'],
    none: ['目前沒有想改善的項目', 'Nothing right now'],
});

const links = new Map([
    ['/try/', 'try_demo'], ['/try/#allocation', 'try_quota'], ['/try/#catch-up', 'try_catch_up'],
    ['/try/#shop', 'try_shop'], ['/#install', 'install_options'], ['/#mobile', 'mobile_help'],
    ['/android/', 'android_help'], ['/android/#join', 'android_help'], ['/android/#try', 'android_help'],
    ['/web-version/', 'web_help'], ['/compare/', 'compare'], ['/faq/#pro', 'plan_help'],
    ['/supervision/', 'oversight_help'], ['/many-agents/#allocation', 'quota_help'],
    ['/many-agents/#section-1', 'install_options'], ['/many-agents/#instructions', 'instruction_help'],
    ['/many-agents/#waits', 'waiting_help'], ['/many-agents/#recap', 'report_help'],
    ['/many-agents/#mobile', 'pairing_help'], ['/many-agents/#dispatch', 'dispatch_help'],
    ['/many-agents/#wait-overview', 'waiting_help'], ['/many-agents/#trace', 'trace_help'],
    ['/many-agents/#team-report', 'report_help'], ['/many-agents/#result-review', 'review_help'],
    ['/many-agents/#deliveries', 'handoff_help'], ['/many-agents/#check-instruction', 'instruction_help'],
    ['/many-agents/#requests', 'approval_help'], ['/many-agents/#unread', 'catch_up_help'],
    ['/many-agents/#activity', 'activity_help'], ['/feedback/', 'feedback_link'],
    ['/feedback/index.html', 'feedback_link'],
]);
const external = new Map([
    ['https://github.com/voidful/Aixlarity/releases/latest', 'releases'],
    ['https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-app-mac-arm64.dmg', 'mac_arm'],
    ['https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-app-mac-x64.dmg', 'mac_intel'],
    ['https://groups.google.com/g/aixlarity-android-test/about', 'play_group'],
    ['https://play.google.com/apps/testing/ai.aixlarity.mobile', 'play_opt_in'],
]);

export function actionFor(url) {
    if (url.origin === 'https://aixlarity.com') {
        const path = url.pathname.replace(/^\/en\//, '/');
        return links.get(path + url.hash) ?? links.get(path);
    }
    const target = url.origin + url.pathname;
    if (target === 'https://play.google.com/store/apps/details' &&
        url.searchParams.get('id') === 'ai.aixlarity.mobile') return 'play_store';
    return external.get(target);
}

// A link to another guide can unload its source before the tag sends a batch.
// Count that topic only on arrival. A direct bookmark then counts exactly once,
// too. No storage, redirect or navigation delay is needed between documents.
export function topicFor(url) {
    if (url.origin !== 'https://aixlarity.com' || !pageName(url.pathname)) return;
    return actionFor(url);
}

const events = new Map();
for (const [name, steps] of Object.entries({
    page_view: 'view',
    ax_interest: 'install_options mobile_help android_help web_help compare plan_help oversight_help quota_help pairing_help dispatch_help waiting_help trace_help report_help review_help handoff_help instruction_help approval_help catch_up_help activity_help feedback_link shot-trace shot-report shot-overview shot-dispatch shot-coordination shot-recap shot-goal shot-timeline shot-list shot-team',
    ax_try: 'try_demo try_quota try_catch_up try_shop',
    ax_android_link: 'play_group play_opt_in play_store',
    ax_install: 'mac_arm mac_intel releases copy_install repo_valid',
    ax_search: 'search_pick',
    ax_attempt: 'search copy repo',
    ax_obstacle: 'search_miss copy_manual repo_invalid',
    ax_recovery: 'search_recovered copy_recovered repo_recovered',
    ax_need_open: 'need_open',
    ax_need_cancel: 'need_cancel',
    ax_need_submit: 'need_submit',
})) {
    for (const step of steps.split(' ')) events.set(step, name);
}
const allowed = (choices, code) => typeof code === 'string' && Object.hasOwn(choices, code);

export function signal({ page, lang }, step, answer = {}) {
    const name = events.get(step);
    if (!name || typeof page !== 'string' || !['zh_tw', 'en'].includes(lang)) return;
    const path = (lang === 'en' ? '/en/' : '/') + (page === 'home' ? '' : page + '/');
    if (pageName(path) !== page) return;
    const params = { ax_surface: 'site', ax_page: page, ax_lang: lang };
    if (step === 'need_submit') {
        if (!allowed(pains, answer?.pain) || !allowed(needs, answer?.need)) return;
        params.ax_pain = answer.pain;
        params.ax_need = answer.need;
        // Free-form explorations display at most five row dimensions. Keep
        // a reversible pair in the step column as well as separate GA filters.
        params.ax_step = 'need.' + answer.pain + '.' + answer.need;
    } else if (name !== 'page_view' && !name.startsWith('ax_need_')) {
        params.ax_step = step;
    }
    return { name, params };
}

export function privacySignal(settings) {
    return settings.globalPrivacyControl === true || ['1', 'yes'].includes(settings.doNotTrack);
}

// One count per step and page visit. Retries belong to the same incident.
// Nothing, including pending errors or answers, carries over from before opt-in.
const recovered = new Map([
    ['search_pick', ['search_miss', 'search_recovered']],
    ['copy_install', ['copy_manual', 'copy_recovered']],
    ['repo_valid', ['repo_invalid', 'repo_recovered']],
]);
const attempts = new Map([...recovered].flatMap(([success, [problem]]) =>
    [success, problem].map(step => [step, problem.split('_')[0]])));
export function visit(scope, deliver) {
    const seen = new Set();
    return function record(step, answer) {
        const event = signal(scope, step, answer);
        if (!event || event.name === 'ax_recovery' || event.name === 'ax_attempt') return false;
        if (step === 'need_cancel' && (!seen.has('need_open') || seen.has('need_submit'))) return false;
        if (step === 'need_submit' && !seen.has('need_open')) return false;
        const recovery = recovered.get(step);
        const attempt = attempts.get(step);
        if (attempt && !seen.has(attempt)) {
            if (!deliver(signal(scope, attempt))) return false;
            seen.add(attempt);
        }
        const sent = !seen.has(step) && deliver(event);
        if (sent) seen.add(step);
        if (recovery && seen.has(step) && seen.has(recovery[0]) && !seen.has(recovery[1])) {
            if (deliver(signal(scope, recovery[1]))) seen.add(recovery[1]);
        }
        return sent;
    };
}
