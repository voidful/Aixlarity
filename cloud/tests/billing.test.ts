import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { generateKeyPairSync, sign, verify, X509Certificate } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test, type TestContext } from 'node:test';
import { acknowledgeGoogle, BillingError, verifySubscription } from '../src/billing.ts';

const app = 'ai.aixlarity.mobile';
const monthly = app + '.pro.monthly';
const yearly = app + '.pro.yearly';
const account = 'e05b8702-15af-4bca-a7bf-0172c204ec01';
const other = 'c9764e9e-fcee-43eb-8556-bcf409d14bc0';
const now = Date.now();
const future = now + 86_400_000;
const past = now - 86_400_000;
const appleKey = generateKeyPairSync('ec', { namedCurve: 'prime256v1' });
const googleKey = generateKeyPairSync('rsa', { modulusLength: 2048 });
const env = {
  APPLE_ISSUER_ID: other,
  APPLE_KEY_ID: 'LOCALTEST0',
  APPLE_PRIVATE_KEY: appleKey.privateKey.export({ type: 'pkcs8', format: 'pem' }).toString(),
  GOOGLE_SERVICE_ACCOUNT_EMAIL: 'billing@example.invalid',
  GOOGLE_PRIVATE_KEY: googleKey.privateKey.export({ type: 'pkcs8', format: 'pem' }).toString(),
};

type Fields = Record<string, unknown>;
const enc = (value: unknown) => Buffer.from(JSON.stringify(value)).toString('base64url');
const decode = (value: string) => JSON.parse(Buffer.from(value, 'base64url').toString());
const failure =
  (code: BillingError['code'] = 'invalid_receipt') =>
  (error: unknown) =>
    error instanceof BillingError && error.message === code && error.code === code;

function mockStore(t: TestContext, responses: Response[]) {
  const sent: { url: string; init: RequestInit }[] = [];
  t.mock.method(globalThis, 'fetch', async (url: string, init: RequestInit) => {
    sent.push({ url, init });
    if (!responses.length) throw Error('Unexpected network request');
    return responses.shift();
  });
  return sent;
}

const token = 'local.purchase-token-1';
const orderId = 'GPA.1111-1111-1111-11111..0';
const publisher = 'https://androidpublisher.googleapis.com/androidpublisher/v3/applications/' + app;
const subscription = publisher + '/purchases/subscriptionsv2/tokens/' + token;
const oauth = () => Response.json({ access_token: 'local-access' });
const line = {
  productId: monthly,
  expiryTime: new Date(future).toISOString(),
  latestSuccessfulOrderId: orderId,
};
const play = (patch: Fields = {}) =>
  Response.json({
    subscriptionState: 'SUBSCRIPTION_STATE_ACTIVE',
    acknowledgementState: 'ACKNOWLEDGEMENT_STATE_PENDING',
    externalAccountIdentifiers: { obfuscatedExternalAccountId: account },
    startTime: new Date(past).toISOString(),
    lineItems: [line],
    ...patch,
  });
const order = (patch: Fields = {}) =>
  Response.json({
    state: 'PROCESSED',
    purchaseToken: token,
    orderId,
    lineItems: [{ productId: monthly }],
    ...patch,
  });
const checkGoogle = () => verifySubscription(env, account, 'google', token);

test('Play validates package, subscriber, paid line, order token and linked purchase on every check', async (t) => {
  const calls = mockStore(t, [
    oauth(),
    play({ linkedPurchaseToken: 'old', lineItems: [{ productId: yearly }, line] }),
    order(),
    oauth(),
    play({
      subscriptionState: 'SUBSCRIPTION_STATE_CANCELED',
      acknowledgementState: 'ACKNOWLEDGEMENT_STATE_ACKNOWLEDGED',
    }),
    order(),
    oauth(),
    play({ subscriptionState: 'SUBSCRIPTION_STATE_IN_GRACE_PERIOD' }),
    order(),
  ]);
  const first = await checkGoogle();
  assert.equal(first.active, true);
  assert.equal(first.status, 'active');
  assert.equal(first.expiresAt, future);
  assert.equal(first.productId, monthly);
  assert.equal(first.needsAcknowledgement, true);
  assert.match(first.purchaseKey, /^google:[a-f0-9]{64}$/);
  assert.match(first.replacedPurchaseKey!, /^google:[a-f0-9]{64}$/);
  assert.notEqual(first.purchaseKey, first.replacedPurchaseKey);
  assert.ok(!JSON.stringify(first).includes(token));

  const [auth, lookup, checked] = calls;
  assert.equal(auth.url, 'https://oauth2.googleapis.com/token');
  const assertion = new URLSearchParams(String(auth.init.body)).get('assertion')!;
  const [header, payload, sig] = assertion.split('.');
  assert.equal(decode(header).alg, 'RS256');
  assert.equal(decode(payload).aud, auth.url);
  assert.equal(decode(payload).scope, 'https://www.googleapis.com/auth/androidpublisher');
  assert.ok(
    verify('sha256', Buffer.from(header + '.' + payload), googleKey.publicKey, Buffer.from(sig, 'base64url')),
  );
  assert.equal(lookup.url, subscription);
  assert.equal(new Headers(lookup.init.headers).get('authorization'), 'Bearer local-access');
  assert.equal(checked.url, publisher + '/orders/' + orderId);
  const canceled = await checkGoogle();
  assert.equal(canceled.status, 'canceled');
  assert.equal(canceled.active, true);
  assert.equal(canceled.needsAcknowledgement, false);
  assert.equal(canceled.purchaseKey, first.purchaseKey);
  assert.equal((await checkGoogle()).status, 'grace');
  assert.ok(calls.every(({ init }) => init.redirect === 'error' && init.cache === 'no-store'));
});

