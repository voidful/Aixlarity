import test from 'node:test';
import assert from 'node:assert/strict';
import { database } from './database.ts';
import worker from '../src/index.ts';
import { now } from '../src/common.ts';
import type { Env } from '../src/common.ts';

const status = {
  sequence: 9,
  state: 'running',
  running: true,
  total: 14,
  integrated: 6,
  working: 4,
  waiting: 2,
  blocked: 1,
  needs: 1,
  workers: 4,
  spentUsd: 1.38,
  budgetUsd: 7,
};
function fixture(vars: Partial<Env> = {}) {
  const env: Env = { DB: database(), ALLOW_RECOVERY: 'true', ...vars };
  async function request(method: string, path: string, body?: unknown, token?: string) {
    const headers = new Headers({ 'Content-Type': 'application/json' });
    if (token) headers.set('Authorization', 'Bearer ' + token);
    const response = await worker.fetch(
      new Request('https://relay.test/v1/' + path, { method, headers, body: JSON.stringify(body) }),
      env,
    );
    assert.equal(response.headers.get('Cache-Control'), 'no-store');
    const result = await response.json<Record<string, any>>();
    return { status: response.status, result };
  }
  async function call(method: string, path: string, body?: unknown, token?: string, expected = 200) {
    const { status, result } = await request(method, path, body, token);
    assert.equal(status, expected, path + ' ' + (result.error ?? ''));
    return result;
  }
  const post = (path: string, body: unknown, token?: string, expected?: number) =>
    call('POST', path, body, token, expected);
  const get = (token: string, expected?: number) => call('GET', 'me', undefined, token, expected);
  const register = () => post('auth/register', {});
  async function linked(allowResume = false) {
    const user = await register();
    const { code } = await post('pair', {}, user.token);
    const args = { code, label: '工作站 A', allowResume };
    const device = await post('bridge/link', args);
    const path = 'devices/' + device.id + '/command';
    return { user, device, path, args };
  }
  async function paid(allowResume = false) {
    const pair = await linked(allowResume);
    await env.DB.prepare("INSERT INTO subscriptions VALUES ('paid',?,'google','test','test',?,1,'active',?,?,0)")
      .bind(pair.user.account.id, now() + 86400, now(), now() + 3600)
      .run();
    return pair;
  }
  return { request, call, get, post, register, linked, paid, env, db: env.DB };
}

test('secrets stay out of storage, existing sessions end on account deletion', async () => {
  const { register, db, call, post, get } = fixture();
  assert.deepEqual(await call('GET', 'config'), { recovery: true, email: false, billing: false });
  const a = await register(),
    b = await register();
  assert.equal(a.account.pro, false);
  assert.equal(a.account.email, null);
  assert.equal(a.recovery.length, 43);
  const stored = await db.prepare('SELECT * FROM accounts JOIN sessions ON accounts.id=sessions.owner').all();
  assert.ok(!JSON.stringify(stored).includes(a.recovery) && !JSON.stringify(stored).includes(a.token));
  const other = await post('auth/recover', { recovery: a.recovery });
  assert.notEqual(other.token, a.token);
  assert.equal(other.account.id, a.account.id);
  await post('auth/start', { email: 'a@example.test' }, undefined, 503);
  await post('logout', {}, other.token);
  await get(other.token, 401);
  await call('DELETE', 'account', { recovery: b.recovery }, a.token, 400);
  await get(b.token);
  await post('delete', { recovery: a.recovery });
  await get(a.token, 401);
  await post('auth/recover', { recovery: a.recovery }, undefined, 400);
  await get(b.token);
});

