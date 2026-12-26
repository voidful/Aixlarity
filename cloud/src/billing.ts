// Only the authenticated store servers supply entitlement data. There is no
// client JWS, product, price, environment, account override or expiry input.
import { Buffer } from 'node:buffer';
import { createHash, X509Certificate } from 'node:crypto';

export type Store = 'apple' | 'google';
export interface BillingEnv {
  ENABLE_APPLE_BILLING?: string;
  ENABLE_GOOGLE_BILLING?: string;
  APPLE_REVIEW_ACCOUNT_ID?: string;
  GOOGLE_REVIEW_ACCOUNT_ID?: string;
  APPLE_ISSUER_ID?: string;
  APPLE_KEY_ID?: string;
  APPLE_PRIVATE_KEY?: string;
  GOOGLE_SERVICE_ACCOUNT_EMAIL?: string;
  GOOGLE_PRIVATE_KEY?: string;
}

type Status = 'active' | 'grace' | 'canceled' | 'expired' | 'revoked' | 'pending' | 'paused' | 'on_hold';
export interface VerifiedSubscription {
  store: Store;
  productId: string;
  purchaseKey: string;
  replacedPurchaseKey?: string;
  expiresAt: number; // Unix milliseconds. Never grant on expiry alone.
  active: boolean;
  status: Status;
  needsAcknowledgement: boolean;
}

const errors = { invalid_receipt: 400, account_mismatch: 403, billing_unavailable: 503 } as const;
export class BillingError extends Error {
  readonly code: keyof typeof errors;
  readonly status: number;

  constructor(code: keyof typeof errors) {
    super(code);
    this.code = code;
    this.status = errors[code];
  }
}

const APP = 'ai.aixlarity.mobile';
const PRODUCTS = new Set([APP + '.pro.monthly', APP + '.pro.yearly']);
const APPLE = 'https://api.storekit.apple.com/inApps/v1';
const APPLE_SANDBOX = 'https://api.storekit-sandbox.apple.com/inApps/v1';
const PLAY = 'https://androidpublisher.googleapis.com/androidpublisher/v3/applications/' + APP;
const OAUTH = 'https://oauth2.googleapis.com/token';
const UUID = /^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/i;
const TRANSACTION = /^[0-9]{1,32}$/;
const UNAVAILABLE = 'billing_unavailable';
const INVALID = 'invalid_receipt';

export function billingEnabled(env: BillingEnv, store: Store) {
  return (
    (store === 'apple' && env.ENABLE_APPLE_BILLING === 'true') ||
    (store === 'google' && env.ENABLE_GOOGLE_BILLING === 'true')
  );
}

// Exactly one authenticated relay account per store can use test purchases.
// The app cannot select the review account or the receipt environment.
export function reviewAccount(env: BillingEnv, store: Store) {
  const id = store === 'apple' ? env.APPLE_REVIEW_ACCOUNT_ID : env.GOOGLE_REVIEW_ACCOUNT_ID;
  return billingEnabled(env, store) && id && UUID.test(id) && id !== '00000000-0000-0000-0000-000000000000'
    ? id.toLowerCase()
    : null;
}

function requireReceipt(value: unknown): asserts value {
  if (!value) throw new BillingError(INVALID);
}

function object(value: unknown): Record<string, unknown> {
  requireReceipt(value && typeof value === 'object' && !Array.isArray(value));
  return value as Record<string, unknown>;
}

function product(value: unknown): string {
  requireReceipt(typeof value === 'string' && PRODUCTS.has(value));
  return value;
}

function boundTo(owner: unknown, accountId: string) {
  if (typeof owner !== 'string' || owner.toLowerCase() !== accountId.toLowerCase()) {
    throw new BillingError('account_mismatch');
  }
}

function purchaseKey(store: Store, reference: string, test: boolean): string {
  // Keep every existing production key and AES-GCM context intact. A test
  // replacement or refund must never overwrite a paid subscription.
  return store + (test ? ':test:' : ':') + createHash('sha256').update(reference).digest('hex');
}

