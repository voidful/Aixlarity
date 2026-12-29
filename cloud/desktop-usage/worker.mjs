// A one-way relay. No database, browser access, account, incoming URL, HTTP
// headers or upstream response is needed to describe a desktop interaction.
import { desktopSignal, desktopTasks } from '../../crates/aixlarity-cli/ui/usage-codes.js';

const destination = 'https://www.google-analytics.com/mp/collect';
const stream = 'G-NN2WB5NKG9';
const maximum = 512;
const reply = status => new Response(null, { status, headers: { 'Cache-Control': 'no-store' } });
const exact = (obj, keys) => !!obj && typeof obj === 'object' && !Array.isArray(obj)
    && Object.keys(obj).length === keys.length && keys.every(key => Object.hasOwn(obj, key));

async function read(request) {
    if (!request.body || Number(request.headers.get('content-length')) > maximum) return;
    const reader = request.body.getReader();
    const bytes = new Uint8Array(maximum);
    let used = 0;
    try {
        for (;;) {
            const { value, done } = await reader.read();
            if (done) break;
            if (used + value.length > maximum) {
                await reader.cancel();
                return;
            }
            bytes.set(value, used);
            used += value.length;
        }
        const text = new TextDecoder('utf-8', { fatal: true }).decode(bytes.subarray(0, used));
        const data = JSON.parse(text);
        // The Rust sender emits compact JSON. Reject repeated keys and escapes.
        if (JSON.stringify(data) === text) return data;
    } catch { /* A malformed request needs no diagnostic containing its body. */ }
}

function steps(event) {
    if (exact(event, ['kind']) && ['start', 'need_open', 'need_cancel'].includes(event.kind)) {
        return [event.kind];
    }
    if (exact(event, ['kind', 'pain', 'need']) && event.kind === 'need_submit') return ['need_submit'];
    if (event?.kind !== 'operation' || !exact(event, ['kind', 'task', 'outcome'])
        || !desktopTasks.includes(event.task)) return;
    const task = event.task;
    // The denominator and its observation travel together. A later success
    // after an obstacle must not increment the number of first attempts.
    switch (event.outcome) {
        case 'done': return [task, task + '_done'];
        case 'blocked': return [task, task + '_blocked'];
        case 'recovered': return [task + '_done', task + '_recovered'];
    }
}

export function measurement(body) {
    if (!exact(body, ['consent', 'client', 'lang', 'event']) || body.consent !== 'desktop-v1'
        || typeof body.client !== 'string' || !/^[a-f0-9]{12}4[a-f0-9]{3}[89ab][a-f0-9]{15}$/.test(body.client)) return;
    const { client, lang, event } = body;
    const events = steps(event)?.map(step => desktopSignal(lang, step, event.pain, event.need));
    if (!events || events.some(e => !e)) return;
    // Only the desktop process generates this temporary random code. No GA
    // cookies, device identifiers, access keys or website IDs are involved.
    // Measurement Protocol expects two decimal numbers. Reserve the upper
    // half of the first number for desktop, even for identical random input.
    const left = 0x80000000 + (Number.parseInt(client.slice(0, 8), 16) >>> 1);
    const right = Number.parseInt(client.slice(18, 26), 16) || 1;
    const session_id = Number.parseInt(client.slice(-8), 16) || 1;
    for (const item of events) item.params.session_id = session_id;
    return {
        client_id: left + '.' + right,
        consent: { ad_user_data: 'DENIED', ad_personalization: 'DENIED' },
        events,
    };
}

export async function collect(request, env, send = fetch) {
    const url = new URL(request.url);
    if (url.protocol !== 'https:' || url.pathname !== '/v1/events' || url.search || url.hash) return reply(404);
    if (request.method !== 'POST') return reply(405);
    if (request.headers.has('origin') || request.headers.has('cookie') || request.headers.has('authorization')
        || request.headers.get('sec-gpc') === '1' || request.headers.get('dnt') === '1') return reply(403);
    if (request.headers.get('content-type') !== 'application/json') return reply(415);
    const data = measurement(await read(request));
    if (!data) return reply(400);
    if (!env.GA_API_SECRET) return reply(503);
    try {
        // Use a shared, per-location burst cap. No IP or session ID as a key.
        if (!(await env.BURST.limit({ key: 'desktop' })).success) return reply(429);
        const endpoint = new URL(destination);
        endpoint.searchParams.set('measurement_id', stream);
        endpoint.searchParams.set('api_secret', env.GA_API_SECRET);
        const answer = await send(endpoint, {
            // Never forward the stream secret to a redirect target. This
            // workerd version supports manual redirects. A 3xx fails ok.
            method: 'POST', redirect: 'manual',
            headers: {
                'Content-Type': 'application/json',
                'CF-Connecting-IP': '0.0.0.0',
                'X-Forwarded-For': '0.0.0.0',
            },
            body: JSON.stringify(data),
            signal: AbortSignal.timeout(3500),
        });
        return reply(answer.ok ? 204 : 502);
    } catch {
        // In particular, do not surface URLs containing the stream secret.
        return reply(502);
    }
}

export default { fetch: (request, env) => collect(request, env) };