test('single-use pairing, token separation, account isolation and revocation', async () => {
  const { get, post, call, linked, register } = fixture();
  const { user, device, path, args } = await linked();
  assert.equal(device.owner, '#' + user.account.id);
  assert.equal((await get(user.token)).devices[0].online, false);
  await post('bridge/link', args, undefined, 400);
  await post('pair', {}, user.token, 409);
  await get(device.token, 401);
  await post('bridge/sync', { status }, user.token, 401);
  const b = await register();
  assert.equal((await get(b.token)).devices.length, 0);
  await post(path, { action: 'pause', sequence: 9 }, b.token, 404);
  await call('DELETE', 'devices/' + device.id, undefined, b.token, 404);
  await post('bridge/sync', { status }, device.token);
  await call('DELETE', 'devices/' + device.id, undefined, user.token);
  await post('bridge/sync', { status }, device.token, 401);
});

test('free accounts get one summary, never the raw snapshots, budget, dispatch, requests or controls', async () => {
  const { post, linked, get, db } = fixture();
  const { user, device, path } = await linked(true);
  const full = { ...status, dispatch: { workers: 2 } };
  const sync = await post('bridge/sync', { status: full }, device.token);
  assert.deepEqual(sync, { pro: false, command: null });
  const report = (await get(user.token)).devices[0];
  assert.deepEqual(report, {
    id: device.id, label: '工作站 A', online: true, lastSeen: report.lastSeen, allowResume: false,
    included: true, progress: { total: 14, integrated: 6 }, status: null, command: null,
  });
  assert.equal(typeof report.lastSeen, 'number');
  const stored = await db.prepare('SELECT snapshot FROM devices WHERE id=?').bind(device.id).first<string>('snapshot');
  assert.deepEqual(JSON.parse(stored!), report.progress);
  for (const action of ['pause', 'resume', 'drain']) {
    assert.deepEqual(await post(path, { action, sequence: 9 }, user.token, 403), { error: 'pro_required' });
  }
  assert.equal(await db.prepare('SELECT COUNT(*) FROM devices WHERE command_id IS NOT NULL').first('COUNT(*)'), 0);
});

test('expiry hides previous paid data, invalidates queued actions and keeps extra links removable', async () => {
  const { post, paid, get, db, call } = fixture();
  const { user, device, path } = await paid(true);
  const { code } = await post('pair', {}, user.token);
  const second = await post('bridge/link', { code, label: 'Other', allowResume: false });
  await db.prepare('UPDATE devices SET linked=linked-1 WHERE id=?').bind(device.id).run();
  const sync = () => post('bridge/sync', { status }, device.token);
  await sync();
  await post('bridge/sync', { status: { ...status, integrated: 3 } }, second.token);
  await post(path, { action: 'pause', sequence: 9 }, user.token);
  await db.prepare('UPDATE subscriptions SET expires=unixepoch()').run();
  const rows = (await get(user.token)).devices;
  assert.equal(rows.length, 2);
  assert.equal(rows[0].id, device.id);
  assert.deepEqual(rows[0].progress, { total: 14, integrated: 6 });
  assert.equal(rows[0].status, null);
  assert.equal(rows[0].command, null);
  assert.equal(rows[0].allowResume, false);
  assert.deepEqual(rows[1], { id: second.id, label: 'Other', included: false,
    online: false, lastSeen: null, status: null, progress: null, command: null, allowResume: false });
  assert.deepEqual(await sync(), { pro: false, command: null });
  await db.prepare('UPDATE subscriptions SET expires=unixepoch()+3600').run();
  const restored = (await get(user.token)).devices[0];
  assert.equal(restored.status, null, 'a stored summary is not a control snapshot');
  assert.equal(restored.command.result, 'denied');
  await post(path, { action: 'pause', sequence: 9 }, user.token, 409);
  assert.deepEqual(await sync(), { pro: true, command: null });
  assert.deepEqual((await get(user.token)).devices[0].status, status);
  await db.prepare('UPDATE subscriptions SET active=0').run();
  await call('DELETE', 'devices/' + device.id, undefined, user.token);
  assert.deepEqual((await get(user.token)).devices[0].progress, { total: 14, integrated: 3 });
  await call('DELETE', 'devices/' + second.id, undefined, user.token);
  assert.deepEqual((await get(user.token)).devices, []);
});