function entitlement(
  store: Store,
  id: string,
  reference: string,
  expiresAt: number,
  status: Status,
  test: boolean,
): VerifiedSubscription {
  const payable = status === 'active' || status === 'grace' || status === 'canceled';
  if (payable && expiresAt <= Date.now()) status = 'expired';
  return {
    store,
    productId: id,
    purchaseKey: purchaseKey(store, reference, test),
    expiresAt,
    status,
    active: payable && status !== 'expired',
    needsAcknowledgement: false,
  };
}

// Do not expose fetch exceptions, provider bodies, service account names or
// bearer tokens in route errors. Only definitive receipt failures are 4xx.
async function guarded<T>(operation: () => Promise<T>): Promise<T> {
  try {
    return await operation();
  } catch (error) {
    if (error instanceof BillingError) throw error;
    throw new BillingError(UNAVAILABLE);
  }
}

async function request(url: string, init: RequestInit) {
  // Workerd can reject redirect:'error' before sending the request. Never
  // forward a bearer token to another origin, even on a 307 or 308.
  const reply = await fetch(url, {
    ...init, redirect: 'manual', cache: 'no-store', signal: AbortSignal.timeout(10_000),
  });
  if (reply.status >= 300 && reply.status < 400) throw new BillingError(UNAVAILABLE);
  return reply;
}

async function checkedResponse(response: Response) {
  if (!response.ok) throw new BillingError([400, 404, 410].includes(response.status) ? INVALID : UNAVAILABLE);
  return object(await response.json());
}

async function get(url: string, token: string) {
  return checkedResponse(await request(url, { headers: { Authorization: 'Bearer ' + token } }));
}

function encoded(value: unknown) {
  return Buffer.from(JSON.stringify(value)).toString('base64url');
}

