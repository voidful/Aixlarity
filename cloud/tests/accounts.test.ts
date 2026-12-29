import { strict as assert } from 'node:assert';
import test from 'node:test';
import worker from '../src/index.ts';
import { database } from './database.ts';
import type { Env } from '../src/common.ts';

// One shared database. Each synthetic account attempts to address the
// next account's session before using its own. This measures correctness
// at the stated cohort size, not throughput or real user satisfaction.
test('500 simulated owners cannot see or control each other’s work', async () => {
  const env: Env = { DB: database(), ALLOW_RECOVERY: 'true' };
  async function call(i: number, path: string, token?: string, body?: unknown, code = 200) {
    const r = await worker.fetch(
      new Request('https://test.invalid/v1/' + path, {
        method: body === undefined ? 'GET' : 'POST',
        headers: {
          'content-type': 'application/json',
          'cf-connecting-ip': '2001:db8::' + i,
          ...(token ? { authorization: 'Bearer ' + token } : {}),
        },
        body: JSON.stringify(body),
      }),
      env,
    );
    assert.equal(r.status, code);
    return r.json<Record<string, any>>();
  }
  const count = 500;
  const users = [];
  const states = [
    'running',
    'running',
    'running',
    'running',
    'needs_you',
    'finishing',
    'paused',
    'stopped',
    'interrupted',
    'finished',
  ];
  for (let i = 0; i < count; i++) {
    const { token, account } = await call(i, 'auth/register', undefined, {});
    const { code } = await call(i, 'pair', token, {});
    const bridge = await call(i, 'bridge/link', undefined, {
      code,
      label: 'Device ' + i,
      allowResume: i % 2 === 0,
    });
    assert.equal(bridge.owner, '#' + account.id);
    const state = states[i % 10];
    const status = {
      sequence: i,
      state,
      running: i % 10 < 6,
      total: 500,
      integrated: i,
      working: 1,
      waiting: 0,
      blocked: 0,
      needs: i % 4,
      workers: (i % 100) + 1,
      spentUsd: i / 10,
      budgetUsd: i % 2 ? 50 : null,
    };
    await call(i, 'bridge/sync', bridge.token, { status });
    users.push({ token, account, bridge, status });
  }
  assert.equal(new Set(users.map((u) => u.account.id)).size, count);
  const results: Record<string, number> = {};
  for (const [i, u] of users.entries()) {
    const next = users[(i + 1) % count];
    const get = async () => (await call(i, 'me', u.token)).devices;
    const own = await get();
    assert.equal(own.length, 1);
    assert.equal(own[0].id, u.bridge.id);
    assert.deepEqual(own[0].progress, { integrated: i, total: 500 });
    assert.equal(own[0].status, null);
    const cmd = { action: 'pause', sequence: i };
    const target = (id: string) => 'devices/' + id + '/command';
    await call(i, target(next.bridge.id), u.token, { ...cmd, sequence: next.status.sequence }, 404);
    await call(i, target(u.bridge.id), u.token, cmd, 403);
    // Grant a test entitlement in this isolated SQLite database only.
    await env.DB.prepare(`INSERT INTO subscriptions VALUES (?,?,'google','test','test',
      unixepoch()+3600,1,'active',unixepoch(),unixepoch()+300,0)`)
      .bind('sub-' + i, u.account.id)
      .run();
    await call(i, 'bridge/sync', u.bridge.token, { status: u.status });
    assert.deepEqual((await get())[0].status, u.status);
    await call(i, target(next.bridge.id), u.token, { ...cmd, sequence: next.status.sequence }, 404);
    await call(i, target(u.bridge.id), u.token, cmd, u.status.running ? 200 : 409);
    const { command } = await call(i, 'bridge/sync', u.bridge.token, { status: u.status });
    if (u.status.running) {
      assert.equal(command.sequence, i);
      const result = ['applied', 'denied', 'stale', 'failed'][i % 4];
      const ack = { id: command.id, result };
      await call(i, 'bridge/sync', u.bridge.token, { status: u.status, ack });
      assert.equal((await get())[0].command.result, result);
      results[result] = (results[result] ?? 0) + 1;
    } else {
      assert.equal(command, null);
    }
  }
  assert.equal(
    Object.values(results).reduce((a, b) => a + b, 0),
    300,
  );
  assert.equal(Object.keys(results).length, 4);
});
