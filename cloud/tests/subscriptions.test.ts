import assert from 'node:assert/strict';
import { generateKeyPairSync } from 'node:crypto';
import { test, type TestContext } from 'node:test';
import { BillingError } from '../src/billing.ts';
import { account, Fault, memberColumns, now, randomToken } from '../src/common.ts';
import type { Env, Member } from '../src/common.ts';
import { billingReady, renew, verify } from '../src/subscriptions.ts';
import { database } from './database.ts';

const first: Member = {
  id: '4fea9929-ecee-4be2-bc50-f80a4c74b5cd',
  email: 'a@example.invalid',
  expiresAt: null,
};
const second: Member = {
  id: 'e58b9253-5c95-430a-a8ea-26859b4bcd9c',
  email: 'b@example.invalid',
  expiresAt: null,
};
const ec = generateKeyPairSync('ec', { namedCurve: 'prime256v1' });
const rsa = generateKeyPairSync('rsa', { modulusLength: 2048 });
const productId = 'ai.aixlarity.mobile.pro.monthly';
const expiry = now() + 86400;
const body = (proof = 'private-purchase-token') => ({ store: 'google', productId, proof });
const mismatch = (err: unknown) => err instanceof BillingError && err.status === 403;
type Row = {
  purchase_key: string;
  sealed: string;
  owner: string;
  state: string;
  active: number;
  checked: number;
  expires: number;
  next_check: number;
  superseded: number;
};

async function setup(t: TestContext) {
  const DB = database();
  for (const member of [first, second]) {
    await DB.prepare('INSERT INTO accounts(id,email,created) VALUES (?,?,?)')
      .bind(member.id, member.email, now())
      .run();
  }
  const env: Env = {
    DB,
    ENABLE_BILLING: 'true',
    RECEIPT_KEY: randomToken(),
    APPLE_ISSUER_ID: first.id,
    APPLE_KEY_ID: 'LOCALTEST0',
    APPLE_PRIVATE_KEY: ec.privateKey.export({ format: 'pem', type: 'pkcs8' }).toString(),
    GOOGLE_PRIVATE_KEY: rsa.privateKey.export({ format: 'pem', type: 'pkcs8' }).toString(),
    GOOGLE_SERVICE_ACCOUNT_EMAIL: 'billing@example.invalid',
  };
  const rows = async () =>
    (await DB.prepare('SELECT * FROM subscriptions ORDER BY purchase_key').all<Row>()).results;
  const member = async () =>
    account(
      (await DB.prepare(`SELECT ${memberColumns} FROM accounts a WHERE id=?`)
        .bind(first.id)
        .first<Member>())!,
    );
  const due = () => DB.prepare('UPDATE subscriptions SET next_check=unixepoch()-1').run();
  const play = {
    owner: first.id,
    product: productId,
    http: 200,
    order: 'PROCESSED',
    linked: '',
    ack: false,
    ackStatus: 204,
    ackAfterGrant: false,
    queries: 0,
    expiry,
    wait: undefined as Promise<void> | undefined,
    entered: undefined as (() => void) | undefined,
  };
  // Mock the Play HTTP boundary only. Real JWT signing, encryption, token
  // derivation and SQL run for every initial verification and recheck.
  t.mock.method(globalThis, 'fetch', async (url: string) => {
    if (url === 'https://oauth2.googleapis.com/token') return Response.json({ access_token: 'local' });
    if (url.endsWith(':acknowledge')) {
      play.ackAfterGrant = (await member()).pro;
      return new Response(null, { status: play.ackStatus });
    }
    const token = decodeURIComponent(url.split('/').at(-1)!);
    if (url.includes('/orders/'))
      return Response.json({
        state: play.order,
        productId: play.product,
        orderId: token,
        purchaseToken: token,
        lineItems: [{ productId: play.product }],
      });
    assert.ok(url.includes('/purchases/subscriptionsv2/tokens/'));
    play.queries++;
    const data = { ...play };
    if (data.wait) {
      play.wait = undefined;
      data.entered!();
      await data.wait;
    }
    if (data.http !== 200) return new Response(null, { status: data.http });
    return Response.json({
      subscriptionState: 'SUBSCRIPTION_STATE_ACTIVE',
      startTime: new Date((now() - 86400) * 1000).toISOString(),
      acknowledgementState: data.ack ? 'ACKNOWLEDGEMENT_STATE_PENDING' : 'ACKNOWLEDGEMENT_STATE_ACKNOWLEDGED',
      externalAccountIdentifiers: { obfuscatedExternalAccountId: data.owner },
      linkedPurchaseToken: data.linked || undefined,
      lineItems: [
        {
          productId: data.product,
          expiryTime: new Date(data.expiry * 1000).toISOString(),
          latestSuccessfulOrderId: token,
        },
      ],
    });
  });
  return { env, DB, play, rows, due, member };
}