// Apple and Google use different signing algorithms and audiences. Only
// server-configured PKCS#8 keys enter this helper.
async function jwt(key: string | undefined, alg: 'ES256' | 'RS256', claims: object, kid?: string) {
  const pem = key?.replaceAll('\\n', '\n').trim();
  const bytes = pem?.match(/^-----BEGIN PRIVATE KEY-----([a-z0-9+/=\s]+)-----END PRIVATE KEY-----$/i)?.[1];
  if (!bytes) throw new BillingError(UNAVAILABLE);
  const issued = Math.floor(Date.now() / 1000);
  const input =
    encoded({ alg, typ: 'JWT', kid }) + '.' + encoded({ ...claims, iat: issued, exp: issued + 300 });
  const algorithm =
    alg === 'ES256'
      ? { name: 'ECDSA', namedCurve: 'P-256', hash: 'SHA-256' }
      : { name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-256' };
  const signer = await crypto.subtle.importKey('pkcs8', Buffer.from(bytes, 'base64'), algorithm, false, [
    'sign',
  ]);
  const signature = await crypto.subtle.sign(algorithm, signer, Buffer.from(input));
  return input + '.' + Buffer.from(signature).toString('base64url');
}

// Apple Root CA - G3, SHA-256, https://support.apple.com/en-gb/103252
// A certificate supplied inside a signed response cannot select the trust anchor.
const APPLE_ROOT = '63343abfb89a6a03ebb57e9b3f5fa7be7c4f5c756f3017b3a8c488c3653e9179';

// Node's X509Certificate performs certificate parsing and verification but
// doesn't expose arbitrary extension OIDs. Read only definite-length DER
// children at the Extensions path. Never search arbitrary certificate bytes
// for a matching string, which could also occur in a subject or another value.
function children(der: Uint8Array) {
  const nodes: { tag: number; body: Uint8Array }[] = [];
  for (let i = 0; i < der.length; ) {
    const tag = der[i++];
    requireReceipt(i < der.length);
    let size = der[i++];
    if (size >= 128) {
      const octets = size - 128;
      requireReceipt(octets > 0 && octets <= 4 && i + octets <= der.length);
      size = 0;
      for (let j = 0; j < octets; j++) size = size * 256 + der[i++];
    }
    requireReceipt(i + size <= der.length);
    nodes.push({ tag, body: der.subarray(i, i + size) });
    i += size;
  }
  return nodes;
}

function extension(cert: X509Certificate, oid: string) {
  const [certificate] = children(cert.raw);
  const [tbs] = children(certificate.body);
  const extensions = children(tbs.body).find((node) => node.tag === 0xa3);
  requireReceipt(certificate.tag === 0x30 && tbs.tag === 0x30 && extensions);
  const [list] = children(extensions.body);
  requireReceipt(list.tag === 0x30);
  return children(list.body).some((entry) => {
    const [id] = children(entry.body);
    return entry.tag === 0x30 && id.tag === 6 && Buffer.from(id.body).toString('hex') === oid;
  });
}

function milliseconds(value: unknown): number {
  requireReceipt(typeof value === 'number' && Number.isSafeInteger(value) && value > 0);
  return value;
}

// Follow Apple’s SignedDataVerifier trust policy for offline signatures.
// https://github.com/apple/app-store-server-library-node/blob/main/jws_verification.ts
// Only accept JWS from a fresh server API request. Offline chain checks use
// the signed date because historical transactions may predate a key rotation.
async function applePayload(jws: unknown, environment: 'Production' | 'Sandbox') {
  try {
    requireReceipt(typeof jws === 'string' && jws.length < 64_000);
    const parts = jws.split('.');
    requireReceipt(parts.length === 3 && parts.every((part) => /^[\w-]+$/.test(part)));
    const [header, body, signature] = parts;
    const parse = (part: string) => object(JSON.parse(Buffer.from(part, 'base64url').toString('utf8')));
    const { alg, x5c, crit } = parse(header);
    requireReceipt(alg === 'ES256' && !crit && Array.isArray(x5c) && x5c.length === 3);
    const [leaf, ca, root] = x5c.map((der) => {
      requireReceipt(typeof der === 'string');
      return new X509Certificate(Buffer.from(der, 'base64'));
    });
    requireReceipt(root.fingerprint256.replaceAll(':', '').toLowerCase() === APPLE_ROOT);
    requireReceipt(
      root.ca &&
        ca.ca &&
        !leaf.ca &&
        ca.checkIssued(root) &&
        ca.verify(root.publicKey) &&
        leaf.checkIssued(ca) &&
        leaf.verify(ca.publicKey),
    );
    // Apple's receipt-signing leaf and Worldwide Developer Relations CA.
    requireReceipt(extension(leaf, '2a864886f76364060b01') && extension(ca, '2a864886f76364060201'));
    const key = await crypto.subtle.importKey(
      'spki',
      leaf.publicKey.export({ type: 'spki', format: 'der' }),
      { name: 'ECDSA', namedCurve: 'P-256' },
      false,
      ['verify'],
    );
    const valid = await crypto.subtle.verify(
      { name: 'ECDSA', hash: 'SHA-256' },
      key,
      Buffer.from(signature, 'base64url'),
      Buffer.from(header + '.' + body),
    );
    requireReceipt(valid);
    const data = parse(body);
    const at = milliseconds(data.signedDate);
    requireReceipt(
      at <= Date.now() + 60_000 &&
        [root, ca, leaf].every((cert) => Date.parse(cert.validFrom) <= at && at <= Date.parse(cert.validTo)),
    );
    requireReceipt(data.environment === environment);
    return data;
  } catch {
    throw new BillingError(INVALID);
  }
}

function transaction(data: Record<string, unknown>, accountId: string) {
  requireReceipt(
    data.bundleId === APP &&
      data.type === 'Auto-Renewable Subscription' &&
      data.inAppOwnershipType === 'PURCHASED',
  );
  boundTo(data.appAccountToken, accountId);
  requireReceipt(
    typeof data.originalTransactionId === 'string' && TRANSACTION.test(data.originalTransactionId),
  );
  requireReceipt(typeof data.transactionId === 'string' && TRANSACTION.test(data.transactionId));
  requireReceipt(milliseconds(data.purchaseDate) <= Date.now());
  return { productId: product(data.productId), original: data.originalTransactionId };
}

async function apple(env: BillingEnv, accountId: string, reference: string, savedTest?: boolean) {
  requireReceipt(TRANSACTION.test(reference));
  if (!env.APPLE_ISSUER_ID || !env.APPLE_KEY_ID) throw new BillingError(UNAVAILABLE);
  const token = await jwt(
    env.APPLE_PRIVATE_KEY,
    'ES256',
    { iss: env.APPLE_ISSUER_ID, aud: 'appstoreconnect-v1', bid: APP },
    env.APPLE_KEY_ID,
  );

  // A subscription lookup may return *other* subscriptions for this Apple ID.
  // Resolve the exact submitted transaction first, then follow only its chain.
  // Before the first release Apple can deny production API access (401).
  // After release the normal miss is TransactionIdNotFoundError (4040010).
  // Only a new review lookup can retry. Stored orders stay in their own environment.
  // https://developer.apple.com/forums/thread/806452
  // https://developer.apple.com/documentation/appstoreserverapi
  const path = '/transactions/' + reference;
  const headers = { Authorization: 'Bearer ' + token };
  let host = savedTest ? APPLE_SANDBOX : APPLE;
  let lookup = await request(host + path, { headers });
  if (savedTest === undefined && reviewAccount(env, 'apple') === accountId.toLowerCase()) {
    const error = lookup.status === 404 ? await lookup.json<{ errorCode?: number }>().catch(() => null) : null;
    if (lookup.status === 401 || error?.errorCode === 4040010) {
      host = APPLE_SANDBOX;
      lookup = await request(host + path, { headers });
    }
  }
  const environment = host === APPLE_SANDBOX ? 'Sandbox' : 'Production';
  const submitted = await applePayload((await checkedResponse(lookup)).signedTransactionInfo, environment);
  const initial = transaction(submitted, accountId);
  requireReceipt(submitted.transactionId === reference);
  const response = await get(host + '/subscriptions/' + initial.original, token);
  requireReceipt(
    response.environment === environment && response.bundleId === APP && Array.isArray(response.data),
  );
  const matches = response.data.flatMap((value) => {
    const entries = object(value).lastTransactions;
    requireReceipt(Array.isArray(entries));
    return entries.map(object).filter((entry) => entry.originalTransactionId === initial.original);
  });
  requireReceipt(matches.length === 1);
  const item = matches[0];
  const latest = await applePayload(item.signedTransactionInfo, environment);
  const current = transaction(latest, accountId);
  requireReceipt(current.original === initial.original);
  let expiresAt = milliseconds(latest.expiresDate);
  let status: Status;
  if (
    item.status === 5 ||
    latest.revocationDate != null ||
    latest.revocationReason != null ||
    latest.revocationType != null ||
    latest.isUpgraded === true
  )
    status = 'revoked';
  else if (item.status === 1) status = 'active';
  else if (item.status === 2) status = 'expired';
  else if (item.status === 3) status = 'on_hold';
  else if (item.status === 4) {
    const renewal = await applePayload(item.signedRenewalInfo, environment);
    requireReceipt(
      renewal.originalTransactionId === current.original && renewal.productId === current.productId,
    );
    if (renewal.appAccountToken != null) boundTo(renewal.appAccountToken, accountId);
    expiresAt = milliseconds(renewal.gracePeriodExpiresDate);
    status = 'grace';
  } else throw new BillingError(INVALID);
  return entitlement('apple', current.productId, current.original, expiresAt, status, environment === 'Sandbox');
}

async function googleAccess(env: BillingEnv) {
  if (!env.GOOGLE_SERVICE_ACCOUNT_EMAIL) throw new BillingError(UNAVAILABLE);
  const assertion = await jwt(env.GOOGLE_PRIVATE_KEY, 'RS256', {
    iss: env.GOOGLE_SERVICE_ACCOUNT_EMAIL,
    aud: OAUTH,
    scope: 'https://www.googleapis.com/auth/androidpublisher',
  });
  const response = await request(OAUTH, {
    method: 'POST',
    body: new URLSearchParams({ grant_type: 'urn:ietf:params:oauth:grant-type:jwt-bearer', assertion }),
  });
  if (!response.ok) throw new BillingError(UNAVAILABLE);
  const token = (await response.json()) as { access_token?: unknown };
  if (!token || typeof token.access_token !== 'string' || !token.access_token)
    throw new BillingError(UNAVAILABLE);
  return token.access_token;
}

function purchaseToken(value: unknown): string {
  requireReceipt(typeof value === 'string' && /^[A-Za-z0-9][A-Za-z0-9._~+/=-]{0,4095}$/.test(value));
  return value;
}

const subscriptionURL = (token: string) =>
  PLAY + '/purchases/subscriptionsv2/tokens/' + encodeURIComponent(token);
const ACKNOWLEDGED = 'ACKNOWLEDGEMENT_STATE_ACKNOWLEDGED';
const ACK_PENDING = 'ACKNOWLEDGEMENT_STATE_PENDING';

function googleStatus(state: unknown): Status {
  switch (state) {
    case 'SUBSCRIPTION_STATE_ACTIVE':
      return 'active';
    case 'SUBSCRIPTION_STATE_IN_GRACE_PERIOD':
      return 'grace';
    case 'SUBSCRIPTION_STATE_CANCELED':
      return 'canceled';
    case 'SUBSCRIPTION_STATE_PENDING':
      return 'pending';
    case 'SUBSCRIPTION_STATE_PAUSED':
      return 'paused';
    case 'SUBSCRIPTION_STATE_ON_HOLD':
      return 'on_hold';
    case 'SUBSCRIPTION_STATE_EXPIRED':
      return 'expired';
    case 'SUBSCRIPTION_STATE_PENDING_PURCHASE_CANCELED':
      return 'revoked';
    default:
      throw new BillingError(INVALID);
  }
}

// Play sends normalized UTC RFC 3339 with 0, 3, 6 or 9 fractional digits.
function googleTime(value: unknown) {
  requireReceipt(
    typeof value === 'string' && /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.(?:\d{3}){1,3})?Z$/.test(value),
  );
  const time = Date.parse(value);
  requireReceipt(Number.isFinite(time) && new Date(time).toISOString().slice(0, 19) === value.slice(0, 19));
  return time;
}

