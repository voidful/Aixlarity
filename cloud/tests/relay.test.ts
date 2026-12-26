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
  async function call(method: string, path: string, body?: unknown, token?: string, expected = 200) {
    const headers = new Headers({ 'Content-Type': 'application/json' });
    if (token) headers.set('Authorization', 'Bearer ' + token);
    const response = await worker.fetch(
      new Request('https://relay.test/v1/' + path, { method, headers, body: JSON.stringify(body) }),
      env,
    );
    assert.equal(response.headers.get('Cache-Control'), 'no-store');
    const result = await response.json<Record<string, any>>();
    assert.equal(response.status, expected, path + ' ' + (result.error ?? ''));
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
  return { call, get, post, register, linked, env, db: env.DB };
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

test('dispatch can be absent, sparse or complete, and each snapshot replaces the last', async () => {
  const { post, linked, get, register } = fixture();
  const { user, device } = await linked();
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
  const { post, linked, get, db } = fixture();
  const { user, device, path } = await linked();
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
  const { post, linked, get } = fixture();
  const { user, device, path } = await linked(true);
  const sync = (s: unknown, ack?: unknown) => post('bridge/sync', { status: s, ack }, device.token);
  await post(path, { action: 'pause', sequence: 9 }, user.token, 409);
  await sync(status);
  await post(path, { action: 'pause', sequence: 8 }, user.token, 409);
  await post(path, { action: 'accept', sequence: 9 }, user.token, 400);
  await post(path, { action: 'drain', sequence: 9 }, user.token, 403);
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
  await post(path, { action: 'resume', sequence: 10 }, user.token, 403);
  await post('bridge/sync', { status }, device.token, 401);
});

test('rejects arbitrary upload fields and stale, expired or offline commands', async () => {
  const { post, linked, get, db } = fixture();
  const { user, device, path } = await linked();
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

test('replaced and expired codes fail, and only one concurrent redemption wins', async () => {
  const { post, register, db } = fixture();
  const user = await register();
  const make = async () => (await post('pair', {}, user.token)).code;
  const redeem = (code: string, expected = 400) =>
    post('bridge/link', { code, label: 'Demo', allowResume: false }, undefined, expected);
  const first = await make(),
    second = await make();
  await redeem(first);
  await db.prepare('UPDATE pairs SET expires=unixepoch()').run();
  await redeem(second);
  const last = await make();
  await Promise.all([redeem(last, 200), redeem(last)]);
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