test('dispatch can be absent, sparse or complete, and each snapshot replaces the last', async () => {
  const { post, paid, get, register } = fixture();
  const { user, device } = await paid();
  const other = await register();
  const dispatch = {
    ready: 1, prerequisite: 1, check_dependency: 1, held: 1, draining: 1, planning: 1,
    workers: 1, provider_capacity: 1, cooldown: 1, quota: 1, budget: 1, overlap: 1,
  };
  for (const snapshot of [
    status,
    { ...status, sequence: 10, dispatch: {} },
    { ...status, sequence: 11, dispatch: { ready: 2, cooldown: 0 } },
    { ...status, sequence: 12, total: 18, dispatch },
    { ...status, sequence: 13 },
  ]) {
    await post('bridge/sync', { status: snapshot }, device.token);
    assert.deepEqual((await get(user.token)).devices[0].status, snapshot);
    assert.deepEqual((await get(other.token)).devices, []);
  }
});

test('invalid dispatch counts or private fields cannot update a snapshot or acknowledge a command', async () => {
  const { post, paid, get, db } = fixture();
  const { user, device, path } = await paid();
  const snapshot = { ...status, dispatch: { ready: 1, workers: 7 } };
  await post('bridge/sync', { status: snapshot }, device.token);
  await post(path, { action: 'pause', sequence: status.sequence }, user.token);
  const { command } = await post('bridge/sync', { status: snapshot }, device.token);
  const ack = { id: command.id, result: 'applied' };
  for (const dispatch of [
    null, false, 'private', 1, [], [1],
    { prompt: 'private prompt' }, { 'private-ticket': 0 }, { ['__proto__']: 1 },
    { provider_capacity: { provider: 'private provider' } }, { overlap: ['private/path'] },
    { ready: null }, { ready: true }, { ready: '1' }, { ready: -1 }, { ready: 0.5 },
    { ready: 9 }, { held: 5, quota: 4 }, { ready: Number.MAX_SAFE_INTEGER + 1 },
  ]) {
    const invalid = { ...status, sequence: 10, dispatch };
    const res = await post('bridge/sync', { status: invalid, ack }, device.token, 400);
    assert.deepEqual(res, { error: 'invalid_request' });
  }
  await post('bridge/sync', { status: { ...snapshot, prompt: 'private' }, ack }, device.token, 400);
  const stored = await db.prepare('SELECT snapshot FROM devices WHERE id=?').bind(device.id).first('snapshot');
  assert.equal(stored, JSON.stringify(snapshot));
  const current = (await get(user.token)).devices[0];
  assert.deepEqual(current.status, snapshot);
  assert.equal(current.command.result, 'pending');
  assert.deepEqual((await post('bridge/sync', { status: snapshot }, device.token)).command, command);
});

test('pending actions are immutable, bound to the displayed version and acknowledged once', async () => {
  const { post, paid, get } = fixture();
  const { user, device, path } = await paid(true);
  const sync = (s: unknown, ack?: unknown) => post('bridge/sync', { status: s, ack }, device.token);
  await post(path, { action: 'pause', sequence: 9 }, user.token, 409);
  await sync(status);
  await post(path, { action: 'pause', sequence: 8 }, user.token, 409);
  await post(path, { action: 'accept', sequence: 9 }, user.token, 400);
  await post(path, { action: 'pause', sequence: 9 }, user.token);
  await post(path, { action: 'pause', sequence: 9 }, user.token, 409);
  const { command } = await sync(status);
  assert.equal(command.action, 'pause');
  const staleAck = { id: crypto.randomUUID(), result: 'applied' };
  assert.deepEqual((await sync(status, staleAck)).command, command);
  const paused = { ...status, sequence: 10, running: false, state: 'paused' };
  assert.equal((await sync(paused, { id: command.id, result: 'applied' })).command, null);
  await sync(paused, { id: command.id, result: 'denied' });
  const d = (await get(user.token)).devices[0];
  assert.equal(d.command.result, 'applied');
  assert.deepEqual(d.status, paused);
  await post(path, { action: 'resume', sequence: 10 }, user.token);
  await post('bridge/sync', { status }, device.token, 401);
});

