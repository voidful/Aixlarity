import test from 'node:test';
import assert from 'node:assert/strict';
import { fromExport, summarize, query, fromApi } from './report.mjs';
import { exportWeek } from './export.mjs';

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
        { key: 'copy', attempts: 24, blocked: 7, recovered: 3 });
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
