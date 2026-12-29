import test from 'node:test';
import assert from 'node:assert/strict';
import { fromExport, summarize, query, fromApi, pairedNeeds } from './report.mjs';
import { exportWeek } from './export.mjs';
import { measurement } from '../../cloud/desktop-usage/worker.mjs';
import { desktopTasks, desktopPains, desktopNeeds } from '../../crates/aixlarity-cli/ui/usage-codes.js';

const header = 'eventName,ax_surface,ax_page,ax_lang,ax_step,ax_pain,ax_need,eventCount';
const rows = [
    'page_view,site,home,en,,,,100',
    'ax_attempt,site,home,en,copy,,,24',
    'ax_install,site,home,en,copy_install,,,20',
    'ax_obstacle,site,home,en,copy_manual,,,7',
    'ax_recovery,site,home,en,copy_recovered,,,3',
    'ax_interest,site,home,en,plan_help,,,32',
    'ax_android_link,site,android,zh_tw,play_opt_in,,,14',
    'ax_need_open,site,android,zh_tw,,,,5',
    'ax_need_open,site,home,en,,,,12',
    'ax_need_submit,site,android,zh_tw,need.mobile.price,mobile,price,3',
    'ax_need_submit,site,home,en,need.waiting.progress,waiting,progress,4',
    'ax_need_submit,site,home,en,need.quota.progress,quota,progress,1',
];
const fixture = [header, ...rows].join('\r\n');

test('follow a reported problem to the needs in the same replies, independently of action counts', () => {
    const data = fromExport([fixture,
        'ax_need_submit,site,home,en,need.waiting.alerts,waiting,alerts,2',
        'ax_need_submit,site,home,en,need.waiting.none,waiting,none,1',
        'ax_need_submit,desktop,workspace,en,need.waiting.review,waiting,review,3',
        'ax_need_submit,site,home,zh_tw,need.waiting.progress,waiting,progress,1',
    ].join('\n'));
    const site = summarize(data, 'en');
    assert.equal(site.answers, 8);
    assert.deepEqual(pairedNeeds(site, 'waiting'), {
        total: 7, rows: [['progress', 4], ['alerts', 2], ['none', 1]],
    });
    assert.deepEqual(pairedNeeds(site, 'mobile'), { total: 0, rows: [] });
    assert.equal(pairedNeeds(summarize(data), 'waiting').total, 8);
    assert.deepEqual(pairedNeeds(summarize(data, '', '', 'desktop'), 'waiting'),
        { total: 3, rows: [['review', 3]] });
});

test('flag possible truncated CSV when the total or the exploration row limit suggests missing events', () => {
    const h = '事件名稱,ax_surface,ax_page,ax_lang,ax_step,事件計數';
    const row = 'page_view,site,home,zh_tw,(未設定),2';
    const read = (total, n) => fromExport([h, ',,,,,' + total, ...Array(n).fill(row)].join('\r\n'));
    assert.equal(!!read('2', 1).partial, false);
    assert.equal(read('3', 1).partial, true);
    assert.equal(read('1', 1).partial, true);
    assert.equal(!!read('0', 0).partial, false);
    assert.equal(fromExport([h, ...Array(500).fill(row)].join('\n')).partial, true);
    assert.equal(!!read('"1,000"', 500).partial, false);
});

test('desktop attempts, successes and recoveries must balance for each operation', () => {
    const counts = (success, recovery = 2, blocked = 4) => {
        const values = [
            ['ax_attempt', 'plan', 9], ['ax_obstacle', 'plan_blocked', blocked],
            ['ax_recovery', 'plan_recovered', recovery], ['ax_success', 'plan_done', success],
            ['ax_success', 'project_done', 7],
        ];
        const csv = [header, ...values.filter(([, , n]) => n).map(([name, step, n]) =>
            [name, 'desktop', 'workspace', 'en', step, '', '', n].join(','))].join('\n');
        return summarize(fromExport(csv), 'en', '', 'desktop').problems.find(p => p.key === 'plan');
    };
    assert.equal(counts(7).consistent, true);
    assert.equal(counts(0, 0, 9).consistent, true);
    assert.equal(counts(9, 0, 0).consistent, true);
    assert.equal(counts(0).consistent, false);
    assert.equal(counts(6).consistent, false);
    assert.equal(counts(8).consistent, false);
    assert.equal(counts(10, 5).consistent, false);
    assert.equal(counts(0, 1, 10).consistent, false);
});

