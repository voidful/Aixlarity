import assert from 'node:assert/strict';
import { generateKeyPairSync } from 'node:crypto';
import { test, type TestContext } from 'node:test';
import { BillingError } from '../src/billing.ts';
import { account, Fault, memberColumns, now, randomToken, reviewAccounts } from '../src/common.ts';
import type { Env, Member } from '../src/common.ts';
import worker from '../src/index.ts';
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
    ENABLE_APPLE_BILLING: 'true',
    ENABLE_GOOGLE_BILLING: 'true',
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
        .bind(...reviewAccounts(env), first.id)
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
    test: false,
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
      testPurchase: data.test ? {} : undefined,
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

test('each store needs its own switch and signing key, plus the shared encryption key', async (t) => {
  const { env, play } = await setup(t);
  for (const store of ['apple', 'google'] as const) {
    const other = store === 'apple' ? 'google' : 'apple';
    assert.ok(billingReady(env, store));
    assert.ok(billingReady({ ...env, RECEIPT_KEY: env.RECEIPT_KEY + '=' }, store));
    const overrides = store === 'apple'
      ? [
          { ENABLE_APPLE_BILLING: 'false' },
          { APPLE_ISSUER_ID: 'not-an-issuer' },
          { APPLE_KEY_ID: ' ' },
          { APPLE_PRIVATE_KEY: env.GOOGLE_PRIVATE_KEY },
        ]
      : [
          { ENABLE_GOOGLE_BILLING: 'TRUE' },
          { GOOGLE_SERVICE_ACCOUNT_EMAIL: 'invalid' },
          { GOOGLE_PRIVATE_KEY: 'bad' },
          { GOOGLE_PRIVATE_KEY: env.APPLE_PRIVATE_KEY },
        ];
    for (const override of overrides) {
      const bad = { ...env, ...override };
      assert.equal(billingReady(bad, store), false);
      assert.equal(billingReady(bad, other), true);
      await assert.rejects(
        verify(bad, first, { ...body('101'), store }),
        (e: unknown) => e instanceof Fault && e.status === 503,
      );
    }
    for (const key of Object.keys(env).filter((k) => k !== 'DB')) {
      assert.equal(billingReady({ ...env, [key]: undefined }, store), key.includes(other.toUpperCase()), key);
    }
    assert.equal(billingReady({ ...env, RECEIPT_KEY: 'not-a-key' }, store), false);
  }
  assert.equal(play.queries, 0);
});

test('only store-aware clients can see a paywall and only for their own configured platform', async (t) => {
  const { env } = await setup(t);
  const fetch = (path: string, method = 'GET') =>
    worker.fetch(new Request('https://relay.test/v1/' + path, { method }), env);
  const config = async (query: string, billing: boolean) => {
    const reply = await fetch('config' + query);
    assert.equal(reply.status, 200);
    assert.equal(reply.headers.get('Cache-Control'), 'no-store');
    assert.deepEqual(await reply.json(), { recovery: true, email: false, billing });
  };
  env.ALLOW_RECOVERY = 'true';
  Object.assign(env, { ENABLE_BILLING: 'true' }); // Old switch cannot turn on either platform.
  await config('', false);
  await config('?store=apple', true);
  await config('?store=google', true);
  delete env.GOOGLE_PRIVATE_KEY;
  await config('?store=apple', true);
  await config('?store=google', false);
  delete env.ENABLE_APPLE_BILLING;
  await config('?store=apple', false);
  for (const path of [
    'config?store=other',
    'config?store=apple&store=google',
    'config?store=apple&x=y',
    'me?store=apple',
  ]) {
    assert.equal((await fetch(path)).status, 400, path);
  }
  assert.equal((await fetch('config?store=apple', 'POST')).status, 400);
});

