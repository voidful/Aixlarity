// Run only when an organizer explicitly selects --online. The Worker has
// no public read route. Use the operator's existing Wrangler login and keep
// response rows in memory, outside the repository and Wrangler's debug logs.
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import schema from '../../experiments/feedback/feedback.js';

const folder = fileURLToPath(new URL('.', import.meta.url));
function query(statement) {
    try {
        const text = execFileSync(process.execPath, [
            '../node_modules/wrangler/bin/wrangler.js', 'd1', 'execute', 'DB',
            '--config', 'wrangler.jsonc', '--remote', '--json', '--command', statement,
        ], {
            cwd: folder, timeout: 60000, maxBuffer: 2 ** 21, encoding: 'utf8',
            stdio: ['ignore', 'pipe', 'pipe'],
            env: { ...process.env, WRANGLER_SEND_METRICS: 'false', WRANGLER_HIDE_BANNER: 'true',
                WRANGLER_WRITE_LOGS: 'false', WRANGLER_LOG_SANITIZE: 'true' },
        });
        const [batch] = JSON.parse(text);
        if (batch?.success && Array.isArray(batch.results)) return batch.results;
    } catch {
        // Never attach the child process error, stdout or stderr to a report.
    }
    throw Error('Cannot read the private feedback inbox. Check cloud dependencies and Wrangler access.');
}

export function website(read = query) {
    const entries = [];
    const limit = 500;
    let after = 0;
    for (;;) {
        const rows = read('SELECT seq,answer FROM current_responses WHERE seq > ' + after +
            ' ORDER BY seq LIMIT ' + limit);
        for (const { seq, answer } of rows) {
            if (!Number.isSafeInteger(seq) || seq <= after) throw Error('Invalid website receipt sequence.');
            after = seq;
            entries.push({ receipt: 'web-' + seq, answer: schema.parse(answer) });
        }
        if (rows.length < limit) break;
    }
    // A missing row changes the denominator. Fail closed if someone withdrew
    // during a long paginated read instead of keeping a stale copy.
    if (entries.length >= limit) {
        const [{ total }] = read('SELECT COUNT(*) AS total FROM current_responses WHERE seq <= ' + after);
        if (total !== entries.length) throw Error('The inbox changed during analysis. Run it again.');
    }
    return entries;
}
