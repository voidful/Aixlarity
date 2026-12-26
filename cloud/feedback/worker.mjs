// Dedicated Worker and D1 binding. No mobile secrets, identity, public reads,
// project text, or logging of requests. Keep the offline and online schemas in sync.
import schema from '../../experiments/feedback/feedback.js';

const site = 'https://aixlarity.com';
const submit = '/v1/responses';
const withdraw = '/v1/withdrawals';
const maximum = 2048;
const headers = {
    'Access-Control-Allow-Origin': site,
    'Access-Control-Allow-Methods': 'POST',
    'Access-Control-Allow-Headers': 'Content-Type',
    'Access-Control-Max-Age': '600',
    'Cache-Control': 'no-store',
    'X-Content-Type-Options': 'nosniff',
    'Referrer-Policy': 'no-referrer',
    'Vary': 'Origin',
};

function reply(status, data) {
    if (data) return Response.json(data, { status, headers });
    return new Response(null, { status, headers });
}

// Content-Length is optional. Bound streamed requests before parsing and
// accept only an exact schema, including no duplicate or unexpected fields.
async function read(request) {
    if (!request.body || Number(request.headers.get('Content-Length')) > maximum) return;
    const reader = request.body.getReader();
    const decoder = new TextDecoder('utf-8', { fatal: true });
    let text = '', size = 0;
    try {
        for (;;) {
            const { value, done } = await reader.read();
            if (done) break;
            size += value.byteLength;
            if (size > maximum) {
                await reader.cancel();
                return;
            }
            text += decoder.decode(value, { stream: true });
        }
        return schema.parse(text + decoder.decode());
    } catch {
        return;
    }
}

async function save(env, body) {
    if (Object.keys(body).length !== 3 || body.permission !== 'private-90d-v1' ||
        typeof body.proof !== 'string' || !/^[a-f0-9]{64}$/.test(body.proof)) return reply(400);
    const answer = schema.validate(body.answer);
    if (answer?.schema !== schema.schemaName || answer.source !== 'real') return reply(400);
    // Require an active cleanup alarm before accepting an answer. No user
    // data crosses into the alarm's storage, even on a transient failure.
    const clock = env.EXPIRY.getByName('retention');
    if (!(await clock.fetch('https://internal/arm')).ok) return reply(503);
    const db = env.DB;
    const normalized = JSON.stringify(answer);
    // An uncertain connection can lead to a retry. Only the original answer
    // and proof can confirm that receipt. A retry never extends retention.
    const [added, stored] = await db.batch([
        db.prepare('INSERT INTO responses(code,answer,proof) VALUES(?,?,?) ON CONFLICT DO NOTHING')
            .bind(answer.id, normalized, body.proof),
        db.prepare('SELECT expires, answer = ? AND proof = ? AS matches FROM responses WHERE code = ?')
            .bind(normalized, body.proof, answer.id),
    ]);
    const row = stored.results[0];
    if (!row) return reply(429);
    if (!row.matches || row.expires * 1000 <= Date.now()) return reply(409);
    return reply(added.meta.changes ? 201 : 200, { expires: row.expires });
}

async function remove(db, body) {
    if (Object.keys(body).length !== 1 || typeof body.key !== 'string' ||
        !/^ax1-[0-9a-f]{32}$/.test(body.key)) return reply(400);
    const bytes = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(body.key));
    const proof = Array.from(new Uint8Array(bytes), n => n.toString(16).padStart(2, '0')).join('');
    const result = await db.prepare('DELETE FROM responses WHERE proof = ?').bind(proof).run();
    return reply(result.meta.changes ? 204 : 404);
}

export default {
    async fetch(request, env) {
        const url = new URL(request.url);
        if (url.search || ![submit, withdraw].includes(url.pathname)) return reply(404);
        if (request.headers.get('Origin') !== site) return reply(403);
        if (request.method === 'OPTIONS') {
            return reply(request.headers.get('Access-Control-Request-Method') === 'POST' ? 204 : 405);
        }
        if (request.method !== 'POST') return reply(405);
        if (request.headers.get('Content-Type')?.split(';')[0].trim().toLowerCase() !== 'application/json')
            return reply(415);
        try {
            // Separate per-location pools for submission and withdrawal. No
            // client IP, cookie or account identifier is used as a rate key.
            const { success } = await env.BURST.limit({ key: url.pathname });
            if (!success) return reply(429);
            const body = await read(request);
            if (!body || typeof body !== 'object' || Array.isArray(body)) return reply(400);
            return await (url.pathname === submit ? save(env, body) : remove(env.DB, body));
        } catch {
            // Do not echo database details, input or request headers.
            return reply(503);
        }
    },

};

const hour = 3600000;
const day = 86400000;

// A single private SQLite-backed Durable Object works on Workers Free even
// when account-wide Cron Triggers are all in use. Store just a day boundary
// covering the last possible expiry. No incoming request can set the time.
export class Expiry {
    constructor(state, env) {
        this.storage = state.storage;
        this.db = env.DB;
    }

    async fetch() {
        const now = Date.now();
        const through = (Math.floor(now / day) + 92) * day;
        if (await this.storage.get('through') !== through) await this.storage.put('through', through);
        if (await this.storage.getAlarm() === null) await this.storage.setAlarm(now + hour);
        return new Response(null, { status: 204 });
    }

    async alarm() {
        // Arrange a retry even if D1 is temporarily unavailable. The view
        // excludes expired rows immediately, independent of alarm delivery.
        const now = Date.now();
        await this.storage.setAlarm(now + hour);
        const [, , next] = await this.db.batch([
            this.db.prepare('DELETE FROM responses WHERE expires <= unixepoch()'),
            this.db.prepare('DELETE FROM daily WHERE day < unixepoch()/86400'),
            this.db.prepare('SELECT MIN(expires) AS earliest FROM responses'),
        ]);
        const earliest = next.results[0]?.earliest;
        if (earliest) {
            await this.storage.setAlarm(Math.min(now + day, Math.max(now + 1000, earliest * 1000)));
        } else if (await this.storage.get('through') <= now) {
            await this.storage.deleteAlarm();
        } else {
            await this.storage.setAlarm(now + day);
        }
    }
}