test('relay events round trip through a combined export without mixing denominators', () => {
    const actions = [{ kind: 'start' }, { kind: 'need_open' }, { kind: 'need_cancel' },
        { kind: 'need_submit', pain: 'repo', need: 'handoff' }];
    for (const task of desktopTasks) for (const outcome of ['blocked', 'recovered']) {
        actions.push({ kind: 'operation', task, outcome });
    }
    const desktopRows = actions.flatMap(event => measurement({ consent: 'desktop-v1',
        client: '73cef04a74bf4694a634409baa02f418', lang: 'zh_tw', event }).events.map(({ name, params }) =>
        [name, params.ax_surface, params.ax_page, params.ax_lang, params.ax_step, params.ax_pain, params.ax_need, 1].join(',')));
    const data = fromExport([fixture, ...desktopRows].join('\n'));
    const compact = desktopRows.map(r => r.split(',').filter((_, i) => i < 5 || i === 7).join(','));
    assert.equal(data.excluded, 0);
    assert.deepEqual(summarize(data), summarize(fromExport(fixture)));
    const desktop = summarize(data, '', '', 'desktop');
    assert.deepEqual(desktop, summarize(fromExport([header.replace('ax_pain,ax_need,', ''), ...compact].join('\n')), '', '', 'desktop'));
    assert.deepEqual([desktop.views, desktop.opens, desktop.answers, desktop.cancels], [1, 1, 1, 1]);
    assert.deepEqual(desktop.pairs, [['repo/handoff', 1]]);
    assert.equal(desktop.actions.length, desktopTasks.length);
    assert.equal(summarize(data, 'en', '', 'desktop').views, 0);
    for (const key of desktopTasks) {
        assert.deepEqual(desktop.problems.find(p => p.key === key),
            { key, attempts: 1, blocked: 1, recovered: 1, consistent: true });
    }
    for (const f of ['page_view,desktop,workspace,en,,,,1', 'ax_desktop_start,site,home,en,,,,1',
        'ax_success,desktop,workspace,en,copy_done,,,1', 'ax_need_submit,desktop,workspace,en,need.repo.price,repo,price,1']) {
        assert.equal(fromExport(header + '\n' + f).excluded, 1);
    }
});

test('the weekly reader accepts only the fixed desktop choices and preserves the surface', async () => {
    const answers = desktopPains.flatMap(pain => desktopNeeds.map(need => ({
        dimensionValues: ['ax_need_submit', 'desktop', 'workspace', 'en', 'need.' + pain + '.' + need, pain, need].map(value => ({ value })),
        metricValues: [{ value: '1' }],
    })));
    assert.deepEqual(query.dimensionFilter.filter.inListFilter.values, ['site', 'desktop']);
    const result = await exportWeek('123456789', 'temporary', async () => Response.json({
        dimensionHeaders: query.dimensions, metricHeaders: query.metrics, rowCount: answers.length, rows: answers,
    }));
    const data = fromApi(result);
    assert.equal(summarize(data, '', '', 'desktop').answers, answers.length);
    assert.equal(summarize(data).answers, 0);
    assert.equal(data.excluded, 0);
});

test('five dimensions in one GA4 free-form CSV give the same result as the API', () => {
    const compact = [header, ...rows].map(line => line.split(',').filter((_, i) => i < 5 || i === 7).join(',')).join('\n');
    assert.deepEqual(fromExport(compact), fromExport(fixture));
    assert.equal(fromExport(compact.replace('need.mobile.price', 'need.mobile.unknown')).excluded, 1);
    assert.equal(fromExport(fixture.replace('need.mobile.price', 'need.none.quota')).excluded, 1);
});

test('denominators, observed failures and requested improvements stay distinct', () => {
    const data = fromExport(fixture);
    const report = summarize(data);
    assert.equal(report.views, 100);
    assert.deepEqual(report.problems.find(s => s.key === 'copy'),
        { key: 'copy', attempts: 24, blocked: 7, recovered: 3, consistent: true });
    assert.equal(report.answers, 8);
    assert.deepEqual(report.needs, [['progress', 5], ['price', 3]]);
    assert.deepEqual(report.pairs[0], ['waiting/progress', 4]);
    assert.deepEqual(report.actions.find(([id]) => id === 'play_opt_in'), ['play_opt_in', 14]);
    assert.equal(summarize(data, 'en', 'home').answers, 5);
    assert.equal(summarize(data, 'en', 'android').answers, 0);
});

