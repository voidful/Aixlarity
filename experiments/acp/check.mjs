// An ACP greeting alone cannot establish that the goal engine can supervise
// a tool. Keep candidates outside the production executor list and its quota pool.
import { accessSync, constants, mkdtempSync, rmSync, statSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { tmpdir } from 'node:os';
import { delimiter, dirname, isAbsolute, join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { StringDecoder } from 'node:string_decoder';

const candidates = new Map([
    ['muse', ['acp', '--no-session-log']],
    ['grok', ['--no-auto-update', 'agent', 'stdio']],
]);

function executable(path) {
    if (!isAbsolute(path)) return false;
    try {
        accessSync(path, constants.X_OK);
        return statSync(path).isFile();
    } catch { return false; }
}

// Discovery never runs a program from PATH. Even a version check could run
// a project-local binary under the developer's account.
export function discover(path) {
    const directories = path.split(delimiter).filter(isAbsolute);
    return [...candidates.keys()].map(program => ({
        program, found: directories.some(dir => executable(join(dir, program))),
    }));
}

async function initialize(program, path, timeout, defaults = false) {
    if (!candidates.has(program) || !path || !executable(path)) return 'invalid-program';
    const home = mkdtempSync(join(tmpdir(), 'aixlarity-acp-'));
    try {
        // Same client capabilities as goals/vendors/acp.rs. Stop before
        // authenticate or session/new, so no project, prompt or key is sent.
        const request = {
            jsonrpc: '2.0', id: 1, method: 'initialize', params: {
                protocolVersion: 1,
                clientCapabilities: { fs: { readTextFile: false, writeTextFile: false }, terminal: false },
            },
        };
        const args = program === 'muse' && defaults ? ['acp'] : candidates.get(program);
        const child = spawn(path, args, {
            cwd: home, stdio: ['pipe', 'pipe', 'ignore'],
            env: { HOME: home, TMPDIR: home, XDG_CONFIG_HOME: home, XDG_DATA_HOME: home,
                PATH: [dirname(process.execPath), '/usr/bin', '/bin'].join(delimiter) },
        });
        return await new Promise(resolve => {
            let result, cleanup;
            function finish(value) {
                if (result) return;
                result = value;
                child.stdin.end();
                // ACP runs on stdio. Allow the executable to shut down on
                // EOF before stopping an unresponsive process that we started.
                child.stdout.destroy();
                cleanup = setTimeout(() => child.kill('SIGKILL'), 500);
            }
            const clock = setTimeout(() => finish('timeout'), timeout);
            child.once('error', () => finish('launch-error'));
            child.stdin.on('error', () => finish('connection-error'));
            child.stdout.on('error', () => finish('connection-error'));
            child.once('close', () => {
                clearTimeout(clock);
                clearTimeout(cleanup);
                resolve(result ?? 'no-reply');
            });
            // The program's raw frames and diagnostics can include private
            // paths or login links. Only return bounded, predefined outcomes.
            const decoder = new StringDecoder('utf8');
            let bytes = 0;
            let pending = '';
            child.stdout.on('data', chunk => {
                if (result) return;
                bytes += chunk.length;
                if (bytes > 65536) return finish('too-large');
                const lines = (pending + decoder.write(chunk)).split('\n');
                pending = lines.pop();
                for (const line of lines) {
                    if (!line.trim()) continue;
                    let frame;
                    try { frame = JSON.parse(line); } catch { return finish('invalid-reply'); }
                    if (frame?.jsonrpc !== '2.0') return finish('invalid-reply');
                    if (typeof frame.method === 'string' && !('id' in frame)) continue;
                    if (frame.id !== 1 || 'method' in frame || 'error' in frame ||
                        !Number.isInteger(frame.result?.protocolVersion)) return finish('invalid-reply');
                    if (frame.result.protocolVersion !== 1) return finish('version-mismatch');
                    // Record a declaration, not a claim that resuming worked.
                    // Some versions omit the capability rather than saying no.
                    const load = frame.result.agentCapabilities?.loadSession;
                    return finish({ status: 'acp-v1', loadSession: typeof load === 'boolean' ? load : null });
                }
            });
            child.stdin.write(JSON.stringify(request) + '\n');
        });
    } finally {
        rmSync(home, { recursive: true, force: true });
    }
}

export async function probe(program, path, timeout = 10000) {
    const result = await initialize(program, path, timeout);
    return result.status ?? result;
}

export async function capabilities(program, path) {
    const check = async defaults => {
        const reply = await initialize(program, path, 10000, defaults);
        return typeof reply === 'string' ? { status: reply } : reply;
    };
    const isolated = await check(false);
    if (program !== 'muse' || isolated.status !== 'acp-v1') return { isolated };
    return { isolated, defaultLog: await check(true) };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    const args = process.argv.slice(2);
    if (!args.length) {
        console.log(JSON.stringify(discover(process.env.PATH ?? '')));
    } else if (args.length === 3 && args[0] === '--probe') {
        const status = await probe(args[1], args[2]);
        console.log(status);
        if (status !== 'acp-v1') process.exitCode = 1;
    } else if (args.length === 3 && args[0] === '--capabilities') {
        const report = await capabilities(args[1], args[2]);
        console.log(JSON.stringify(report));
        if (Object.values(report).some(item => item.status !== 'acp-v1')) process.exitCode = 1;
    } else {
        console.error('node experiments/acp/check.mjs [--probe|--capabilities <muse|grok> <absolute-program-path>]');
        process.exitCode = 2;
    }
}