test('rejects arbitrary upload fields and stale, expired or offline commands', async () => {
  const { post, paid, get, db } = fixture();
  const { user, device, path } = await paid();
  const pause = (sequence: number, expect = 200) =>
    post(path, { action: 'pause', sequence }, user.token, expect);
  for (const change of [
    { prompt: 'secret' },
    { state: 'private' },
    { total: -1 },
    { total: 0 },
    { running: 'yes' },
    { spentUsd: 'one' },
  ]) {
    await post('bridge/sync', { status: { ...status, ...change } }, device.token, 400);
  }
  await post('bridge/sync', { status }, device.token);
  await pause(9);
  const next = { ...status, sequence: 10 };
  assert.equal((await post('bridge/sync', { status: next }, device.token)).command, null);
  assert.equal((await get(user.token)).devices[0].command.result, 'stale');
  await pause(10);
  await db.prepare('UPDATE devices SET deadline=unixepoch()-1').run();
  assert.equal((await post('bridge/sync', { status: next }, device.token)).command, null);
  assert.equal((await get(user.token)).devices[0].command.result, 'expired');
  await db.prepare('UPDATE devices SET last_seen=unixepoch()-36').run();
  assert.equal((await get(user.token)).devices[0].online, false);
  assert.equal((await pause(10, 409)).error, 'offline');
});

test('server requires both a current entitlement and local permission to resume', async () => {
  const { post, linked, db, get, call } = fixture();
  const { user, device, path } = await linked();
  const send = () =>
    post('bridge/sync', { status: { ...status, state: 'paused', running: false } }, device.token);
  await post('billing/verify', { pro: true }, user.token, 503);
  await send();
  const cmd = { action: 'resume', sequence: 9 };
  await post(path, cmd, user.token, 403);
  await db
    .prepare("INSERT INTO subscriptions VALUES ('test',?,'apple','test','test',?,1,'active',?,?,0)")
    .bind(user.account.id, now() + 86400, now(), now() + 3600)
    .run();
  await post(path, cmd, user.token, 409);
  await send();
  await post(path, cmd, user.token, 409);
  await db.prepare('UPDATE devices SET allow_resume=1').run();
  await post(path, cmd, user.token);
  assert.equal((await send()).command.action, 'resume');
  await db.prepare('UPDATE subscriptions SET checked=unixepoch()-43201').run();
  assert.equal((await get(user.token)).account.pro, false);
  assert.equal((await send()).pro, false);
  await call('DELETE', 'account', { recovery: user.recovery }, user.token);
  await post('bridge/sync', { status }, device.token, 401);
  assert.equal(await db.prepare('SELECT COUNT(*) AS n FROM subscriptions').first('n'), 0);
});

test('removing review access takes effect on account, pairing and bridge sync immediately', async () => {
  const { env, post, linked, db, get } = fixture({ ENABLE_APPLE_BILLING: 'true' });
  const { user, device, path } = await linked();
  const send = () => post('bridge/sync', { status }, device.token);
  await db
    .prepare("INSERT INTO subscriptions VALUES ('apple:test:fake',?,'apple','test','test',?,1,'active',?,?,0)")
    .bind(user.account.id, now() + 86400, now(), now() + 3600)
    .run();
  env.ENABLE_GOOGLE_BILLING = 'true';
  env.GOOGLE_REVIEW_ACCOUNT_ID = user.account.id;
  assert.equal((await get(user.token)).account.pro, false);
  assert.equal((await send()).pro, false);
  env.APPLE_REVIEW_ACCOUNT_ID = user.account.id;
  assert.equal((await get(user.token)).account.pro, true);
  assert.equal((await send()).pro, true);
  const { code } = await post('pair', {}, user.token);
  delete env.APPLE_REVIEW_ACCOUNT_ID;
  assert.equal((await get(user.token)).account.pro, false);
  assert.equal((await send()).pro, false);
  await post(path, { action: 'drain', sequence: status.sequence }, user.token, 403);
  await post('bridge/link', { code, label: 'Second', allowResume: false }, undefined, 409);
  env.APPLE_REVIEW_ACCOUNT_ID = user.account.id;
  env.ENABLE_APPLE_BILLING = 'false';
  assert.equal((await send()).pro, false);
});

