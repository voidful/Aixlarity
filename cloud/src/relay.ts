import {
  account,
  bytes,
  check,
  fields,
  hash,
  limit,
  memberColumns,
  now,
  randomToken,
  reviewAccounts,
  str,
} from './common.ts';
import type { Body, Env, Member } from './common.ts';

const states = new Set([
  'draft',
  'planning',
  'running',
  'finishing',
  'stopping',
  'needs_you',
  'interrupted',
  'paused',
  'stopped',
  'finished',
  'accepted',
]);
const ONLINE = 35;
const counters = ['total', 'integrated', 'working', 'waiting', 'blocked', 'needs', 'workers'];
const dispatchReasons = [
  'ready',
  'prerequisite',
  'check_dependency',
  'held',
  'draining',
  'planning',
  'workers',
  'provider_capacity',
  'cooldown',
  'quota',
  'budget',
  'overlap',
];
const alphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';

function object(v: unknown): Body {
  check(v && typeof v === 'object' && !Array.isArray(v));
  return v as Body;
}
function integer(v: unknown, max = Number.MAX_SAFE_INTEGER) {
  check(typeof v === 'number' && Number.isSafeInteger(v) && v >= 0 && v <= max);
  return v;
}
function amount(v: unknown) {
  check(typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= 1e12);
  return v;
}
function status(value: unknown) {
  const s = object(value);
  // Fail closed on new fields like prompts and diffs, even if the desktop
  // accidentally serializes one. This is all we retain from the desktop.
  fields(s, 'sequence', 'state', 'running', ...counters, 'spentUsd', 'budgetUsd', 'dispatch');
  check(typeof s.running === 'boolean' && states.has(str(s.state)));
  for (const key of counters) integer(s[key], 1_000_000);
  const unfinished = integer(s.total) - integer(s.integrated);
  check(unfinished >= 0);
  if (s.dispatch !== undefined) {
    // One reason at most per unfinished ticket. Keep both keys and values
    // closed so ticket IDs, provider names and explanations stay on desktop.
    const dispatch = object(s.dispatch);
    fields(dispatch, ...dispatchReasons);
    let counted = 0;
    for (const count of Object.values(dispatch)) counted += integer(count, unfinished);
    check(counted <= unfinished);
  }
  amount(s.spentUsd);
  if (s.budgetUsd !== null) amount(s.budgetUsd);
  return {
    idle: !s.running && (['accepted', 'finished', 'stopped'].includes(str(s.state)) ||
      (s.state === 'draft' && s.total === 0 && s.workers === 0)),
    sequence: integer(s.sequence),
    payload: JSON.stringify(s),
    progress: JSON.stringify({ total: s.total, integrated: s.integrated }),
  };
}

export async function pair(env: Env, m: Member, body: Body) {
  fields(body);
  await limit(env, 'pair:' + m.id, 300, 12);
  const count = await env.DB.prepare('SELECT count(*) AS n FROM devices WHERE owner=?')
    .bind(m.id)
    .first<{ n: number }>();
  check(count && count.n < (account(m).pro ? 5 : 1), 'device_limit', 409);
  const code = Array.from(bytes(10), (x) => alphabet[x % 32]).join('');
  const expiresAt = now() + 300;
  await env.DB.prepare('INSERT OR REPLACE INTO pairs VALUES (?,?,?)')
    .bind(m.id, await hash('pair:' + code), expiresAt)
    .run();
  return { code, expiresAt };
}