test('verify rejects extra client fields and product substitution, persists before acknowledging and returns no proof', async (t) => {
  const { env, play, rows } = await setup(t);
  await assert.rejects(verify(env, first, { ...body(), expires: expiry }), Fault);
  await assert.rejects(verify(env, first, { ...body(), environment: 'Sandbox' }), Fault);
  await assert.rejects(verify(env, first, { ...body(), testPurchase: true }), Fault);
  await assert.rejects(verify(env, first, { ...body(), reviewAccount: first.id }), Fault);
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

test('Play test purchases require a dedicated account, verified ownership and successful orders', async (t) => {
  const { env, play, rows, member, due } = await setup(t);
  play.test = true;
  env.APPLE_REVIEW_ACCOUNT_ID = first.id;
  for (const id of [undefined, second.id, first.id + ',*']) {
    env.GOOGLE_REVIEW_ACCOUNT_ID = id;
    await assert.rejects(verify(env, first, body()), BillingError);
  }
  env.GOOGLE_REVIEW_ACCOUNT_ID = first.id.toUpperCase();
  play.owner = second.id;
  await assert.rejects(verify(env, first, body()), mismatch);
  assert.deepEqual(await rows(), []);
  play.owner = first.id;
  play.ack = true;
  assert.ok((await verify(env, first, body())).account.pro);
  assert.ok(play.ackAfterGrant);
  assert.match((await rows())[0].purchase_key, /^google:test:[a-f0-9]{64}$/);
  await due();
  await renew(env);
  assert.ok((await member()).pro);
  env.GOOGLE_REVIEW_ACCOUNT_ID = second.id;
  assert.equal((await member()).pro, false);
  const before = play.queries;
  await due();
  await renew(env);
  assert.equal(play.queries, before);
  assert.equal((await rows())[0].active, 0);
  env.GOOGLE_REVIEW_ACCOUNT_ID = first.id;
  play.order = 'REFUNDED';
  assert.equal((await verify(env, first, body())).account.pro, false);
});

test('Play test replacements and renewals cannot revoke or extend a paid order', async (t) => {
  const { env, play, rows, member, due } = await setup(t);
  env.GOOGLE_REVIEW_ACCOUNT_ID = first.id;
  await verify(env, first, body('old'));
  const [paid] = await rows();
  play.test = true;
  play.linked = 'old';
  play.expiry = expiry + 3600;
  await verify(env, first, body('new'));
  const all = await rows();
  assert.equal(all.length, 3);
  assert.deepEqual(all.find((r) => r.purchase_key === paid.purchase_key), paid);
  assert.match(all.find((r) => r.superseded)!.purchase_key, /^google:test:/);
  assert.equal((await member()).expiresAt, play.expiry);
  await due();
  await renew(env); // The paid token unexpectedly came back marked as a test.
  const stillPaid = (await rows()).find((r) => r.purchase_key === paid.purchase_key)!;
  assert.equal(stillPaid.sealed, paid.sealed);
  assert.equal(stillPaid.active, 1);
  assert.equal(stillPaid.checked, paid.checked);
  delete env.GOOGLE_REVIEW_ACCOUNT_ID;
  assert.equal((await member()).expiresAt, paid.expires);
});

test('disabled or misconfigured stores neither consume renewal leases nor block a ready store', async (t) => {
  const { env, DB, play, rows, due } = await setup(t);
  delete env.APPLE_PRIVATE_KEY;
  await verify(env, first, body());
  for (let n = 0; n < 5; n++) {
    await DB.prepare("INSERT INTO subscriptions VALUES (?,?,'apple',?,'unreadable',?,1,'active',?,0,0)")
      .bind('apple:' + n, first.id, productId, expiry, now())
      .run();
  }
  await due();
  const before = await rows();
  delete env.ENABLE_GOOGLE_BILLING;
  await renew(env);
  assert.deepEqual(await rows(), before);
  env.ENABLE_GOOGLE_BILLING = 'true';
  await renew(env);
  assert.equal(play.queries, 2);
  assert.deepEqual((await rows()).slice(0, 5), before.slice(0, 5));
  assert.ok((await rows())[5].next_check > now());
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
