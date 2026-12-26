import { Buffer } from 'node:buffer';
import { createPrivateKey } from 'node:crypto';
import { acknowledgeGoogle, billingEnabled, BillingError, verifySubscription } from './billing.ts';
import type { Store, VerifiedSubscription } from './billing.ts';
import { account, b64, bytes, check, encoder, fields, memberColumns, now, reviewAccounts, str } from './common.ts';
import type { Body, Env, Member } from './common.ts';

const INTERVAL = 6 * 3600;
const RETRY = 15 * 60;
type Saved = { owner: string; purchase_key: string; store: Store; sealed: string };

function fromBase64(value: string) {
  const raw = Buffer.from(value, 'base64url');
  if (b64(raw) !== value) throw new BillingError('billing_unavailable');
  return raw;
}

function receiptKey(env: Env) {
  const key = fromBase64((env.RECEIPT_KEY ?? '').replace(/=$/, ''));
  if (key.length !== 32) throw new BillingError('billing_unavailable');
  return key;
}

function privateKey(value?: string) {
  const pem = value?.replaceAll('\\n', '\n').trim();
  if (!pem?.startsWith('-----BEGIN PRIVATE KEY-----')) throw new BillingError('billing_unavailable');
  return createPrivateKey(pem);
}

// Do not present a paywall with missing store bindings or an unreadable
// encryption key. Store permissions can only be tested by a live verification.
export function billingReady(env: Env, store: Store): boolean {
  if (!billingEnabled(env, store)) return false;
  try {
    receiptKey(env);
    if (store === 'apple') {
      if (
        !/^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/i.test(env.APPLE_ISSUER_ID ?? '') ||
        !/^[a-z0-9]{10}$/i.test(env.APPLE_KEY_ID ?? '')
      )
        return false;
      const apple = privateKey(env.APPLE_PRIVATE_KEY);
      return apple.asymmetricKeyType === 'ec' && apple.asymmetricKeyDetails?.namedCurve === 'prime256v1';
    }
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(env.GOOGLE_SERVICE_ACCOUNT_EMAIL ?? '')) return false;
    const google = privateKey(env.GOOGLE_PRIVATE_KEY);
    return google.asymmetricKeyType === 'rsa' && (google.asymmetricKeyDetails?.modulusLength ?? 0) >= 2048;
  } catch {
    return false;
  }
}

function context(row: Omit<Saved, 'sealed'>, iv: Uint8Array) {
  const data = ['v1', row.owner, row.store, row.purchase_key];
  return { name: 'AES-GCM', iv, additionalData: encoder.encode(JSON.stringify(data)) };
}

async function seal(env: Env, row: Omit<Saved, 'sealed'>, proof: string) {
  const key = await crypto.subtle.importKey('raw', receiptKey(env), 'AES-GCM', false, ['encrypt']);
  const iv = bytes(12);
  const encrypted = await crypto.subtle.encrypt(context(row, iv), key, encoder.encode(proof));
  return 'v1.' + b64(iv) + '.' + b64(new Uint8Array(encrypted));
}

async function open(env: Env, row: Saved) {
  const [version, nonce, data, extra] = row.sealed.split('.');
  if (version !== 'v1' || !nonce || !data || extra !== undefined) throw new BillingError('invalid_receipt');
  const key = await crypto.subtle.importKey('raw', receiptKey(env), 'AES-GCM', false, ['decrypt']);
  const plain = await crypto.subtle.decrypt(context(row, fromBase64(nonce)), key, fromBase64(data));
  return new TextDecoder('utf-8', { fatal: true }).decode(plain);
}