test('ignore malformed, private and unrelated fields and do not hide missing columns', () => {
    const invalid = ['ax_need_open,site,home,en,,waiting,progress,8',
        'ax_need_submit,site,home,en,,none,</script>,8',
        'ax_need_submit,site,home,en,,none,alerts,-5',
        'ax_need_submit,site,home,en,,none,alerts,1.2',
        'ax_need_submit,site,try,en,,none,alerts,12',
        'ax_need_submit,site,home,fr,,none,alerts,12',
        'ax_need_submit,site,home,en,,none,alerts,6,something',
        'ax_need_submit,site,home,en,,none,alerts,1e3',
        'ax_need_submit,desktop,home,en,,none,alerts,12',
        'ax_obstacle,site,home,en,search_pick,,,9'];
    const data = fromExport([header, ...invalid].join('\n'));
    assert.equal(data.rows.length, 0);
    assert.equal(data.excluded, invalid.length);
    assert.throws(() => fromExport('email,comment\nnobody@invalid.example,hi'));
    assert.throws(() => fromExport(header.replace('ax_lang', 'ax_need')));
    assert.throws(() => fromExport(header + '\n"broken'));
});

test('GA exploration export handles localized headings, BOM, comments, quoted counts and totals', () => {
    const input = '\ufeff# Aixlarity\r\n# 20261201-20261207\r\n事件名稱,ax_surface,ax_page,ax_lang,ax_step,ax_pain,ax_need,事件計數\r\n' +
        ',,,,,,,"1,222"\r\n"page_view","site",home,zh_tw,(未設定),(未設定),(未設定),"1,222"\r\n';
    assert.equal(summarize(fromExport(input)).views, 1222);
    assert.equal(summarize(fromExport(fixture.replaceAll(',', '\t'))).views, 100);
});

test('the aggregate API request has the same shape, never prints partial totals as complete', () => {
    const api = {
        dimensionHeaders: query.dimensions, metricHeaders: query.metrics, rowCount: 1,
        rows: [{ dimensionValues: rows[0].split(',').slice(0, 7).map(value => ({ value })),
            metricValues: [{ value: '100' }] }],
    };
    assert.equal(summarize(fromApi(api)).views, 100);
    assert.throws(() => fromApi({ ...api, rowCount: 2 }));
    assert.throws(() => fromApi({ ...api, metadata: { dataLossFromOtherRow: true } }));
    assert.throws(() => fromApi({ ...api, metadata: { samplingMetadatas: [{}] } }));
    assert.equal(fromApi({ ...api, metadata: { subjectToThresholding: true } }).thresholded, true);
    assert.equal(summarize(fromApi({ ...api, rows: undefined, rowCount: 0 })).answers, 0);
});

test('the optional weekly reader requests aggregates, rejects redirects and drops unrelated fields', async () => {
    const request = async (url, options) => {
        assert.equal(url, 'https://analyticsdata.googleapis.com/v1beta/properties/123456789:runReport');
        assert.equal(options.redirect, 'error');
        assert.equal(options.headers.Authorization, 'Bearer temporary');
        assert.deepEqual(JSON.parse(options.body), query);
        return Response.json({
            dimensionHeaders: query.dimensions, metricHeaders: query.metrics, rowCount: 1, extra: 'private',
            rows: [{ dimensionValues: rows[0].split(',').slice(0, 7).map(value => ({ value })),
                metricValues: [{ value: '100' }], unknown: 'private' }],
        });
    };
    const result = await exportWeek('123456789', 'temporary', request);
    assert.doesNotMatch(JSON.stringify(result), /private|temporary/);
    assert.equal(summarize(fromApi(result)).views, 100);
    await assert.rejects(exportWeek('123456789/anything', 'temporary', request), /GA4/);
    await assert.rejects(exportWeek('123456789', '', request), /GA4/);
    await assert.rejects(exportWeek('123456789', 'temporary', async () =>
        new Response('private', { status: 403 })), e => /403/.test(e.message) && !e.message.includes('private'));
});