test('billing needs both store signing keys, a 32-byte encryption key and an explicit switch', async (t) => {
  const { env, play } = await setup(t);
  assert.ok(billingReady(env));
  assert.ok(billingReady({ ...env, RECEIPT_KEY: env.RECEIPT_KEY + '=' }));
  for (const key of Object.keys(env).filter((k) => k !== 'DB')) {
    assert.equal(billingReady({ ...env, [key]: undefined }), false, key);
  }
  for (const override of [
    { ENABLE_BILLING: 'false' },
    { RECEIPT_KEY: 'not-a-key' },
    { APPLE_ISSUER_ID: 'not-an-issuer' },
    { APPLE_KEY_ID: ' ' },
    { GOOGLE_SERVICE_ACCOUNT_EMAIL: 'invalid' },
    { APPLE_PRIVATE_KEY: env.GOOGLE_PRIVATE_KEY },
    { GOOGLE_PRIVATE_KEY: 'bad' },
  ]) {
    const bad = { ...env, ...override };
    assert.equal(billingReady(bad), false);
    await assert.rejects(verify(bad, first, body()), (e: unknown) => e instanceof Fault && e.status === 503);
    await renew(bad);
  }
  assert.equal(play.queries, 0);
});

test('verify rejects extra client fields and product substitution, persists before acknowledging and returns no proof', async (t) => {
  const { env, play, rows } = await setup(t);
  await assert.rejects(verify(env, first, { ...body(), expires: expiry }), Fault);
  await assert.rejects(
    verify(env, first, { ...body(), productId: productId.replace('monthly', 'yearly') }),
    Fault,
  );
  assert.deepEqual(await rows(), []);
  play.ack = true;
  const before = now();
  const result = await verify(env, first, body());
  assert.equal(play.ackAfterGrant, true);
  assert.deepEqual(result, { account: { ...first, expiresAt: expiry, pro: true } });
  const [saved] = await rows();
  assert.ok(saved.checked >= before && saved.checked <= now());
  assert.equal(saved.next_check, saved.checked + 21600);
  assert.ok(!JSON.stringify(saved).includes(body().proof));
  assert.match(saved.sealed, /^v1\.[A-Za-z0-9_-]{16}\.[A-Za-z0-9_-]+$/);
  await verify(env, first, body());
  const [again] = await rows();
  assert.notEqual(saved.sealed, again.sealed);
  assert.equal(saved.purchase_key, again.purchase_key);
});

test('a failed acknowledgement keeps the verified grant and retries on the next tick', async (t) => {
  const { env, play, rows, due } = await setup(t);
  play.ack = true;
  play.ackStatus = 503;
  await assert.rejects(verify(env, first, body()), BillingError);
  const [saved] = await rows();
  assert.equal(saved.active, 1);
  assert.ok(saved.next_check <= now() + 900);
  play.ackStatus = 204;
  await due();
  await renew(env);
  const [retried] = await rows();
  assert.equal(retried.next_check, retried.checked + 21600);
});