test('replaced and expired codes fail, and only one concurrent redemption wins', async () => {
  const { request, post, register, db } = fixture();
  const user = await register();
  const make = async () => (await post('pair', {}, user.token)).code;
  const redeem = (code: string) => request('POST', 'bridge/link', { code, label: 'Demo', allowResume: false });
  const invalid = { status: 400, result: { error: 'invalid_code' } };
  const first = await make(),
    second = await make();
  assert.deepEqual(await redeem(first), invalid);
  await db.prepare('UPDATE pairs SET expires=unixepoch()').run();
  assert.deepEqual(await redeem(second), invalid);
  const last = await make();
  // Either request can reach the transaction first. Check both replies and the committed device.
  const replies = await Promise.all([redeem(last), redeem(last)]);
  const [winner, other] = replies.sort((a, b) => a.status - b.status);
  assert.equal(winner.status, 200);
  assert.deepEqual(other, invalid);
  const devices = await db.prepare('SELECT id FROM devices WHERE owner=?').bind(user.account.id).all();
  assert.deepEqual(devices.results.map((row) => row.id), [winner.result.id]);
  assert.deepEqual(await redeem(last), invalid);
  await db.prepare('UPDATE devices SET linked=unixepoch()-301').run();
  await worker.scheduled({} as ScheduledController, { DB: db });
  assert.equal(await db.prepare('SELECT COUNT(*) AS n FROM devices').first('n'), 0);
});

test('email sign-in is opt-in and OTPs are bounded and single use', async () => {
  const sent: string[] = [];
  const { post, db } = fixture({
    OTP_SECRET: 'x'.repeat(32),
    EMAIL_FROM: 'sender@example.test',
    EMAIL: { send: async (v) => sent.push(v.text.match(/\d{6}/)![0]) },
  });
  const email = 'person@example.test';
  await post('auth/start', { email });
  await post('auth/start', { email }, undefined, 429);
  const enter = (code: string, expected: number) => post('auth/verify', { email, code }, undefined, expected);
  for (let n = 0; n < 5; n++) await enter(sent[0] === '123456' ? '111111' : '123456', 400);
  await enter(sent[0], 400);
  await db.prepare('DELETE FROM attempts').run();
  await post('auth/start', { email });
  const user = await enter(sent[1], 200);
  assert.equal(user.account.email, email);
  await enter(sent[1], 400);
});

test('rejects cross-origin posts, oversized payloads and credential-bearing queries', async () => {
  const { env, post } = fixture();
  await post('auth/register', { text: 'a'.repeat(8200) }, undefined, 413);
  await post('auth/register?token=unsafe', {}, undefined, 400);
  const res = await worker.fetch(
    new Request('https://relay.test/v1/auth/register', {
      method: 'POST',
      headers: { origin: 'https://unrelated.test' },
    }),
    env,
  );
  assert.equal(res.status, 403);
});

test('link checkers can verify public mobile pages without reading or changing an account', async () => {
  const { env } = fixture();
  const head = (path: string, headers?: HeadersInit) =>
    worker.fetch(new Request('https://relay.test' + path, { method: 'HEAD', headers }), env);
  for (const path of ['/', '/privacy', '/terms', '/delete', '/unlink', '/health']) {
    const get = await worker.fetch(new Request('https://relay.test' + path), env);
    const result = await head(path);
    assert.equal(result.status, 200, path);
    assert.equal(result.body, null);
    for (const field of ['content-type', 'cache-control', 'referrer-policy']) {
      assert.equal(result.headers.get(field), get.headers.get(field), path + ' ' + field);
    }
    if (path !== '/health') {
      assert.match(result.headers.get('content-security-policy')!, /frame-ancestors 'none'/);
    }
  }
  assert.equal((await head('/unknown')).status, 404);
  assert.equal((await head('/delete?token=example')).status, 400);
  assert.equal((await head('/privacy', { origin: 'https://unrelated.test' })).status, 403);
  for (const path of ['/v1/config', '/v1/me', '/v1/delete', '/v1/account', '/v1/billing/verify']) {
    assert.equal((await head(path)).status, 404, path);
  }
});

