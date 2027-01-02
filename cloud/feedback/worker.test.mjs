// All requests stay inside workerd and a fresh in-memory D1 instance. Test
// records never enter the public study or enter the count of participants.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { local } from './local.mjs';

const key = 'ax1-' + '58'.repeat(16);
const proof = createHash('sha256').update(key).digest('hex');
const answer = {
    schema: 'aixlarity.feedback.v2', consent: true, id: 'a4'.repeat(16), source: 'real',
    surface: 'desktop', build: 'app-v0.14.0', domain: 'games', task: 'monitor', progress: 'partial',
    action: 'yes', blocker: 'status', outcome: 'stopped', satisfaction: '2',
    alternative: 'grok', otherSatisfaction: '4', choice: 'alternative',
};
const packet = { permission: 'private-90d-v1', proof, answer };

async function runtime(t, ...args) {
    const { mf, db } = await local(...args);
    t.after(() => mf.dispose());
    const call = async (body, route = 'responses', method = 'POST', headers = {}) => {
        const request = { method, headers: {
            'Content-Type': 'application/json', Origin: 'https://aixlarity.com', ...headers,
        } };
        if (body !== undefined) request.body = typeof body === 'string' ? body : JSON.stringify(body);
        const res = await mf.dispatchFetch('https://feedback.aixlarity.com/v1/' + route, request);
        assert.equal(res.headers.get('cache-control'), 'no-store');
        assert.equal(res.headers.get('access-control-allow-origin'), 'https://aixlarity.com');
        assert.equal(res.headers.get('set-cookie'), null);
        return res;
    };
    const count = (table = 'responses') => db.prepare('SELECT count(*) AS n FROM ' + table).first('n');
    return { db, call, count, mf };
}

test('no public read routes, only the official origin and strict JSON with fresh consent', async t => {
    const { call, count } = await runtime(t);
    const preflight = { 'Access-Control-Request-Method': 'POST' };
    for (const path of ['responses', 'withdrawals']) {
        assert.equal((await call(undefined, path, 'OPTIONS', preflight)).status, 204);
        assert.equal((await call(undefined, path, 'GET')).status, 405);
        for (const Origin of ['null', 'https://other.example', 'https://aixlarity.com.other.example']) {
            assert.equal((await call(packet, path, 'POST', { Origin })).status, 403);
        }
    }
    assert.equal((await call(packet, 'responses?extra=x')).status, 404);
    assert.equal((await call(packet, 'responses', 'POST', { 'Content-Type': 'text/plain' })).status, 415);
    for (const invalid of [
        null, [], ' ', '{}', 'a'.repeat(2100), '{ "permission":"wrong",' + JSON.stringify(packet).slice(1),
        { ...packet, permission: false }, { ...packet, key }, { ...packet, proof: 'bad' }, { ...packet, ip: 'unused' },
        ...[{ consent: false }, { source: 'demo' }, { source: 'simulation' }, { title: 'private' },
            { schema: 'aixlarity.feedback.v1' }, { surface: 'ide', build: 'source' }, { surface: 'ios' }, { progress: 0 }, { connection: 'linked' },
        ].map(change => ({ ...packet, answer: { ...answer, ...change } })),
    ]) assert.equal((await call(invalid)).status, 400);
    assert.equal(await count(), 0);
});

for (const surface of ['desktop', 'ios', 'android']) {
    test(`the latest ${surface} build can submit and withdraw without changing earlier responses`, async t => {
        const { call, count, db } = await runtime(t);
        const previous = surface === 'desktop'
            ? { ...answer, build: 'app-v0.25.0' }
            : { ...answer, surface, build: 'mobile-1.0.0-7', connection: 'linked' };
        assert.equal((await call({ ...packet, answer: previous })).status, 201);
        const build = surface === 'desktop' ? 'app-v0.26.0' : 'mobile-1.0.0-8';
        const next = { ...previous, id: 'a5'.repeat(16), build };
        const nextKey = 'ax1-' + '59'.repeat(16);
        const nextProof = createHash('sha256').update(nextKey).digest('hex');
        assert.equal((await call({ ...packet, answer: next, proof: nextProof })).status, 201);
        assert.equal(await count(), 2);
        assert.equal((await call({ key: nextKey }, 'withdrawals')).status, 204);
        assert.equal(await count(), 1);
        const remaining = await db.prepare('SELECT answer FROM current_responses').first('answer');
        assert.deepEqual(JSON.parse(remaining), previous);
    });
}

test('retries are idempotent, a receipt cannot overwrite answers, only the private key withdraws', async t => {
    const { call, count, db } = await runtime(t);
    const replies = await Promise.all([call(packet), call(packet)]);
    assert.deepEqual(replies.map(row => row.status).sort(), [200, 201]);
    const [first, second] = await Promise.all(replies.map(row => row.json()));
    assert.deepEqual(first, second);
    assert.deepEqual(Object.keys(first), ['expires']);
    assert.ok(Math.abs(first.expires - Date.now() / 1000 - 90 * 86400) < 30);
    assert.equal((await call({ ...packet, answer: { ...answer, alternative: 'muse' } })).status, 409);
    assert.equal((await call({ ...packet, proof: 'f'.repeat(64) })).status, 409);
    assert.equal(await count(), 1);
    const data = await db.prepare('SELECT * FROM current_responses').first();
    assert.deepEqual(Object.keys(data).sort(), ['answer', 'seq']);
    assert.deepEqual(JSON.parse(data.answer), answer);
    assert.equal((await db.prepare('SELECT total FROM daily').first('total')), 1);
    assert.equal((await call({ key: proof }, 'withdrawals')).status, 400);
    assert.equal((await call({ key: 'ax1-' + answer.id }, 'withdrawals')).status, 404);
    assert.equal((await call({ key, extra: true }, 'withdrawals')).status, 400);
    assert.equal(await count(), 1);
    assert.equal((await call({ key }, 'withdrawals')).status, 204);
    assert.equal((await call({ key }, 'withdrawals')).status, 404);
    assert.equal(await count(), 0);
    assert.equal((await call(packet)).status, 201);
    assert.ok((await db.prepare('SELECT seq FROM current_responses').first('seq')) > data.seq);
});

test('expired answers disappear from analysis before cleanup and are then purged', async t => {
    // Shorten only the initial wakeup in this local bundle. Exercise the
    // real alarm handler and database, never a public maintenance route.
    const { call, db, count } = await runtime(t, 60, true);
    assert.equal((await call(packet)).status, 201);
    await db.exec('UPDATE responses SET expires=unixepoch()');
    await db.exec('UPDATE daily SET day=day-1');
    assert.equal(await count('current_responses'), 0);
    assert.equal(await count(), 1);
    const end = Date.now() + 8000;
    while (await count() && Date.now() < end) await new Promise(resolve => setTimeout(resolve, 50));
    assert.equal(await count(), 0);
    assert.equal(await count('daily'), 0);
});

test('a full daily allowance and request bursts leave withdrawal available', async t => {
    const { call, db, count } = await runtime(t, 3);
    assert.equal((await call(packet)).status, 201);
    await db.exec('UPDATE daily SET total=1500');
    assert.equal((await call(packet)).status, 200);
    const other = { ...packet, proof: 'd'.repeat(64), answer: { ...answer, id: 'e'.repeat(32) } };
    assert.equal((await call(other)).status, 429);
    assert.equal((await call(packet)).status, 429);
    assert.equal((await call({ key }, 'withdrawals')).status, 204);
    assert.equal(await count(), 0);
});