test('one owner per lineage, even for replacements that arrived before the original purchase', async (t) => {
  const { env, play, rows } = await setup(t);
  play.linked = 'old-token';
  await verify(env, first, body());
  const saved = await rows();
  assert.equal(saved.length, 2);
  assert.equal(saved.find((row) => row.superseded === 1)?.sealed, '');
  play.linked = '';
  await assert.rejects(verify(env, first, body('old-token')), mismatch);
  // Even a later response claiming a different account cannot transfer a key.
  play.owner = second.id;
  await assert.rejects(verify(env, second, body()), mismatch);
  await assert.rejects(verify(env, second, body('old-token')), mismatch);
  play.linked = body().proof;
  await assert.rejects(verify(env, second, body('third-token')), mismatch);
  assert.deepEqual(await rows(), saved);
});

test('a valid plan switch retires an earlier token and ignores its late recheck', async (t) => {
  const { env, play, rows, due } = await setup(t);
  await verify(env, first, body('old-token'));
  await due();
  let release!: () => void;
  const started = new Promise<void>((resolve) => {
    play.entered = resolve;
  });
  play.wait = new Promise<void>((resolve) => {
    release = resolve;
  });
  const old = renew(env);
  await started;
  play.linked = 'old-token';
  await verify(env, first, body('new-token'));
  release();
  await old;
  const all = await rows();
  assert.equal(all.filter((r) => r.active).length, 1);
  assert.equal(all.filter((r) => r.superseded).length, 1);
  assert.equal(all.find((r) => r.superseded)?.active, 0);
});

test('scheduled 400/403, expiry and refunds remove Pro. A 503 never extends the 12-hour freshness window', async (t) => {
  for (const fault of ['missing', 'mismatch', 'expired', 'refunded', 'unavailable']) {
    const { env, DB, play, rows, member, due } = await setup(t);
    await verify(env, first, body());
    const [before] = await rows();
    if (fault === 'missing') play.http = 404;
    if (fault === 'mismatch') play.owner = second.id;
    if (fault === 'expired') play.expiry = now() - 1;
    if (fault === 'refunded') play.order = 'REFUNDED';
    if (fault === 'unavailable') {
      play.http = 503;
      await DB.prepare('UPDATE subscriptions SET checked=checked-43201').run();
    }
    await due();
    await renew(env);
    assert.equal((await member()).pro, false, fault);
    const [after] = await rows();
    if (fault === 'unavailable') {
      assert.equal(after.checked, before.checked - 43201);
      assert.equal(after.expires, before.expires);
      assert.equal(after.sealed, before.sealed);
      assert.ok(after.next_check <= now() + 900);
    } else {
      assert.equal(after.active, 0, fault);
    }
  }
});

test('AES-GCM binds both account and purchase. Swapped ciphertext never reaches a store', async (t) => {
  for (const change of ['owner', 'purchase_key']) {
    const { env, DB, play, rows, due } = await setup(t);
    await verify(env, first, body());
    await DB.prepare('UPDATE subscriptions SET ' + change + '=?')
      .bind(change === 'owner' ? second.id : 'another')
      .run();
    await due();
    await renew(env);
    assert.equal(play.queries, 1);
    assert.equal((await rows())[0].active, 0);
  }
});

test('each tick leases at most five due rows, leaving fresh rows untouched', async (t) => {
  const { env, play, rows, due } = await setup(t);
  for (let n = 0; n < 7; n++) await verify(env, first, body('token-' + n));
  await renew(env);
  assert.equal(play.queries, 7);
  await due();
  await renew(env);
  assert.equal(play.queries, 12);
  await renew(env);
  await renew(env);
  assert.equal(play.queries, 14);
  assert.ok((await rows()).every((r) => r.active && r.next_check > now()));
});