async function google(env: BillingEnv, accountId: string, reference: string, savedTest?: boolean) {
  const token = purchaseToken(reference);
  // Newly granted Play permissions can propagate unevenly. Refresh OAuth
  // once per verification, only for read requests rejected before validation.
  // A second 401 is an outage, never proof of a valid or expired purchase.
  let access = await googleAccess(env);
  let refreshed = false;
  const read = async (url: string) => {
    const send = () => request(url, { headers: { Authorization: 'Bearer ' + access } });
    let response = await send();
    if (!refreshed && response.status === 401) {
      refreshed = true;
      await response.body?.cancel();
      access = await googleAccess(env);
      response = await send();
    }
    return checkedResponse(response);
  };
  const purchase = await read(subscriptionURL(token));
  const test = Object.hasOwn(purchase, 'testPurchase');
  // A changed environment cannot establish the status of a saved order.
  // Keep its old expiry and checked time until the next successful recheck.
  if (savedTest !== undefined && savedTest !== test) throw new BillingError(UNAVAILABLE);
  if (test) {
    object(purchase.testPurchase);
    requireReceipt(reviewAccount(env, 'google') === accountId.toLowerCase());
  }
  requireReceipt(Array.isArray(purchase.lineItems));
  boundTo(object(purchase.externalAccountIdentifiers).obfuscatedExternalAccountId, accountId);
  let status = googleStatus(purchase.subscriptionState);
  if (
    purchase.canceledStateContext != null &&
    object(purchase.canceledStateContext).replacementCancellation != null
  ) {
    status = 'revoked';
  }
  // A deferred target product may be listed before it has been purchased.
  const items = purchase.lineItems.map(object).filter((line) => PRODUCTS.has(String(line.productId)));
  const owned = items.filter((line) => line.latestSuccessfulOrderId != null);
  const line = owned.length === 1 ? owned[0] : items.length === 1 ? items[0] : undefined;
  requireReceipt(line);
  const id = product(line.productId);
  const expiresAt =
    line.expiryTime == null && (status === 'pending' || status === 'revoked')
      ? 0
      : googleTime(line.expiryTime);
  const result = entitlement('google', id, token, expiresAt, status, test);
  if (!result.active) return result;

  requireReceipt(googleTime(purchase.startTime) <= Date.now());
  requireReceipt(
    purchase.acknowledgementState === ACK_PENDING || purchase.acknowledgementState === ACKNOWLEDGED,
  );
  // Refunds and revocations are distinct in Play. Check the latest *paid*
  // order too, even if the subscription response hasn't expired yet.
  // https://developers.google.com/android-publisher/api-ref/rest/v3/orders
  const orderId = line.latestSuccessfulOrderId;
  requireReceipt(typeof orderId === 'string' && /^[A-Za-z0-9][A-Za-z0-9.-]{0,199}$/.test(orderId));
  const order = await read(PLAY + '/orders/' + encodeURIComponent(orderId));
  requireReceipt(
    order.purchaseToken === token &&
      order.orderId === orderId &&
      Array.isArray(order.lineItems) &&
      order.lineItems.some((entry) => object(entry).productId === id),
  );
  if (['REFUNDED', 'PARTIALLY_REFUNDED', 'PENDING_REFUND', 'CANCELED'].includes(String(order.state))) {
    return entitlement('google', id, token, expiresAt, 'revoked', test);
  }
  requireReceipt(order.state === 'PROCESSED');
  // Network calls may straddle the expiry boundary.
  const verified = entitlement('google', id, token, expiresAt, status, test);
  if (!verified.active) return verified;
  verified.needsAcknowledgement = purchase.acknowledgementState === ACK_PENDING;
  if (purchase.linkedPurchaseToken != null) {
    const replaced = purchaseToken(purchase.linkedPurchaseToken);
    requireReceipt(replaced !== token);
    verified.replacedPurchaseKey = purchaseKey('google', replaced, test);
  }
  return verified;
}