export async function link(env: Env, body: Body) {
  fields(body, 'code', 'label', 'allowResume', 'goalTag');
  // A public key identifier lets the sending phone find its local secret.
  // Neither the secret nor a project identifier is part of this request.
  const tag = body.goalTag === undefined ? null : str(body.goalTag);
  check(tag === null || /^[A-Za-z0-9_-]{22}$/.test(tag));
  check(tag === null || env.ENABLE_PROJECT_REQUESTS === 'true', 'unavailable', 503);
  const code = str(body.code, 10);
  check(/^[A-Z2-9]{10}$/.test(code), 'invalid_code');
  const label = str(body.label, 160);
  check([...label].length <= 40 && label.trim() === label && /^[\p{L}\p{N} ._-]+$/u.test(label));
  check(typeof body.allowResume === 'boolean');
  const key = await hash('pair:' + code);
  const id = crypto.randomUUID();
  const token = randomToken();
  // Redeem and consume in the same transaction. A second caller cannot
  // exchange the same code, even with two simultaneous link requests.
  const [added, removed, who] = await env.DB.batch([
    env.DB.prepare(
      `INSERT INTO devices(id,owner,token_hash,label,allow_resume,linked,goal_tag)
      SELECT ?,p.owner,?,?,?,unixepoch(),? FROM pairs p JOIN (SELECT ${memberColumns} FROM accounts a) m ON m.id=p.owner
      WHERE p.code_hash=? AND p.expires>unixepoch() AND (? IS NULL OR m.expiresAt IS NOT NULL) AND
      (SELECT count(*) FROM devices WHERE owner=p.owner)<CASE WHEN m.expiresAt IS NULL THEN 1 ELSE 5 END RETURNING id`,
    ).bind(id, await hash(token), label, +body.allowResume, tag, ...reviewAccounts(env), key, tag),
    env.DB.prepare('DELETE FROM pairs WHERE code_hash=? AND expires>unixepoch() RETURNING owner').bind(key),
    env.DB.prepare('SELECT a.id,a.email FROM accounts a JOIN devices d ON a.id=d.owner WHERE d.id=?').bind(
      id,
    ),
  ]);
  check(removed.results.length, 'invalid_code');
  check(added.results.length, 'device_limit', 409);
  const owner = who.results[0] as Member;
  return { id, token, owner: owner.email ?? '#' + owner.id };
}

type Device = {
  id: string;
  label: string;
  allow_resume: number;
  last_seen: number | null;
  snapshot: string | null;
  command_id: string | null;
  action: string | null;
  expected: number | null;
  deadline: number | null;
  result: string | null;
  goal_tag: string | null;
  can_receive: number;
  goal_nonce: string | null;
  goal_box: string | null;
  goal_deadline: number | null;
  goal_sequence: number | null;
  goal_result: string | null;
};

// Bind the same store-specific review accounts as identity(). A command can
// sit in the queue across expiry, a refund or a change in review access.
const proOwner = `EXISTS (
  SELECT 1 FROM (SELECT ${memberColumns} FROM accounts a WHERE a.id=devices.owner)
  WHERE expiresAt IS NOT NULL
)`;