test('public mobile pages offer support and keep credentials out of public reports', async () => {
  const { env } = fixture();
  for (const path of ['/', '/privacy', '/terms', '/delete', '/unlink']) {
    const page = await worker.fetch(new Request('https://relay.test' + path), env);
    assert.equal(page.status, 200);
    assert.match(page.headers.get('content-security-policy')!, /frame-ancestors 'none'/);
    const html = await page.text();
    assert.match(html, /href="https:\/\/github.com\/voidful\/Aixlarity\/issues\/new"/);
    assert.match(html, /切勿提供復原碼、配對碼/);
    assert.match(html, /Never send recovery codes/);
    assert.match(html, /For privacy questions/);
    assert.ok(html.includes('href="mailto:support@eric-lam.com"'));
    if (path === '/') assert.match(html, /Refresh in Overview/);
    if (path === '/delete' || path === '/privacy' || path === '/unlink') {
      assert.match(html, /7 days on the free plan/);
      assert.match(html, /最長一天到期/);
    }
    if (path === '/unlink') {
      assert.match(html, /select Unlink and confirm/);
      assert.doesNotMatch(html, /<form|<script|id="erase"/);
    }
    if (path === '/delete') {
      assert.ok(html.includes('href="/unlink"'));
      assert.match(html, /id="erase"/);
    }
  }
});

test('plan descriptions are bilingual and keep free features separate from example store pricing', async () => {
  const { env } = fixture();
  for (const path of ['/', '/terms']) {
    const html = await (await worker.fetch(new Request('https://relay.test' + path), env)).text();
    for (const phrase of [
      '免費版', 'No subscription is required', 'Aixlarity Pro', '五台電腦', 'five desktop links',
      '簡要進度', 'basic progress', '詳細狀態與遠端操作需要 Pro', 'Detailed status and remote controls require Pro',
      '最早連結的一台電腦', 'first linked computer', '要求「暫停」', 'Choose Pause',
      '做完手邊工作再停', 'Finish current work', '自動續訂參考價', 'Example auto-renewal prices',
      'NT$150', 'NT$1,290', 'US$4.99', 'US$39.99', '查看商店價格', 'See store prices',
      '以 App Store 或 Google Play 顯示為準', 'Availability, local prices and currency',
      '不含 AI 方案或模型額度', 'AI plans and model usage are separate',
    ]) assert.ok(html.includes(phrase), path + ' ' + phrase);
    for (const line of html.split('\n').filter(line => /<strong>(?:免費版|Free)<\/strong>/.test(line))) {
      assert.doesNotMatch(line, /預算|暫停|budget|pause/i);
    }
    assert.doesNotMatch(html, /If subscriptions become available|extra controls are available in the offline demo only/);
    if (path === '/') {
      assert.ok(html.includes('href="/terms#renewal"'));
      assert.match(html, /--allow-resume/);
    } else {
      assert.ok(html.includes('id="renewal"'));
      assert.ok(html.includes('href="https://www.apple.com/legal/internet-services/itunes/dev/stdeula/"'));
      assert.match(html, /按月或按年自動續訂/);
      assert.match(html, /renew automatically each month or year/);
      assert.match(html, /回復購買項目/);
      assert.match(html, /Restore purchases/);
    }
  }
});

