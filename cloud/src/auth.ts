import {
  account,
  b64,
  bytes,
  check,
  DAY,
  encoder,
  fields,
  hash,
  identity,
  limit,
  now,
  randomToken,
  str,
} from './common.ts';
import type { Body, Env, Member } from './common.ts';

export const emailEnabled = (env: Env) =>
  !!(env.EMAIL && env.EMAIL_FROM && env.OTP_SECRET && env.OTP_SECRET.length >= 32);
function address(raw: unknown) {
  const email = str(raw, 254).trim().toLowerCase();
  check(
    /^[a-z0-9._+%-]{1,64}@[a-z0-9.-]+\.[a-z]{2,63}$/.test(email) && !email.includes('..'),
    'invalid_email',
  );
  return email;
}

async function otpHash(env: Env, email: string, code: string) {
  check(emailEnabled(env), 'unavailable', 503);
  const key = await crypto.subtle.importKey(
    'raw',
    encoder.encode(env.OTP_SECRET),
    { name: 'HMAC', hash: 'SHA-256' },
    false,
    ['sign'],
  );
  return b64(new Uint8Array(await crypto.subtle.sign('HMAC', key, encoder.encode(email + '\n' + code))));
}

export async function sendCode(env: Env, body: Body) {
  check(emailEnabled(env), 'unavailable', 503);
  fields(body, 'email');
  const email = address(body.email);
  await limit(env, 'send:' + email, 60, 1);
  await limit(env, 'daily:' + email, DAY, 10);
  await limit(env, 'outbound', DAY, 95);
  let n: number;
  do {
    n = crypto.getRandomValues(new Uint32Array(1))[0];
  } while (n >= 4294000000);
  const code = (n % 1000000).toString().padStart(6, '0');
  const digest = await otpHash(env, email, code);
  await env.DB.prepare('INSERT OR REPLACE INTO otp VALUES (?,?,?,0)')
    .bind(email, digest, now() + 600)
    .run();
  try {
    await env.EMAIL!.send({
      to: email,
      from: env.EMAIL_FROM!,
      subject: 'Aixlarity 驗證碼 · Verification code',
      text: `Aixlarity · ${code}\n\n10 分鐘內有效，可用於登入或刪除帳號。請勿轉交他人。若非本人操作，請忽略。\nValid for 10 minutes to sign in or delete your account. Never share this code. Ignore it if you did not request it.`,
    });
  } catch {
    await env.DB.prepare('DELETE FROM otp WHERE email=? AND digest=?').bind(email, digest).run();
    check(false, 'unavailable', 503);
  }
  return { ok: true };
}

async function consume(env: Env, email: string, code: unknown) {
  check(typeof code === 'string' && /^\d{6}$/.test(code), 'invalid_code');
  const digest = await otpHash(env, email, code);
  // One D1 transaction. No two verification attempts can consume one code.
  const [, result] = await env.DB.batch([
    env.DB.prepare('UPDATE otp SET attempts=attempts+1 WHERE email=? AND digest<>? AND attempts<5').bind(
      email,
      digest,
    ),
    env.DB.prepare(
      'DELETE FROM otp WHERE email=? AND digest=? AND expires>unixepoch() AND attempts<5 RETURNING email',
    ).bind(email, digest),
  ]);
  check(result.results.length === 1, 'invalid_code', 400);
}

function recovery(raw: unknown) {
  check(typeof raw === 'string' && /^[a-zA-Z0-9_-]{43}$/.test(raw), 'invalid_code');
  return hash('recover:' + raw);
}

export async function enter(env: Env, mode: string, body: Body) {
  const db = env.DB;
  let memberId: string;
  let secret: string | undefined;
  if (mode === 'register') {
    fields(body);
    check(env.ALLOW_RECOVERY === 'true', 'unavailable', 503);
    await limit(env, 'register', DAY, 500);
    memberId = crypto.randomUUID();
    secret = randomToken();
    await db
      .prepare('INSERT INTO accounts(id,recovery_hash,created) VALUES (?,?,?)')
      .bind(memberId, await recovery(secret), now())
      .run();
  } else if (mode === 'recover') {
    fields(body, 'recovery');
    const member = await db
      .prepare('SELECT id FROM accounts WHERE recovery_hash=?')
      .bind(await recovery(body.recovery))
      .first<{ id: string }>();
    check(member, 'invalid_code', 400);
    memberId = member.id;
  } else {
    fields(body, 'email', 'code');
    const email = address(body.email);
    await consume(env, email, body.code);
    const member = await db
      .prepare(
        'INSERT INTO accounts(id,email,created) VALUES (?,?,?) ON CONFLICT(email) DO UPDATE SET email=excluded.email RETURNING id',
      )
      .bind(crypto.randomUUID(), email, now())
      .first<{ id: string }>();
    check(member, 'unavailable', 503);
    memberId = member.id;
  }
  const token = randomToken();
  const session = await hash(token);
  await db
    .prepare('INSERT INTO sessions VALUES (?,?,?)')
    .bind(session, memberId, now() + 30 * DAY)
    .run();
  return { token, recovery: secret, account: account(await identity(env, session)) };
}

export async function removeAccount(env: Env, body: Body, member?: Member) {
  // Web deletion works without a prior phone session. In-app requests are
  // additionally bound to the exact account of the signed-in user.
  let result;
  if (member ? member.email !== null : 'email' in body) {
    fields(body, ...(member ? ['code'] : ['email', 'code']));
    const email = member?.email ?? address(body.email);
    await consume(env, email, body.code);
    result = await env.DB.prepare('DELETE FROM accounts WHERE email=? AND (? IS NULL OR id=?) RETURNING id')
      .bind(email, member?.id ?? null, member?.id ?? null)
      .first();
  } else {
    fields(body, 'recovery');
    result = await env.DB.prepare(
      'DELETE FROM accounts WHERE recovery_hash=? AND (? IS NULL OR id=?) RETURNING id',
    )
      .bind(await recovery(body.recovery), member?.id ?? null, member?.id ?? null)
      .first();
  }
  check(result, 'invalid_code', 400);
  return { ok: true };
}