test('Play blocks expired, replaced, suspended, refunded and pending orders including after initial success', async (t) => {
  const responses = [oauth(), play(), order()];
  mockStore(t, responses);
  assert.equal((await checkGoogle()).active, true);
  for (const patch of [
    { lineItems: [{ ...line, expiryTime: new Date(past).toISOString() }] },
    { canceledStateContext: { replacementCancellation: {} } },
    ...['PAUSED', 'ON_HOLD', 'PENDING', 'PENDING_PURCHASE_CANCELED', 'EXPIRED'].map((state) => ({
      subscriptionState: 'SUBSCRIPTION_STATE_' + state,
    })),
  ]) {
    responses.push(oauth(), play(patch));
    const result = await checkGoogle();
    assert.equal(result.active, false);
    assert.equal(result.needsAcknowledgement, false);
  }
  for (const state of ['PENDING_REFUND', 'REFUNDED', 'CANCELED', 'PARTIALLY_REFUNDED']) {
    responses.push(oauth(), play(), order({ state }));
    const result = await checkGoogle();
    assert.equal(result.active, false);
    assert.equal(result.status, 'revoked');
  }
});

test('Play rejects test accounts, missing attribution, unrelated orders and ambiguous products', async (t) => {
  const responses = [oauth(), play()];
  mockStore(t, responses);
  await assert.rejects(verifySubscription(env, other, 'google', token), failure('account_mismatch'));
  for (const patch of [
    { testPurchase: {} },
    { externalAccountIdentifiers: null },
    { subscriptionState: 'UNKNOWN' },
    { lineItems: [] },
    { lineItems: [{ productId: 'other' }] },
    { lineItems: [line, line] },
    { lineItems: [{ ...line, latestSuccessfulOrderId: null }] },
    { lineItems: [{ ...line, expiryTime: '2026-02-31T00:00:00Z' }] },
    { acknowledgementState: 'UNKNOWN' },
  ]) {
    responses.push(oauth(), play(patch));
    await assert.rejects(checkGoogle(), failure());
  }
  for (const patch of [
    { orderId: 'other' },
    { purchaseToken: 'other' },
    { lineItems: [] },
    { state: 'UNKNOWN' },
  ]) {
    responses.push(oauth(), play(), order(patch));
    await assert.rejects(checkGoogle(), failure());
  }
});

test('acknowledge after persistence and re-check races without treating arbitrary errors as success', async (t) => {
  const calls = mockStore(t, [
    oauth(),
    new Response(null, { status: 204 }),
    oauth(),
    new Response(null, { status: 409 }),
    play({ acknowledgementState: 'ACKNOWLEDGEMENT_STATE_ACKNOWLEDGED' }),
    oauth(),
    new Response(null, { status: 400 }),
    play(),
  ]);
  const ack = () => acknowledgeGoogle(env, monthly, token);
  await ack();
  assert.equal(
    calls[1].url,
    publisher + '/purchases/subscriptions/' + monthly + '/tokens/' + token + ':acknowledge',
  );
  assert.equal(calls[1].init.method, 'POST');
  await ack();
  assert.equal(calls[4].url, subscription);
  await assert.rejects(ack(), failure('billing_unavailable'));
  await assert.rejects(acknowledgeGoogle(env, 'other', token), failure());
});