export async function sync(env: Env, tokenHash: string, body: Body) {
  fields(body, 'status', 'ack', 'canReceive', 'goalAck');
  check(body.canReceive === undefined || typeof body.canReceive === 'boolean');
  const receipt = body.goalAck === undefined ? null : object(body.goalAck);
  if (receipt) {
    fields(receipt, 'nonce', 'result');
    check(/^[A-Za-z0-9_-]{16}$/.test(str(receipt.nonce)));
    check(['applied', 'denied', 'failed', 'stale'].includes(str(receipt.result)));
  }
  const { sequence, payload, progress, idle } = status(body.status);
  const accept = env.ENABLE_PROJECT_REQUESTS === 'true' && body.canReceive === true && idle;
  const ack = body.ack === undefined ? null : object(body.ack);
  if (ack) {
    fields(ack, 'id', 'result');
    check(
      /^[0-9a-f-]{36}$/.test(str(ack.id)) &&
        ['applied', 'denied', 'stale', 'failed'].includes(str(ack.result)),
    );
  }
  // Apply the receipt before comparing sequences. A successful pause
  // itself advances the sequence. An old receipt cannot clear a new task.
  const [updated, owner] = await env.DB.batch([
    env.DB.prepare(
      `UPDATE devices SET snapshot=CASE WHEN ${proOwner} THEN ? ELSE ? END,seq=?,last_seen=unixepoch(),
      result=CASE WHEN result='pending' THEN CASE
        WHEN command_id=? THEN ? WHEN deadline<=unixepoch() THEN 'expired'
        WHEN NOT ${proOwner} THEN 'denied'
        WHEN expected<>? THEN 'stale' ELSE result END ELSE result END
      ,can_receive=CASE WHEN goal_tag IS NOT NULL THEN ? ELSE 0 END,
      goal_result=CASE WHEN goal_result='pending' THEN CASE
        WHEN goal_nonce=? THEN ? WHEN goal_deadline<=unixepoch() THEN 'expired'
        WHEN NOT ${proOwner} THEN 'denied'
        WHEN goal_sequence<>? OR ?=0 THEN 'stale' ELSE 'pending' END ELSE goal_result END
      WHERE token_hash=? AND (seq IS NULL OR seq<=?)
        AND (last_seen>unixepoch()-86400 OR (last_seen IS NULL AND linked>unixepoch()-300))
      RETURNING command_id,action,expected,deadline,result,goal_nonce,goal_sequence,goal_box,goal_deadline,goal_result`,
    ).bind(...reviewAccounts(env), payload, progress, sequence, ack?.id ?? null, ack?.result ?? null,
      ...reviewAccounts(env), sequence, +accept, receipt?.nonce ?? null, receipt?.result ?? null,
      ...reviewAccounts(env), sequence, +accept, tokenHash, sequence),
    env.DB.prepare(
      `SELECT ${memberColumns} FROM accounts a JOIN devices d ON a.id=d.owner WHERE d.token_hash=?`,
    ).bind(...reviewAccounts(env), tokenHash),
    // Acknowledgement, expiry, downgrade or a changed snapshot drops the
    // ciphertext in the same transaction. A lost response can be retried
    // with the same nonce until the short deadline.
    env.DB.prepare(`UPDATE devices SET goal_box=NULL WHERE token_hash=? AND goal_box IS NOT NULL
      AND goal_result<>'pending'`).bind(tokenHash),
  ]);
  const d = updated.results[0] as Device;
  check(d && owner.results.length, 'unauthorized', 401);
  const pro = (owner.results[0] as Member).expiresAt !== null;
  return {
    pro,
    ...(pro && d.goal_result === 'pending' && d.goal_box && d.goal_deadline! > now() ? {
      goal: { nonce: d.goal_nonce, box: d.goal_box, sequence: d.goal_sequence, expiresAt: d.goal_deadline },
    } : {}),
    command:
      pro && d.result === 'pending'
        ? { id: d.command_id, action: d.action, sequence: d.expected, expiresAt: d.deadline }
        : null,
  };
}

export async function me(env: Env, m: Member) {
  const rows = await env.DB.prepare(
    `SELECT id,label,allow_resume,last_seen,snapshot,action,result,deadline,
     goal_tag,can_receive,goal_nonce,goal_deadline,goal_result FROM devices WHERE owner=? ORDER BY linked,id`,
  )
    .bind(m.id)
    .all<Device>();
  const t = now();
  const pro = m.expiresAt !== null && m.expiresAt > t;
  return {
    account: account(pro ? m : { ...m, expiresAt: null }),
    devices: rows.results.map((d, index) => {
      // Preserve unlinking after a downgrade. A previous Pro snapshot may
      // still be on disk. Project to an allowlist on every read, even then.
      const included = pro || index === 0;
      const snapshot = included && d.snapshot !== null ? JSON.parse(d.snapshot) : null;
      return {
        id: d.id,
        label: d.label,
        included,
        ...(env.ENABLE_PROJECT_REQUESTS === 'true' && pro && d.goal_tag ? { inbox: {
          tag: d.goal_tag, ready: !!d.can_receive,
          nonce: d.goal_nonce,
          result: d.goal_result === 'pending' && d.goal_deadline! <= t ? 'expired' : d.goal_result,
        }} : {}),
        allowResume: pro && !!d.allow_resume,
        online: included && d.last_seen !== null && d.last_seen > t - ONLINE,
        lastSeen: included ? d.last_seen : null,
        progress: snapshot ? { total: snapshot.total, integrated: snapshot.integrated } : null,
        status: pro && snapshot?.sequence !== undefined ? snapshot : null,
        command: !pro || !d.action
          ? null
          : { action: d.action, result: d.result === 'pending' && d.deadline! <= t ? 'expired' : d.result },
      };
    }),
  };
}

