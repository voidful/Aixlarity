// Read only aggregate GA4 reports. Reuse the emitter's allowlist so a renamed
// event, a test label or an extra spreadsheet column cannot become a user need.
import { signal } from '../../docs/usage.mjs';
import { desktopSignal, desktopTasks } from '../../crates/aixlarity-cli/ui/usage-codes.js';

const fields = ['eventName', 'ax_surface', 'ax_page', 'ax_lang', 'ax_step', 'ax_pain', 'ax_need'];
export const query = {
    dimensions: fields.map(field => ({ name: field === 'eventName' ? field : 'customEvent:' + field })),
    metrics: [{ name: 'eventCount' }],
    dateRanges: [{ startDate: '7daysAgo', endDate: 'yesterday' }],
    dimensionFilter: { filter: { fieldName: 'customEvent:ax_surface',
        inListFilter: { values: ['site', 'desktop'], caseSensitive: true } } },
    limit: '100000',
};

const implicit = new Map([['page_view', 'view'], ['ax_desktop_start', 'start'], ['ax_need_open', 'need_open'],
    ['ax_need_cancel', 'need_cancel'], ['ax_need_submit', 'need_submit']]);
const blank = new Set(['', '(not set)', '(未設定)', '(未設置)', '(未指定)']);
function readRows(head, rows, exploration = false) {
    const compact = !head.includes('ax_pain') && !head.includes('ax_need') && head.includes('ax_step');
    if (compact) head = [...head, 'ax_pain', 'ax_need'];
    const positions = [...fields, 'eventCount'].map(field => head.indexOf(field));
    if (positions.includes(-1) || new Set(head).size !== head.length) throw new Error('請確認匯出檔的欄位名稱與順序。');
    const result = { rows: [], excluded: 0, thresholded: false };
    let total;
    let observed = 0;
    for (let row of rows) {
        if (compact) {
            const code = row[positions[4]] ?? '';
            const [, pain, need] = /^need\.([a-z]+)\.([a-z]+)$/.exec(code) ?? [];
            row = [...row, pain ?? '', need ?? ''];
        }
        const [name, surface, page, lang, step, pain, need, count] = positions.map(i => blank.has(row[i]) ? '' : row[i]);
        const n = Number(count?.replaceAll(',', ''));
        const valid = /^(?:\d+|\d{1,3}(?:,\d{3})+)$/.test(count) && Number.isSafeInteger(n);
        if (!name && !surface && !page && !lang && !step && !pain && !need) {
            if (valid) total = n;
            continue;
        }
        // Compare the export's own total before removing unrecognized events.
        // A capped table can otherwise make a common failure look rare.
        if (valid) observed += n;
        const code = implicit.get(name) ?? step;
        const expected = surface === 'desktop' ? desktopSignal(lang, code, pain, need)
            : signal({ page, lang }, code, { pain, need });
        if (row.length !== head.length || !expected || expected.params.ax_surface !== surface
            || expected.params.ax_page !== page || expected.name !== name
            || (expected.params.ax_step ?? '') !== step || (expected.params.ax_pain ?? '') !== pain
            || (expected.params.ax_need ?? '') !== need || !valid || n < 1) {
            result.excluded++;
            continue;
        }
        result.rows.push({ name, surface, page, lang, step, pain, need, n });
    }
    if (exploration && (total === undefined ? result.rows.length + result.excluded >= 500 : observed !== total)) {
        result.partial = true;
    }
    return result;
}

export function fromApi(report) {
    const rows = report.rows ?? [];
    if ((report.rowCount ?? 0) !== rows.length || report.metadata?.dataLossFromOtherRow ||
        report.metadata?.samplingMetadatas?.length) throw new Error('只取得部分資料或抽樣結果，請縮短報表期間。');
    const head = [...report.dimensionHeaders, ...report.metricHeaders].map(h => h.name.replace(/^customEvent:/, ''));
    const data = readRows(head, rows.map(r => [...r.dimensionValues, ...r.metricValues].map(v => v.value ?? '')));
    data.thresholded = Boolean(report.metadata?.subjectToThresholding);
    return data;
}