async function save(env: Env, owner: string, proof: string, value: VerifiedSubscription, previous?: Saved) {
  const { store, productId, purchaseKey, replacedPurchaseKey } = value;
  if (previous && (previous.purchase_key !== purchaseKey || previous.store !== store)) {
    throw new BillingError('invalid_receipt');
  }
  const sealed = await seal(env, { owner, store, purchase_key: purchaseKey }, proof);
  const checked = now();
  const expires = Math.floor(value.expiresAt / 1000);
  const active = value.active && expires > checked;
  const next = active ? Math.min(checked + INTERVAL, expires) : checked + INTERVAL;
  // A recheck may finish after a restore, deletion or plan switch. Each
  // successful write has a fresh nonce, so the old ciphertext doubles as
  // a compare-and-swap token even for two writes in the same second.
  const db = env.DB;
  const queries = [
    db
      .prepare(
        `INSERT INTO subscriptions
      (purchase_key,owner,store,product,sealed,expires,active,state,checked,next_check)
    SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10
    WHERE EXISTS (SELECT 1 FROM accounts WHERE id=?2)
      AND NOT EXISTS (SELECT 1 FROM subscriptions WHERE purchase_key=?11 AND owner<>?2)
      AND (?12 IS NULL OR EXISTS (SELECT 1 FROM subscriptions WHERE purchase_key=?1 AND sealed=?12))
    ON CONFLICT(purchase_key) DO UPDATE SET product=excluded.product,sealed=excluded.sealed,
      expires=excluded.expires,active=excluded.active,state=excluded.state,
      checked=excluded.checked,next_check=excluded.next_check
    WHERE owner=excluded.owner AND store=excluded.store AND superseded=0
    RETURNING purchase_key`,
      )
      .bind(
        purchaseKey,
        owner,
        store,
        productId,
        sealed,
        expires,
        Number(active),
        value.status,
        checked,
        next,
        replacedPurchaseKey ?? null,
        previous?.sealed ?? null,
      ),
  ];
  if (replacedPurchaseKey && active) {
    // Tombstone even a token never previously presented to this server.
    // Guard the second statement on the first one's *exact* new ciphertext.
    queries.push(
      db
        .prepare(
          `INSERT INTO subscriptions
        (purchase_key,owner,store,product,sealed,expires,active,state,checked,next_check,superseded)
      SELECT ?1,?2,'google',?3,'',0,0,'superseded',?4,0,1
      WHERE EXISTS (SELECT 1 FROM subscriptions WHERE purchase_key=?5 AND owner=?2 AND sealed=?6)
      ON CONFLICT(purchase_key) DO UPDATE SET active=0,superseded=1,state='superseded',
        sealed='',expires=0,checked=excluded.checked,next_check=0
      WHERE owner=excluded.owner`,
        )
        .bind(replacedPurchaseKey, owner, productId, checked, purchaseKey, sealed),
    );
  }
  const [saved] = await db.batch(queries);
  if (!saved.results.length) throw new BillingError('account_mismatch');
  if (active && store === 'google' && value.needsAcknowledgement) {
    try {
      await acknowledgeGoogle(env, productId, proof);
    } catch {
      // The grant is already durable. Never report an acknowledgement we
      // couldn't confirm, and retry promptly before Play's refund deadline.
      await db
        .prepare('UPDATE subscriptions SET next_check=? WHERE purchase_key=? AND sealed=?')
        .bind(now() + RETRY, purchaseKey, sealed)
        .run();
      throw new BillingError('billing_unavailable');
    }
  }
}

export async function verify(env: Env, m: Member, body: Body) {
  const store = body.store;
  check((store === 'apple' || store === 'google') && billingReady(env, store), 'billing_unavailable', 503);
  fields(body, 'store', 'productId', 'proof');
  const proof = str(body.proof, 4096);
  const product = str(body.productId);
  const value = await verifySubscription(env, m.id, store, proof);
  check(product === value.productId, 'invalid_receipt');
  await save(env, m.id, proof, value);
  const current = await env.DB.prepare(`SELECT ${memberColumns} FROM accounts a WHERE a.id=?`)
    .bind(...reviewAccounts(env), m.id)
    .first<Member>();
  check(current, 'unauthorized', 401);
  return { account: account(current) };
}

async function refresh(env: Env, row: Saved) {
  let proof: string;
  try {
    proof = await open(env, row);
  } catch {
    // A corrupt envelope cannot establish ownership. Leave it available
    // for recovery if an operator restores a rotated key.
    await env.DB.prepare(
      `UPDATE subscriptions SET active=0,state='unreadable'
      WHERE purchase_key=? AND owner=? AND sealed=?`,
    )
      .bind(row.purchase_key, row.owner, row.sealed)
      .run();
    return;
  }
  try {
    const savedTest = row.purchase_key.startsWith(row.store + ':test:');
    const value = await verifySubscription(env, row.owner, row.store, proof, savedTest);
    await save(env, row.owner, proof, value, row);
  } catch (error) {
    if (!(error instanceof BillingError)) throw error;
    if (error.status === 503) return; // Keep the old checked time and expiry. The lease will expire.
    await env.DB.prepare(
      `UPDATE subscriptions SET active=0,expires=0,sealed='',state=?,checked=?,next_check=0
      WHERE purchase_key=? AND owner=? AND sealed=? AND superseded=0`,
    )
      .bind(error.code, now(), row.purchase_key, row.owner, row.sealed)
      .run();
  }
}

export async function renew(env: Env) {
  const apple = billingReady(env, 'apple');
  const google = billingReady(env, 'google');
  if (!apple && !google) return;
  const at = now();
  // One atomic lease. A timed-out store request can be retried on the next
  // tick, without moving the 12-hour freshness deadline in memberColumns.
  const due = await env.DB.prepare(
    `UPDATE subscriptions SET next_check=?
    WHERE purchase_key IN (SELECT purchase_key FROM subscriptions
      WHERE superseded=0 AND sealed<>'' AND next_check<=? AND store IN (?,?)
      ORDER BY next_check,purchase_key LIMIT 5)
    RETURNING purchase_key,owner,store,sealed`,
  )
    .bind(at + RETRY, at, apple ? 'apple' : null, google ? 'google' : null)
    .all<Saved>();
  await Promise.all(due.results.map((row) => refresh(env, row)));
}