export async function command(env: Env, m: Member, id: string, body: Body) {
  fields(body, 'action', 'sequence');
  const sequence = integer(body.sequence);
  const action = str(body.action);
  check(['pause', 'resume', 'drain'].includes(action));
  const d = await env.DB.prepare('SELECT snapshot,allow_resume,last_seen FROM devices WHERE owner=? AND id=?')
    .bind(m.id, id)
    .first<Device>();
  check(d, 'not_found', 404);
  check(account(m).pro, 'pro_required', 403);
  check(d.last_seen && d.last_seen > now() - ONLINE && d.snapshot, 'offline', 409);
  const s = JSON.parse(d.snapshot);
  check(s.sequence === sequence, 'stale', 409);
  const allowed =
    action === 'pause'
      ? s.running && ['running', 'finishing', 'needs_you'].includes(s.state)
      : action === 'drain'
        ? s.running && s.state === 'running'
        : d.allow_resume &&
          !s.running &&
          s.state === 'paused' &&
          s.workers > 0 &&
          (s.budgetUsd === null || s.spentUsd < s.budgetUsd);
  check(allowed, 'invalid_state', 409);
  // Do not overwrite a pending instruction or silently rebase an action
  // onto a newer desktop snapshot.
  const changed = await env.DB.prepare(
    `UPDATE devices SET command_id=?,action=?,expected=?,deadline=unixepoch()+35,result='pending'
    WHERE owner=? AND id=? AND seq=? AND snapshot=? AND last_seen>unixepoch()-?
    AND ${proOwner}
    AND (goal_result IS NULL OR goal_result<>'pending' OR goal_deadline<=unixepoch())
    AND (result IS NULL OR result<>'pending' OR deadline<=unixepoch()) RETURNING id`,
  )
    .bind(crypto.randomUUID(), action, sequence, m.id, id, sequence, d.snapshot, ONLINE, ...reviewAccounts(env))
    .first();
  check(changed, 'stale', 409);
  return { ok: true };
}

// This closed shape is the only new surface. There is no path, tool,
// approval, budget or generic RPC argument the phone can supply.
export async function submitGoal(env: Env, m: Member, id: string, body: Body) {
  check(env.ENABLE_PROJECT_REQUESTS === 'true', 'unavailable', 503);
  fields(body, 'nonce', 'box', 'sequence', 'expiresAt');
  check(account(m).pro, 'pro_required', 403);
  const nonce = str(body.nonce);
  const box = str(body.box, 5483); // 4096 UTF-8 bytes and a 16-byte GCM tag
  const sequence = integer(body.sequence), expires = integer(body.expiresAt);
  check(/^[A-Za-z0-9_-]{16}$/.test(nonce));
  check(/^[A-Za-z0-9_-]{24,}$/.test(box) && box.length % 4 !== 1);
  check(expires > now() && expires <= now() + 35, 'stale', 409);
  await limit(env, 'goal:' + m.id, 60, 12);
  const changed = await env.DB.prepare(
    `UPDATE devices SET goal_nonce=?,goal_box=?,goal_sequence=?,goal_deadline=?,goal_result='pending'
      WHERE owner=? AND id=? AND seq=? AND goal_tag IS NOT NULL AND can_receive=1
      AND last_seen>unixepoch()-? AND ? > unixepoch()
      AND (goal_nonce IS NULL OR goal_nonce<>?)
      AND (goal_result IS NULL OR goal_result<>'pending' OR goal_deadline<=unixepoch())
      AND (result IS NULL OR result<>'pending' OR deadline<=unixepoch())
      AND ${proOwner} RETURNING id`,
  ).bind(nonce, box, sequence, expires, m.id, id, sequence, ONLINE, expires, nonce, ...reviewAccounts(env)).first();
  check(changed, 'stale', 409);
  return { ok: true };
}