test('before account deletion, describe purchase data, loss of access and separate store cancellation', async () => {
  const { env } = fixture();
  for (const path of ['/terms', '/privacy', '/delete']) {
    const html = await (await worker.fetch(new Request('https://relay.test' + path), env)).text();
    for (const phrase of [
      '刪除帳號不會取消自動續訂', 'Deleting your account does not cancel automatic renewal',
      '不會移轉至新帳號', 'do not transfer to a new account',
      'href="https://apps.apple.com/account/subscriptions"',
      'href="https://play.google.com/store/account/subscriptions"',
    ]) assert.ok(html.includes(phrase), path + ' ' + phrase);
    if (path === '/delete') assert.ok(html.indexOf('刪除帳號不會取消自動續訂') < html.indexOf('id="erase"'));
    if (path === '/privacy' || path === '/delete') {
      assert.match(html, /加密的購買識別碼/);
      assert.match(html, /encrypted purchase reference/);
      assert.match(html, /Stores retain their own transaction records/);
    }
    if (path === '/privacy') {
      assert.match(html, /Google Play 購買權杖/);
      assert.match(html, /Apple transaction ID or Google Play purchase token/);
      assert.match(html, /Aixlarity 不會取得信用卡號/);
      assert.match(html, /never receives your card number/);
    }
  }
});

// The ciphertext is intentionally opaque here. Mobile and desktop have
// separate known-answer tests plus an end-to-end loopback exercise.
const tag = 'vkXLJgW_Nr695oSEGijw_Q';
const idle = { ...status, state: 'finished', running: false, working: 0, integrated: 14, waiting: 0, blocked: 0, needs: 0 };
const sealed = () => ({
  nonce: 'EBESExQVFhcYGRob', box: 'xcagM-v3PAmvcbVcYS0boZ0Wb1aOa6l5n4dMK5vOfb_f0A',
  sequence: idle.sequence, expiresAt: now() + 30,
});
test('existing relays and store builds do not opt in to project requests', async () => {
  const { paid, post, call }=fixture();
  const { user, device }=await paid();
  assert.equal((await call('GET','config?store=apple')).projectRequests,undefined);
  const { code }=await post('pair',{},user.token);
  await post('bridge/link',{code,goalTag:tag,label:'test', allowResume:false},undefined,503);
  await post('devices/'+device.id+'/goals',sealed(),user.token,503);
});

async function projectLink() {
  const f = fixture({ ENABLE_PROJECT_REQUESTS:'true' });
  const { user, device: old } = await f.paid();
  const { code } = await f.post('pair', {}, user.token);
  const device = await f.post('bridge/link', { code, label: '筆電', allowResume: false, goalTag: tag });
  const path = 'devices/' + device.id + '/goals';
  const sync = (params: object = {}) => f.post('bridge/sync', { status: idle, canReceive: true, ...params }, device.token);
  const deviceView = async () => (await f.get(user.token)).devices.find((d: any) => d.id === device.id);
  const stored = () => f.db.prepare('SELECT goal_box FROM devices WHERE id=?').bind(device.id).first('goal_box');
  return { ...f, device, old, user, path, sync, deviceView, stored };
}

test('new requests need the owner, Pro, a distinct project pairing and a current idle heartbeat', async () => {
  const { post, register, user, device, db, old, sync, path, deviceView } = await projectLink();
  const other = await register();
  const message = sealed();
  await post(path, message, other.token, 403);
  await post(path, message, device.token, 401);
  const { code } = await post('pair', {}, other.token);
  await post('bridge/link', { code, goalTag: tag, label: 'test', allowResume: false }, undefined, 409);
  await db.prepare("INSERT INTO subscriptions VALUES ('other',?,'google','test','test',?,1,'active',?,?,0)")
    .bind(other.account.id, now() + 3600, now(), now() + 1800).run();
  await post(path, message, other.token, 409);
  await post(path, message, user.token, 409);
  await post('bridge/sync', { status: idle, canReceive: true }, old.token);
  await post('devices/' + old.id + '/goals', message, user.token, 409);
  await sync({ status });
  assert.equal((await deviceView()).inbox.ready, false);
  await post(path, message, user.token, 409);
  await sync();
  assert.deepEqual((await deviceView()).inbox, { tag, nonce: null, result: null, ready: true });
  await post(path, { ...message, sequence: 1 }, user.token, 409);
  await db.prepare('UPDATE devices SET last_seen=unixepoch()-40').run();
  await post(path, message, user.token, 409);
});

