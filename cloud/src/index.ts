import { bearer, check, Fault, fields, identity, limit } from './common.ts';
import type { Body, Env } from './common.ts';
import { emailEnabled, enter, removeAccount, sendCode } from './auth.ts';
import { command, link, me, pair, sync, submitGoal } from './relay.ts';
import { BillingError } from './billing.ts';
import type { Store } from './billing.ts';
import { billingReady, renew, verify } from './subscriptions.ts';
import { page } from './pages.ts';

async function read(request: Request): Promise<Body> {
  check(request.headers.get('content-type')?.split(';')[0].trim().toLowerCase() === 'application/json');
  const reader = request.body?.getReader();
  check(reader);
  const buf = new Uint8Array(8192);
  let n = 0;
  while (true) {
    const chunk = await reader.read();
    if (chunk.done) break;
    check(n + chunk.value.length <= buf.length, 'too_large', 413);
    buf.set(chunk.value, n);
    n += chunk.value.length;
  }
  let obj;
  try {
    obj = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(buf.subarray(0, n)));
  } catch {
    throw new Fault(400, 'invalid_request');
  }
  check(obj && typeof obj === 'object' && !Array.isArray(obj));
  return obj;
}

async function api(req: Request, path: string, env: Env, store?: Store) {
  const db = env.DB;
  const method = req.method;
  if (method === 'GET' && path === '/v1/config') {
    // Existing free builds do not specify a store. Keep their paywall off.
    return {
      // Older clients keep their existing configuration shape. No
      // capability is advertised until the relay is explicitly enabled.
      ...(store && env.ENABLE_PROJECT_REQUESTS === 'true' ? { projectRequests: true } : {}),
      recovery: env.ALLOW_RECOVERY === 'true',
      email: emailEnabled(env),
      billing: store !== undefined && billingReady(env, store),
    };
  }
  if (method === 'POST') {
    const data = await read(req);
    if (path.startsWith('/v1/auth/') || path === '/v1/bridge/link' || path === '/v1/delete') {
      const ip = req.headers.get('cf-connecting-ip') ?? 'local';
      await limit(env, 'login:' + ip, 300, 30);
      switch (path) {
        case '/v1/auth/start':
          return sendCode(env, data);
        case '/v1/auth/register':
        case '/v1/auth/recover':
        case '/v1/auth/verify':
          return enter(env, path.slice('/v1/auth/'.length), data);
        case '/v1/bridge/link':
          return link(env, data);
        case '/v1/delete':
          return removeAccount(env, data);
        default:
          throw new Fault(404, 'not_found');
      }
    }
    const token = await bearer(req);
    if (path === '/v1/bridge/sync') return sync(env, token, data);
    if (path === '/v1/bridge/unlink') {
      fields(data);
      await db.prepare('DELETE FROM devices WHERE token_hash=?').bind(token).run();
      return { ok: true };
    }
    const user = await identity(env, token);
    if (path === '/v1/pair') return pair(env, user, data);
    if (path === '/v1/logout') {
      fields(data);
      await db.prepare('DELETE FROM sessions WHERE token_hash=?').bind(token).run();
      return { ok: true };
    }
    if (path === '/v1/billing/verify') {
      await limit(env, 'verify:' + user.id, 300, 10);
      return verify(env, user, data);
    }
    const inbox = /^\/v1\/devices\/([0-9a-f-]{36})\/goals$/.exec(path);
    if (inbox) return submitGoal(env, user, inbox[1], data);
    const target = /^\/v1\/devices\/([0-9a-f-]{36})\/command$/.exec(path);
    if (target) return command(env, user, target[1], data);
  }
  if (method === 'GET' && path === '/v1/me') return me(env, await identity(env, await bearer(req)));
  if (method === 'DELETE') {
    const user = await identity(env, await bearer(req));
    if (path === '/v1/account') return removeAccount(env, await read(req), user);
    const target = /^\/v1\/devices\/([0-9a-f-]{36})$/.exec(path);
    if (target) {
      const removed = await db
        .prepare('DELETE FROM devices WHERE id=? AND owner=? RETURNING id')
        .bind(target[1], user.id)
        .first();
      check(removed, 'not_found', 404);
      return { ok: true };
    }
  }
  throw new Fault(404, 'not_found');
}

function json(data: unknown, status = 200) {
  return Response.json(data, {
    status,
    headers: {
      'Cache-Control': 'no-store',
      'X-Content-Type-Options': 'nosniff',
      'Referrer-Policy': 'no-referrer',
    },
  });
}

export default {
  async fetch(request: Request, env: Env) {
    try {
      const url = new URL(request.url);
      check(url.protocol === 'https:' || ['127.0.0.1', 'localhost', '[::1]'].includes(url.hostname));
      let store: Store | undefined;
      if (url.search) {
        check(request.method === 'GET' && url.pathname === '/v1/config');
        check(url.search === '?store=apple' || url.search === '?store=google');
        store = url.search === '?store=apple' ? 'apple' : 'google';
      }
      const origin = request.headers.get('origin');
      check(!origin || origin === url.origin, 'forbidden', 403);
      if ((request.method === 'GET' || request.method === 'HEAD') && !url.pathname.startsWith('/v1/')) {
        // Link checkers use HEAD for store listings. Keep the same public
        // paths and headers as GET without forwarding HEAD to account APIs.
        const response = url.pathname === '/health' ? json({ ok: true }) : page(url.pathname, emailEnabled(env));
        return request.method === 'HEAD' ? new Response(null, response) : response;
      }
      return json(await api(request, url.pathname, env, store));
    } catch (e) {
      if (e instanceof Fault) return json({ error: e.message }, e.status);
      if (e instanceof BillingError) return json({ error: e.code }, e.status);
      // Do not log request data, SQL parameters, store replies or credentials.
      return json({ error: 'unavailable' }, 503);
    }
  },

  async scheduled(_event: ScheduledController, env: Env) {
    const db = env.DB;
    await db.batch([
      ...['sessions', 'attempts', 'otp', 'pairs'].map((table) =>
        db.prepare('DELETE FROM ' + table + ' WHERE expires<=unixepoch()'),
      ),
      db.prepare(`UPDATE devices SET goal_box=NULL,goal_result='expired'
        WHERE goal_box IS NOT NULL AND goal_deadline<=unixepoch()`),
      db.prepare(`DELETE FROM devices WHERE last_seen<=unixepoch()-86400
        OR (last_seen IS NULL AND linked<=unixepoch()-300)`),
    ]);
    await renew(env);
  },
};
