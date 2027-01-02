import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { TestContext } from 'node:test';
import { fileURLToPath } from 'node:url';
import { buildSync } from 'esbuild';
import { convertV4MiniflareOptions, Miniflare, Response as LocalResponse } from 'miniflare';

// Run the same Worker and D1 schema as deployment, including fetch and
// node:crypto. The only test trust anchor lives in this in-memory bundle.
// Neither a Worker binding nor a request can override the production pin.
export async function billingRuntime(
  t: TestContext,
  bindings: Record<string, string>,
  rootFingerprint: string,
  signedByWorker: (authorization: string) => boolean,
) {
  const source = (path: string) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
  const config = JSON.parse(source('wrangler.jsonc').replace(/^\s*\/\/.*$/gm, ''));
  const { outputFiles } = buildSync({
    entryPoints: [fileURLToPath(new URL('../src/index.ts', import.meta.url))],
    bundle: true,
    platform: 'neutral',
    format: 'esm',
    external: ['node:*'],
    write: false,
  });
  const appleRoot = '63343abfb89a6a03ebb57e9b3f5fa7be7c4f5c756f3017b3a8c488c3653e9179';
  const bundle = outputFiles[0].text;
  assert.equal(bundle.split(appleRoot).length, 2);
  const replies: Response[] = [];
  const requests: { url: string; signed: boolean }[] = [];
  const mf = new Miniflare(
    convertV4MiniflareOptions({
      host: '127.0.0.1',
      cf: false,
      modules: true,
      compatibilityDate: config.compatibility_date,
      compatibilityFlags: config.compatibility_flags,
      script: bundle.replace(appleRoot, rootFingerprint.replaceAll(':', '').toLowerCase()),
      d1Databases: ['DB'],
      bindings,
      // Intercept every outbound host. An unexpected request cannot escape
      // to a live store, even when a redirect is mistakenly followed.
      outboundService: async (request) => {
        const signed = signedByWorker(request.headers.get('authorization') ?? '');
        requests.push({ url: request.url, signed });
        const reply = replies.shift();
        if (!reply) return new LocalResponse(null, { status: 503 });
        return new LocalResponse(reply.body ? await reply.text() : null, {
          status: reply.status,
          headers: Object.fromEntries(reply.headers),
        });
      },
    }),
  );
  t.after(() => mf.dispose());
  const db = await mf.getD1Database('DB');
  // D1 exec takes one SQL statement per line.
  const sql = (source('migrations/0001_mobile.sql') + '\n' + source('migrations/0002_goal_inbox.sql')).replace(/^--.*$/gm, '').replace(/\s+/g, ' ');
  await db.exec(sql.replaceAll(';', ';\n').trim());
  return { mf, db, requests, replies };
}