// GA exports can have comment lines, a localized header, quoted thousands
// separators and a totals row. Only the eight recognized fields survive parsing.
function parseLine(line, delimiter) {
    const fields = [];
    let value = '', quoted = false;
    for (let i = 0; i < line.length; i++) {
        if (line[i] === '"') {
            if (quoted && line[i + 1] === '"') { value += '"'; i++; }
            else quoted = !quoted;
        } else if (!quoted && line[i] === delimiter) {
            fields.push(value.trim());
            value = '';
        } else value += line[i];
    }
    if (quoted) throw new Error('有一列的引號不完整。');
    return [...fields, value.trim()];
}

export function fromExport(text) {
    const lines = text.trim().split(/\r?\n/).filter(l => l.trim() && !l.trimStart().startsWith('#'));
    const header = lines.shift() ?? '';
    const sep = header.includes('\t') ? '\t' : ',';
    const head = parseLine(header, sep).map(label => {
        if (/^(Event name|事件名稱)$/i.test(label)) return 'eventName';
        if (/^(Event count|事件計數|事件次數|事件數量|事件數)$/i.test(label)) return 'eventCount';
        return label.replace(/^customEvent:/, '');
    });
    return readRows(head, lines.map(line => parseLine(line, sep)), true);
}

const tasks = [['copy', 'copy_manual', 'copy_recovered'], ['repo', 'repo_invalid', 'repo_recovered'],
    ['search', 'search_miss', 'search_recovered']];
const appTasks = desktopTasks.map(key => [key, key + '_blocked', key + '_recovered']);
// A website visit and a desktop opt-in window are different denominators.
// The caller must choose a surface, even for a combined export.
export function summarize(data, lang = '', page = '', surface = 'site') {
    const desktop = surface === 'desktop';
    const events = data.rows.filter(row => row.surface === surface && (!lang || lang === row.lang)
        && (!page || page === row.page));
    const count = (name, step) => events.reduce((n, row) =>
        n + (row.name === name && (!step || step === row.step) ? row.n : 0), 0);
    const rank = (filter, label) => {
        const groups = new Map();
        for (const row of events.filter(filter)) {
            const key = label(row);
            groups.set(key, (groups.get(key) ?? 0) + row.n);
        }
        return [...groups].sort(([a, x], [b, y]) => y - x || a.localeCompare(b));
    };
    const answer = row => row.name === 'ax_need_submit';
    return {
        views: count(desktop ? 'ax_desktop_start' : 'page_view'), opens: count('ax_need_open'), answers: count('ax_need_submit'),
        cancels: count('ax_need_cancel'),
        problems: (desktop ? appTasks : tasks).map(([key, obstacle, recovery]) => {
            const attempts = count('ax_attempt', key);
            const blocked = count('ax_obstacle', obstacle);
            const recovered = count('ax_recovery', recovery);
            // A desktop window reports one initial outcome, and a recovery
            // always includes a success. Website actions can fail after an
            // earlier success in the same page, so this equality is app-only.
            const consistent = recovered <= blocked && blocked <= attempts
                && (!desktop || count('ax_success', key + '_done') === attempts - blocked + recovered);
            return { key, attempts, blocked, recovered, consistent };
        }),
        pains: rank(answer, row => row.pain), needs: rank(answer, row => row.need),
        pairs: rank(answer, row => row.pain + '/' + row.need),
        actions: desktop ? rank(row => row.name === 'ax_success', row => row.step.slice(0, -5))
            : rank(row => ['ax_interest', 'ax_try', 'ax_android_link', 'ax_install'].includes(row.name), row => row.step),
    };
}

// Only a confirmed reply contains both choices. Never join to a separate
// operation, even when it shares the same language, page and date.
export function pairedNeeds(report, pain) {
    const rows = report.pairs.flatMap(([key, count]) => {
        const [problem, need] = key.split('/');
        return problem === pain ? [[need, count]] : [];
    });
    return { total: rows.reduce((sum, [, count]) => sum + count, 0), rows };
}