test('unsupported references, missing credentials and store outages never disclose secrets or authorize a purchase', async (t) => {
  const calls = mockStore(t, [
    oauth(),
    new Response('sensitive', { status: 404 }),
    oauth(),
    new Response('sensitive', { status: 503 }),
    new Response('sensitive', { status: 400 }),
  ]);
  await assert.rejects(verifySubscription(env, 'bad', 'google', token), failure());
  await assert.rejects(verifySubscription(env, account, 'apple', 'caller.signed.jws'), failure());
  await assert.rejects(verifySubscription(env, account, 'google', '..'), failure());
  await assert.rejects(verifySubscription({}, account, 'google', token), failure('billing_unavailable'));
  await assert.rejects(verifySubscription({}, account, 'apple', '123'), failure('billing_unavailable'));
  assert.equal(calls.length, 0);
  await assert.rejects(checkGoogle(), failure());
  await assert.rejects(checkGoogle(), failure('billing_unavailable'));
  await assert.rejects(checkGoogle(), failure('billing_unavailable'));
  await assert.rejects(checkGoogle(), failure('billing_unavailable'));
});

// Ephemeral certificates exercise real ECDSA, chain validation and extension
// inspection. No Apple assets or credentials are embedded. Only the test's
// root fingerprint getter is mocked, and only in explicitly trusted cases.
function certificates() {
  const dir = mkdtempSync(join(tmpdir(), 'local-store-'));
  const openssl = (...args: string[]) => execFileSync('openssl', args, { cwd: dir, stdio: 'pipe' });
  const issue = (name: string, ca: boolean, parent?: string, extension?: string) => {
    const pair = generateKeyPairSync('ec', { namedCurve: 'prime256v1' });
    writeFileSync(join(dir, name + '.key'), pair.privateKey.export({ type: 'pkcs8', format: 'pem' }), {
      mode: 0o600,
    });
    openssl('req', '-new', '-key', name + '.key', '-subj', '/CN=' + name, '-out', name + '.csr');
    writeFileSync(
      join(dir, 'ext.cnf'),
      'basicConstraints=critical,CA:' +
        (ca ? 'TRUE' : 'FALSE') +
        '\nkeyUsage=critical,' +
        (ca ? 'keyCertSign,cRLSign' : 'digitalSignature') +
        (extension ? '\n' + extension + '=DER:05:00' : '') +
        '\n',
    );
    const signer = parent
      ? ['-CA', parent + '.crt', '-CAkey', parent + '.key', '-CAcreateserial']
      : ['-signkey', name + '.key'];
    openssl(
      'x509',
      '-req',
      '-days',
      '1',
      '-in',
      name + '.csr',
      ...signer,
      '-extfile',
      'ext.cnf',
      '-out',
      name + '.crt',
    );
    const cert = new X509Certificate(readFileSync(join(dir, name + '.crt')));
    return { cert, key: pair.privateKey, value: cert.raw.toString('base64') };
  };
  try {
    const root = issue('Root', true);
    const ca = issue('Intermediate', true, 'Root', '1.2.840.113635.100.6.2.1');
    const leaf = issue('Leaf', false, 'Intermediate', '1.2.840.113635.100.6.11.1');
    const wrongPurpose = issue('Other', false, 'Intermediate');
    return { root, ca, leaf, wrongPurpose };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

const { root, ca, leaf, wrongPurpose } = certificates();
function trustFixture(t: TestContext) {
  const fingerprint = Object.getOwnPropertyDescriptor(X509Certificate.prototype, 'fingerprint256')!.get!;
  const expected = root.cert.fingerprint256;
  t.mock.getter(X509Certificate.prototype, 'fingerprint256', function (this: X509Certificate) {
    return fingerprint.call(this) === expected
      ? '63343abfb89a6a03ebb57e9b3f5fa7be7c4f5c756f3017b3a8c488c3653e9179'
      : fingerprint.call(this);
  });
}

function signed(patch: Fields = {}, signer = leaf, chain = [signer.value, ca.value, root.value]) {
  const header = enc({ alg: 'ES256', x5c: chain });
  const payload = enc({
    signedDate: Date.now(),
    bundleId: app,
    productId: monthly,
    originalTransactionId: '100',
    transactionId: '101',
    appAccountToken: account.toUpperCase(),
    environment: 'Production',
    type: 'Auto-Renewable Subscription',
    inAppOwnershipType: 'PURCHASED',
    purchaseDate: past,
    expiresDate: future,
    ...patch,
  });
  const input = header + '.' + payload;
  return (
    input +
    '.' +
    sign('sha256', Buffer.from(input), { key: signer.key, dsaEncoding: 'ieee-p1363' }).toString('base64url')
  );
}
const transaction = (jws = signed()) => Response.json({ signedTransactionInfo: jws });
const latest = (patch: Fields = {}, extra: Fields = {}) =>
  Response.json({
    bundleId: app,
    environment: 'Production',
    data: [
      {
        lastTransactions: [
          { originalTransactionId: '100', status: 1, signedTransactionInfo: signed(patch), ...extra },
        ],
      },
    ],
  });
const checkApple = () => verifySubscription(env, account, 'apple', '101');

test('Apple rejects a signed but untrusted certificate chain', async (t) => {
  mockStore(t, [transaction()]);
  await assert.rejects(checkApple(), failure());
});

test('Apple follows the original transaction across renewals and validates the API authorization signature', async (t) => {
  trustFixture(t);
  const calls = mockStore(t, [
    transaction(),
    latest({ transactionId: '102', productId: yearly }),
    transaction(signed({ transactionId: '102', productId: yearly })),
    latest({ transactionId: '102', productId: yearly }),
  ]);
  const renewal = await checkApple();
  assert.equal(renewal.active, true);
  assert.equal(renewal.expiresAt, future);
  assert.equal(renewal.productId, yearly);
  assert.equal(renewal.needsAcknowledgement, false);
  const restored = await verifySubscription(env, account, 'apple', '102');
  assert.equal(restored.purchaseKey, renewal.purchaseKey);
  assert.match(renewal.purchaseKey, /^apple:[0-9a-f]{64}$/);
  assert.equal(calls[0].url, 'https://api.storekit.apple.com/inApps/v1/transactions/101');
  assert.equal(calls[1].url, 'https://api.storekit.apple.com/inApps/v1/subscriptions/100');
  const auth = new Headers(calls[0].init.headers).get('Authorization')!;
  const [header, payload, sig] = auth.slice(7).split('.');
  assert.equal(decode(header).alg, 'ES256');
  assert.equal(decode(payload).aud, 'appstoreconnect-v1');
  assert.equal(decode(payload).bid, app);
  assert.ok(
    verify(
      'sha256',
      Buffer.from(header + '.' + payload),
      { key: appleKey.publicKey, dsaEncoding: 'ieee-p1363' },
      Buffer.from(sig, 'base64url'),
    ),
  );
});

test('Apple rejects tampering, wrong certificate purpose, sandbox and unrelated accounts or chains', async (t) => {
  trustFixture(t);
  const responses: Response[] = [];
  const calls = mockStore(t, responses);
  const [header, body, sig] = signed().split('.');
  const tampered = header + '.' + enc({ ...decode(body), expiresDate: future + 1 }) + '.' + sig;
  for (const jws of [
    tampered,
    signed({}, wrongPurpose),
    signed({}, leaf, [leaf.value, root.value, root.value]),
    signed({ signedDate: past }),
    signed({ transactionId: '999' }),
    signed({ bundleId: 'not-this-app' }),
    signed({ productId: 'unknown' }),
    signed({ environment: 'Sandbox' }),
    signed({ inAppOwnershipType: 'FAMILY_SHARED' }),
  ]) {
    responses.push(transaction(jws));
    await assert.rejects(checkApple(), failure());
  }
  responses.push(transaction(signed({ appAccountToken: other })));
  await assert.rejects(checkApple(), failure('account_mismatch'));
  responses.push(transaction(), latest({ appAccountToken: null }));
  await assert.rejects(checkApple(), failure('account_mismatch'));
  for (const patch of [{ originalTransactionId: '999' }, { environment: 'Sandbox' }]) {
    responses.push(transaction(), latest(patch));
    await assert.rejects(checkApple(), failure());
  }
  responses.push(transaction(), latest({}, { originalTransactionId: '999' }));
  await assert.rejects(checkApple(), failure());
  assert.ok(calls.every((call) => call.url.startsWith('https://api.storekit.apple.com/')));
});

test('Apple re-checks revocation, expiry, billing retry and signed grace period on every request', async (t) => {
  trustFixture(t);
  const responses: Response[] = [];
  mockStore(t, responses);
  for (const [patch, status] of [
    [{ revocationDate: now }, 1],
    [{ isUpgraded: true }, 1],
    [{ expiresDate: past }, 1],
    [{}, 2],
    [{}, 3],
    [{}, 5],
  ] as const) {
    responses.push(transaction(), latest(patch, { status }));
    assert.equal((await checkApple()).active, false);
  }
  responses.push(
    transaction(),
    latest(
      { expiresDate: past },
      {
        status: 4,
        signedRenewalInfo: signed({ gracePeriodExpiresDate: future }),
      },
    ),
  );
  assert.equal((await checkApple()).status, 'grace');
  responses.push(transaction(), latest({}, { status: 4 }));
  await assert.rejects(checkApple(), failure());
});
