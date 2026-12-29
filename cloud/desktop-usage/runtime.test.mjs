// Exercise the platform's real fetch binding and rate limit implementation.
// Outbound requests terminate in this process, including test credentials.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { buildSync } from 'esbuild';
import { Miniflare, convertV4MiniflareOptions, Response } from 'miniflare';

const config = JSON.parse(readFileSync(new URL('./wrangler.jsonc', import.meta.url)));
const script = buildSync({
    entryPoints: [fileURLToPath(new URL(config.main, import.meta.url))],
    bundle: true, platform: 'neutral', format: 'esm', write: false,
}).outputFiles[0].text;

test('the bundled relay reaches the collector, rejects redirects and respects its limit under workerd', async t => {
    const outgoing = [];
    const mf = new Miniflare(convertV4MiniflareOptions({
        host: '127.0.0.1', cf: false, modules: true, script,
        compatibilityDate: config.compatibility_date,
        ratelimits: { BURST: { namespace_id: config.ratelimits[0].namespace_id, simple: { limit: 2, period: 60 } } },
        bindings: { GA_API_SECRET: 'only-for-local-testing' },
        outboundService: async req => {
            outgoing.push({ dest: new URL(req.url), headers: req.headers, body: await req.json() });
            if (outgoing.length === 2) {
                return new Response(null, { status: 307, headers: { Location: 'https://example.invalid/' } });
            }
            return new Response(null, { status: 204 });
        },
    }));
    t.after(() => mf.dispose());
    const send = () => mf.dispatchFetch('https://desktop-usage.aixlarity.com/v1/events', {
        method: 'POST', headers: {
            'Content-Type': 'application/json', 'X-Test': 'private',
            'CF-Connecting-IP': '192.0.2.8', 'X-Forwarded-For': '192.0.2.8',
        },
        body: JSON.stringify({ consent: 'desktop-v1', client: '73cef04a74bf4694a634409baa02f418',
            lang: 'zh_tw', event: { kind: 'start' } }),
    });
    assert.equal((await send()).status, 204);
    const redirect = await send();
    assert.equal(redirect.status, 502);
    assert.equal(redirect.headers.has('Location'), false);
    assert.equal(await redirect.text(), '');
    assert.equal((await send()).status, 429);
    assert.equal(outgoing.length, 2);
    const [{ dest, headers, body }] = outgoing;
    assert.equal(dest.origin + dest.pathname, 'https://www.google-analytics.com/mp/collect');
    assert.equal(dest.searchParams.get('api_secret'), 'only-for-local-testing');
    assert.equal(body.events[0].name, 'ax_desktop_start');
    assert.equal(headers.has('X-Test'), false);
    // The local service binding can remove these headers. If retained
    // they must carry the placeholder and never the caller's address.
    for (const key of ['CF-Connecting-IP', 'X-Forwarded-For']) {
        assert.ok([null, '0.0.0.0'].includes(headers.get(key)));
    }
});