/** Use for first verification and scheduled refresh. accountId is the server's
 * authenticated UUID. savedTest comes only from the authenticated stored key
 * on rechecks. Atomically bind purchaseKey to the owner, retiring replacedPurchaseKey. */
export async function verifySubscription(
  env: BillingEnv,
  accountId: string,
  store: Store,
  reference: string,
  savedTest?: boolean,
): Promise<VerifiedSubscription> {
  return guarded(async () => {
    requireReceipt(
      typeof accountId === 'string' &&
        UUID.test(accountId) &&
        accountId !== '00000000-0000-0000-0000-000000000000' &&
        typeof reference === 'string',
    );
    if (savedTest) requireReceipt(reviewAccount(env, store) === accountId.toLowerCase());
    if (store === 'apple') return apple(env, accountId, reference, savedTest);
    if (store === 'google') return google(env, accountId, reference, savedTest);
    throw new BillingError(INVALID);
  });
}

/** Call only after persisting an active, verified purchase. If the app or a
 * competing worker raced us, only Play itself can confirm prior acknowledgment. */
export async function acknowledgeGoogle(
  env: BillingEnv,
  productId: string,
  reference: string,
): Promise<void> {
  return guarded(async () => {
    const token = purchaseToken(reference);
    const url =
      PLAY +
      '/purchases/subscriptions/' +
      product(productId) +
      '/tokens/' +
      encodeURIComponent(token) +
      ':acknowledge';
    const access = await googleAccess(env);
    const response = await request(url, {
      method: 'POST',
      headers: { Authorization: 'Bearer ' + access, 'Content-Type': 'application/json' },
      body: '{}',
    });
    if (response.ok) return;
    if (response.status === 409 || response.status === 400) {
      const purchase = await get(subscriptionURL(token), access);
      if (
        purchase.acknowledgementState === ACKNOWLEDGED &&
        Array.isArray(purchase.lineItems) &&
        purchase.lineItems.some((entry) => object(entry).productId === productId)
      )
        return;
    }
    throw new BillingError(UNAVAILABLE);
  });
}
