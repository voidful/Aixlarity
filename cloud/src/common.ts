import { reviewAccount, type BillingEnv } from './billing.ts';

export interface Env extends BillingEnv {
  DB: D1Database;
  ALLOW_RECOVERY?: string;
  ENABLE_PROJECT_REQUESTS?: string;
  OTP_SECRET?: string;
  RECEIPT_KEY?: string;
  EMAIL_FROM?: string;
  EMAIL?: { send(value: { from: string; to: string; subject: string; text: string }): Promise<unknown> };
}

export type Body = Record<string, unknown>;
export type Member = { id: string; email: string | null; expiresAt: number | null };
export const now = () => Math.floor(Date.now() / 1000);
export const DAY = 86400;
export const encoder = new TextEncoder();
export const bytes = (n: number) => crypto.getRandomValues(new Uint8Array(n));
export function b64(a: Uint8Array) {
  return btoa(String.fromCharCode(...a))
    .replaceAll('+', '-')
    .replaceAll('/', '_')
    .replaceAll('=', '');
}
export const randomToken = () => b64(bytes(32));
export async function hash(value: string) {
  return b64(new Uint8Array(await crypto.subtle.digest('SHA-256', encoder.encode(value))));
}

export class Fault extends Error {
  status: number;
  constructor(status: number, code: string) {
    super(code);
    this.status = status;
  }
}
export function check(test: unknown, code = 'invalid_request', status = 400): asserts test {
  if (!test) throw new Fault(status, code);
}
export function fields(body: Body, ...allowed: string[]) {
  check(Object.keys(body).every((k) => allowed.includes(k)));
}
export function str(value: unknown, max = 255) {
  check(typeof value === 'string' && value.length > 0 && value.length <= max);
  return value;
}

export function bearer(request: Request) {
  const match = /^Bearer ([A-Za-z0-9_-]{43})$/.exec(request.headers.get('authorization') ?? '');
  check(match, 'unauthorized', 401);
  return hash(match[1]);
}

// Use a short-lived pseudonymous bucket. No client-provided forwarding
// headers. A write with a conditional update keeps concurrent attempts bounded.
export async function limit(env: Env, key: string, window: number, max: number) {
  const t = now();
  const expiry = (Math.floor(t / window) + 1) * window;
  const res = await env.DB.prepare(
    `INSERT INTO attempts VALUES (?,1,?)
    ON CONFLICT(key) DO UPDATE SET hits=hits+1 WHERE hits<? RETURNING hits`,
  )
    .bind(await hash(expiry + ':' + key), expiry, max)
    .first();
  check(res, 'rate_limited', 429);
}

// Re-evaluate review eligibility even between scheduled checks. Removing a
// review ID disables test access immediately without affecting paid orders.
// Bind these two values at each occurrence of memberColumns in a query.
export const reviewAccounts = (env: Env) => [reviewAccount(env, 'apple'), reviewAccount(env, 'google')];
export const memberColumns = `a.id, a.email,
  (SELECT MAX(s.expires) FROM subscriptions s WHERE s.owner=a.id AND s.active=1
    AND (s.purchase_key NOT LIKE '%:test:%' OR s.owner=CASE s.store WHEN 'apple' THEN ? WHEN 'google' THEN ? END)
    AND s.superseded=0 AND s.checked>unixepoch()-43200 AND s.expires>unixepoch()) AS expiresAt`;
export const account = (m: Member) => ({
  id: m.id,
  email: m.email,
  expiresAt: m.expiresAt,
  pro: m.expiresAt !== null,
});
export async function identity(env: Env, session: string) {
  const member = await env.DB.prepare(
    `SELECT ${memberColumns} FROM accounts a
    JOIN sessions ON sessions.owner=a.id WHERE sessions.token_hash=? AND sessions.expires>unixepoch()`,
  )
    .bind(...reviewAccounts(env), session)
    .first<Member>();
  check(member, 'unauthorized', 401);
  return member;
}
