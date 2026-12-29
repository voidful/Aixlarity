// Opt-in integration tests. No test switch in the relay or network endpoint
// can mint a subscription. Only this disposable, in-memory D1 has a fixture.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { promisify } from 'node:util';
import { buildSync } from 'esbuild';
import { convertV4MiniflareOptions, Miniflare, Response } from 'miniflare';

const run = promisify(execFile);
const cli = resolve(process.env.AIXLARITY_TEST_BINARY ?? '../target/debug/aixlarity');
const config = JSON.parse(readFileSync('wrangler.jsonc', 'utf8').replace(/^\s*\/\/.*$/gm, ''));
assert.equal(config.vars.ENABLE_GOOGLE_BILLING, 'false');
assert.equal(config.vars.ENABLE_APPLE_BILLING, 'false');
const script = buildSync({
  entryPoints: ['src/index.ts'], bundle: true, platform: 'neutral', format: 'esm', external: ['node:*'], write: false,
}).outputFiles[0].text;
const origin = 'http://127.0.0.1:8787';
let outbound = 0;
const worker = new Miniflare(convertV4MiniflareOptions({
  host: '127.0.0.1', port: 8787, cf: false, modules: true, script,
  compatibilityDate: config.compatibility_date, compatibilityFlags: config.compatibility_flags,
  d1Databases: ['DB'], bindings: config.vars,
  outboundService: async () => {
    outbound++;
    return new Response(null, { status: 503 });
  },
}));
try {
  assert.equal((await worker.ready).origin, origin);
  const db = await worker.getD1Database('DB');
  const schema = readFileSync('migrations/0001_mobile.sql', 'utf8').replace(/^--.*$/gm, '');
  await db.exec(schema.replace(/\s+/g, ' ').replaceAll(';', ';\n').trim());
  const keep = ['HOME', 'PATH', 'TMPDIR', 'FLUTTER_SUPPRESS_ANALYTICS', 'LANG', 'USER', 'CI'];
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => keep.includes(name)));
  Object.assign(env, { GIT_TERMINAL_PROMPT: '0', NO_PROXY: '127.0.0.1,localhost', AIXLARITY_TEST_BINARY: cli });
  console.log((await run(cli, ['--version'], { env })).stdout.trim(), '· isolated loopback Worker');
  for (const paid of [false, true]) {
    if (paid) {
      await db.prepare(`CREATE TRIGGER fixture AFTER INSERT ON accounts BEGIN
        INSERT INTO subscriptions VALUES ('fixture-' || NEW.id,NEW.id,'apple','test','test',
        unixepoch()+3600,1,'active',unixepoch(),unixepoch()+900,0); END`).run();
    }
    for (const trial of ['relay_test.dart', 'desktop_test.dart', 'bridge_smoke.py']) {
      const bridge = trial.endsWith('.py');
      const args = bridge
        ? ['-B', 'tests/bridge_smoke.py', cli, origin, ...(paid ? ['--pro-fixture'] : [])]
        : ['test', '--no-pub', '--reporter', 'expanded', '--dart-define=AIXLARITY_TEST_PRO=' + paid, 'integration/' + trial];
      try {
        const { stdout } = await run(bridge ? 'python3' : 'flutter', args, {
          cwd: resolve(bridge ? '.' : '../mobile'), env, timeout: 180000,
        });
        assert.ok(stdout.includes(bridge ? 'PASS ·' : 'All tests passed!'));
      } catch (error) {
        // Even synthetic recovery codes must not end up in a CI log.
        const lines = (error.stdout ?? '').match(/(?:desktop|relay)_test\.dart:\d+|HTTP \d{3}/g);
        throw new Error(`${trial} failed (${error.code ?? 'output'}). Check the loopback setup. ${lines ?? ''}`);
      }
      for (const table of ['accounts', 'sessions', 'pairs', 'devices', 'subscriptions']) {
        assert.equal((await db.prepare('SELECT COUNT(*) AS n FROM ' + table).first()).n, 0, table);
      }
      assert.equal(outbound, 0);
      console.log(paid ? 'Pro fixture' : 'Free', trial, 'passed. No leftover accounts or outbound calls.');
    }
  }
} finally {
  await worker.dispose();
}
