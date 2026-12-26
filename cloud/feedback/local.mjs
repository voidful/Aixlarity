// A new in-memory workerd for each test. The browser test can only reach
// this loopback address. No production databases, credentials or outbound calls.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { buildSync } from 'esbuild';
import { Miniflare, convertV4MiniflareOptions } from 'miniflare';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const config = JSON.parse(read('./wrangler.jsonc'));

function bundle(script) {
    return buildSync({
        stdin: { contents: script, resolveDir: fileURLToPath(new URL('.', import.meta.url)), sourcefile: config.main },
        bundle: true, platform: 'neutral', format: 'esm', write: false,
    }).outputFiles[0].text;
}

const script = read(config.main);
const source = bundle(script);
const immediate = bundle(script.replace('const hour = 3600000;', 'const hour = 500;'));
assert.notEqual(immediate, source);

export async function local(limit = config.ratelimits[0].simple.limit, quick = false) {
    const mf = new Miniflare(convertV4MiniflareOptions({
        host: '127.0.0.1', cf: false, modules: true, script: quick ? immediate : source,
        durableObjects: { EXPIRY: { className: 'Expiry', useSQLite: true } },
        compatibilityDate: config.compatibility_date, d1Databases: ['DB'],
        ratelimits: { BURST: { namespace_id: config.ratelimits[0].namespace_id, simple: { limit, period: 60 } } },
        outboundService: () => assert.fail('No outbound requests'),
    }));
    const db = await mf.getD1Database('DB');
    const sql = read('./migrations/0001_responses.sql').replace(/^--.*$/gm, '').trim();
    for (const statement of sql.split(/\n(?=CREATE )/)) {
        await db.exec(statement.replace(/\s+/g, ' ').trim());
    }
    return { mf, db };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    const { mf } = await local();
    console.log((await mf.ready).origin);
    for await (const _ of process.stdin) break;
    await mf.dispose();
}
