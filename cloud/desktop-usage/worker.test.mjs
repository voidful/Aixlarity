import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { collect, measurement } from './worker.mjs';
import { desktopTasks, desktopPains, desktopNeeds } from '../../crates/aixlarity-cli/ui/usage-codes.js';
import { pains, needs } from '../../docs/usage.mjs';

const client = '73cef04a74bf4694a634409baa02f418';
const body = { consent: 'desktop-v1', client, lang: 'zh_tw', event: { kind: 'start' } };
const secret = 'test-only&hidden';
const env = { GA_API_SECRET: secret, BURST: { limit: async ({ key }) => ({ success: key === 'desktop' }) } };
const url = 'https://desktop-usage.aixlarity.com/v1/events';
const request = (data = body, headers = {}, suffix = '') => new Request(url + suffix, {
    method: 'POST', headers: { 'Content-Type': 'application/json', ...headers },
    body: typeof data === 'string' ? data : JSON.stringify(data),
});
const packet = event => measurement({ ...body, event });

test('the only outgoing request uses a fixed destination and rebuilt fields', async () => {
    const calls = [];
    const response = await collect(request(body, {
        'User-Agent': 'private header', 'CF-Connecting-IP': '192.0.2.7', 'X-Forwarded-For': '192.0.2.7',
        'Referer': 'https://example.com/private', 'X-Aixlarity': 'private',
    }), env, async (u, options) => {
        calls.push([u, options]);
        return new Response('private service response');
    });
    assert.equal(response.status, 204);
    assert.equal(await response.text(), '');
    assert.equal(response.headers.has('Access-Control-Allow-Origin'), false);
    assert.equal(calls.length, 1);
    const [[target, options]] = calls;
    assert.equal(target.origin + target.pathname, 'https://www.google-analytics.com/mp/collect');
    const build = readFileSync(new URL('../../docs/build.mjs', import.meta.url), 'utf8');
    assert.equal(target.searchParams.get('measurement_id'), build.match(/const MEASUREMENT = '(G-\w+)'/)[1]);
    assert.equal(target.searchParams.get('api_secret'), secret);
    assert.equal(options.redirect, 'manual');
    assert.doesNotMatch(JSON.stringify(options), /192\.0\.2|private|test-only/);
    const payload = JSON.parse(options.body);
    assert.deepEqual(payload.consent, { ad_user_data: 'DENIED', ad_personalization: 'DENIED' });
    assert.match(payload.client_id, /^\d{10}\.\d{1,10}$/);
    assert.ok(Number(payload.client_id.split('.')[0]) >= 0x80000000);
    assert.equal(payload.events[0].name, 'ax_desktop_start');
    const { session_id, ...fields } = payload.events[0].params;
    assert.ok(Number.isSafeInteger(session_id) && session_id > 0);
    assert.deepEqual(fields, { ax_surface: 'desktop', ax_lang: 'zh_tw', ax_page: 'workspace' });
});

test('denominator, first outcome and subsequent recovery use fixed steps', () => {
    for (const task of desktopTasks) {
        const observed = outcome => packet({ kind: 'operation', task, outcome }).events
            .map(e => [e.name, e.params.ax_step]);
        assert.deepEqual(observed('blocked'), [['ax_attempt', task], ['ax_obstacle', task + '_blocked']]);
        assert.deepEqual(observed('done'), [['ax_attempt', task], ['ax_success', task + '_done']]);
        assert.deepEqual(observed('recovered'), [['ax_success', task + '_done'], ['ax_recovery', task + '_recovered']]);
    }
    for (const kind of ['need_open', 'need_cancel']) assert.equal(packet({ kind }).events[0].name, 'ax_' + kind);
    for (const pain of desktopPains) for (const need of desktopNeeds) {
        assert.ok(Object.hasOwn(pains, pain) && Object.hasOwn(needs, need));
        const [answer] = packet({ kind: 'need_submit', pain, need }).events;
        assert.equal(answer.name, 'ax_need_submit');
        assert.equal(answer.params.ax_step, 'need.' + pain + '.' + need);
        assert.equal(answer.params.ax_pain, pain);
        assert.equal(answer.params.ax_need, need);
    }
});

test('no browser, private data, unknown operation, nested extras, oversize or duplicate keys', async () => {
    const refuse = [
        new Request(url), request(body, {}, '?project=private'), request(body, { Origin: 'null' }),
        request(body, { Authorization: 'Bearer private' }), request(body, { Cookie: 'private' }),
        request(body, { 'Sec-GPC': '1' }), request(body, { DNT: '1' }),
        request(body, { 'Content-Type': 'text/plain' }), request(body, { 'Content-Length': '600' }),
        request('x'.repeat(513)), request('{"lang":"private",' + JSON.stringify(body).slice(1)),
        ...[null, false, { ...body, consent: 'no' }, { ...body, client: 'other' }, { ...body, client: client + '\n' },
            { ...body, project: 'private' }, { ...body, lang: 'zh_tw-X' }, { ...body, lang: ['zh_tw'] }].map(b => request(b)),
        ...[null, 'text', [], { kind: 'start', text: 'private' }, { kind: 'need_open', pain: 'approval' },
            { kind: 'need_submit', pain: ['waiting'], need: 'review' },
            { kind: 'need_submit', pain: 'constructor', need: 'quota' },
            { kind: 'need_submit', pain: 'waiting', need: 'review', url: 'private' },
            { kind: 'operation', task: 'plan', outcome: 'blocked', error: 'private' },
            { kind: 'operation', task: 'project', outcome: 'unknown' },
            { kind: 'operation', task: 'file:///private', outcome: 'done' }].map(event => request({ ...body, event })),
    ];
    let sent = 0;
    for (const input of refuse) {
        const result = await collect(input, env, () => { sent++; });
        assert.ok(result.status >= 400 && result.status < 500);
    }
    assert.equal(sent, 0);
});

test('unconfigured, throttled and unavailable relays never echo secrets or retry', async () => {
    let calls = 0;
    const fail = () => { calls++; throw Error(secret); };
    assert.equal((await collect(request(), {}, fail)).status, 503);
    const full = { ...env, BURST: { limit: async () => ({ success: false }) } };
    assert.equal((await collect(request(), full, fail)).status, 429);
    assert.equal(calls, 0);
    for (const send of [fail, () => new Response(secret, { status: 400 })]) {
        const res = await collect(request(), env, send);
        assert.equal(res.status, 502);
        assert.equal(await res.text(), '');
    }
    assert.equal(calls, 1);
});
