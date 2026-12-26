import assert from 'node:assert/strict';
import { test } from 'node:test';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { capabilities, discover, probe } from './check.mjs';

function fixture(t, name, js) {
    const dir = mkdtempSync(join(tmpdir(), 'aixlarity-stub-'));
    t.after(() => rmSync(dir, { recursive: true, force: true }));
    const path = join(dir, name);
    writeFileSync(path, '#!/usr/bin/env node\n' + js, { mode: 0o700 });
    return { dir, path };
}

test('discovery checks absolute search paths without running what it finds', async t => {
    const { dir, path } = fixture(t, 'grok', "require('node:fs').writeFileSync(__filename+'.ran','x')");
    assert.deepEqual(discover(dir), [{ program: 'muse', found: false }, { program: 'grok', found: true }]);
    assert.equal(await probe('other', path), 'invalid-program');
    assert.equal(await probe('muse', './muse'), 'invalid-program');
    assert.equal(existsSync(path + '.ran'), false);
});

for (const [name, args] of [['muse', ['acp', '--no-session-log']], ['grok', ['--no-auto-update', 'agent', 'stdio']]]) {
    test(name + ' sends just the greeting without the project, credentials or client tools', async t => {
        const { path } = fixture(t, name, `
            const assert = require('node:assert/strict');
            const fs = require('node:fs');
            assert.deepEqual(process.argv.slice(2), ${JSON.stringify(args)});
            assert.equal(fs.realpathSync(process.env.HOME), process.cwd());
            assert.ok(!Object.keys(process.env).some(key => /TOKEN|KEY|SECRET|PROXY/.test(key)));
            process.stdin.once('data', input => {
                assert.deepEqual(JSON.parse(input), {
                    jsonrpc:'2.0',id:1,method:'initialize',params:{
                        protocolVersion:1,clientCapabilities:{fs:{readTextFile:false,writeTextFile:false},terminal:false}
                    }
                });
                console.log(JSON.stringify({jsonrpc:'2.0',method:'notification'}));
                process.stdout.write('{"jsonrpc":"2.0","id":1,');
                setTimeout(() => console.log('"result":{"protocolVersion":1}}'), 10);
            });
        `);
        assert.equal(await probe(name, path), 'acp-v1');
    });
}

test('capabilities are specific to one invocation and never echo login fields', async t => {
    const { path } = fixture(t, 'muse', `
        process.stdin.once('data', () => console.log(JSON.stringify({
            jsonrpc: '2.0', id: 1, result: {
                protocolVersion: 1, authMethods: [{ name: 'do not print' }],
                agentCapabilities: {loadSession: !process.argv.includes('--no-session-log')}
            }
        })));
    `);
    assert.deepEqual(await capabilities('muse', path), {
        isolated: { status: 'acp-v1', loadSession: false },
        defaultLog: { status: 'acp-v1', loadSession: true },
    });
    const grok = fixture(t, 'grok', 'console.log(\'{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}\')');
    assert.deepEqual(await capabilities('grok', grok.path), { isolated: { status: 'acp-v1', loadSession: null } });
    assert.deepEqual(await capabilities('muse', 'relative'), { isolated: { status: 'invalid-program' } });
});

test('unexpected IDs, permission requests, errors, oversized replies and timeouts never pass', async t => {
    for (const [frame, outcome] of [
        [{ id: 0, result: { protocolVersion: 1 } }, 'invalid-reply'],
        [{ id: 1, method: 'session/request_permission', result: { protocolVersion: 1 } }, 'invalid-reply'],
        [{ id: 1, error: { message: 'private' } }, 'invalid-reply'],
        [{ id: 1, result: { protocolVersion: 2 } }, 'version-mismatch'],
        [{ id: 1, result: { protocolVersion: 1, data: 'x'.repeat(66000) } }, 'too-large'],
    ]) {
        const { path } = fixture(t, 'muse', 'console.log(' + JSON.stringify(JSON.stringify({jsonrpc:'2.0',...frame})) + ')');
        assert.equal(await probe('muse', path), outcome);
    }
    const { path } = fixture(t, 'grok', 'process.stdin.resume()');
    assert.equal(await probe('grok', path, 150), 'timeout');
});