test('only one sealed request crosses the relay and only its receipt clears it', async () => {
  const { user, request, path, sync, deviceView, get, stored, post } = await projectLink();
  const message = sealed();
  await sync();
  const pair = await Promise.all([request('POST', path, message, user.token), request('POST', path, message, user.token)]);
  assert.deepEqual(pair.map(p => p.status).sort(), [200, 409]);
  assert.equal(await stored(), message.box);
  assert.deepEqual((await deviceView()).inbox, { tag, nonce: message.nonce, result: 'pending', ready: true });
  assert.equal(JSON.stringify(await get(user.token)).includes(message.box), false);
  assert.deepEqual((await sync()).goal, message);
  assert.deepEqual((await sync({ goalAck: { nonce: 'a'.repeat(16), result: 'applied' } })).goal, message);
  await post(path, { ...message, nonce: 'x'.repeat(16) }, user.token, 409);
  assert.deepEqual(await sync({
    status: { ...status, sequence: idle.sequence + 1 }, canReceive: false,
    goalAck: { nonce: message.nonce, result: 'applied' },
  }), { pro: true, command: null });
  assert.equal(await stored(), null);
  assert.equal((await deviceView()).inbox.result, 'applied');
  assert.equal((await deviceView()).inbox.ready, false);
});

test('project requests cannot add paths, approvals, keys, a budget, or an unbounded lifetime', async () => {
  const { post, user, path, sync, stored } = await projectLink();
  await sync();
  const message = sealed();
  for (const extra of [{ text: 'private text' }, { action: 'accept' }, { workers: 100 }, { key: 'private' },
    { project: '..' }, { budget: 5 }, { box: 'not a box' }, { box: 'A'.repeat(5484) }, { nonce: 'short' }]) {
    await post(path, { ...message, ...extra }, user.token, 400);
  }
  for (const expiresAt of [now(), now() + 100]) {
    await post(path, { ...message, expiresAt }, user.token, 409);
  }
  assert.equal(await stored(), null);
  await post(path, { ...message, box: 'A'.repeat(5483) }, user.token);
  assert.equal((await sync()).goal.box.length, 5483);
});

test('an expired, superseded or downgraded request never reaches the computer', async () => {
  for (const reason of ['expired', 'denied', 'stale']) {
    const { post, user, path, sync, stored, deviceView, db } = await projectLink();
    await sync();
    const message = sealed();
    await post(path, message, user.token);
    if (reason === 'expired') await db.prepare('UPDATE devices SET goal_deadline=unixepoch()').run();
    if (reason === 'denied') await db.prepare('UPDATE subscriptions SET active=0').run();
    const view = await deviceView();
    if (reason === 'denied') assert.equal(view.inbox, undefined);
    if (reason === 'expired') assert.equal(view.inbox.result, 'expired');
    assert.equal((await sync(reason === 'stale' ? { canReceive: false } : {})).goal, undefined);
    assert.equal(await stored(), null);
    if (reason === 'denied') await db.prepare('UPDATE subscriptions SET active=1').run();
    assert.equal((await deviceView()).inbox.result, reason);
    await post(path, message, user.token, 409);
  }
});

test('removing the account or pairing deletes the inbox and invalidates desktop access', async () => {
  for (const account of [false, true]) {
    const { call, user, path, post, sync, stored, device } = await projectLink();
    await sync();
    await post(path, sealed(), user.token);
    if (account) await call('DELETE', 'account', { recovery: user.recovery }, user.token);
    else await call('DELETE', 'devices/' + device.id, undefined, user.token);
    assert.equal(await stored(), null);
    await post('bridge/sync', { status: idle }, device.token, 401);
  }
});
