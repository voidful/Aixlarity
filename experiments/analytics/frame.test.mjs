// Test the deployed document's parent check and opt-out without the Google tag.
import test from 'node:test';
import assert from 'node:assert/strict';
import vm from 'node:vm';
import { readFileSync } from 'node:fs';

const asset = path => readFileSync(new URL('../../cloud/usage/public/' + path, import.meta.url), 'utf8');
const site = 'https://aixlarity.com';
const collector = 'https://usage.aixlarity.com';
const id = 'G-TESTONLY00';
const client = 'a'.repeat(32);

function embedded({ direct = false, origin = collector } = {}) {
    const window = { origin };
    const parent = direct ? window : {};
    const requests = [], notices = [], expired = [];
    const port = { postMessage: message => notices.push(message), close: () => notices.push('closed') };
    let connect;
    const context = {
        parent, window, location: new URL(origin),
        addEventListener: (name, listener) => { if (name === 'message') connect = listener; },
        document: {
            createElement: tag => ({ tag }),
            head: { appendChild: script => requests.push(script) },
            set cookie(value) { expired.push(value); },
        },
    };
    vm.runInNewContext(asset('usage-frame.js'), context);
    const start = (override = {}) => connect?.({ origin: site, source: parent,
        ports: [port], data: { id, client, lang: 'en', page: 'faq' }, ...override });
    const respond = value => {
        requests[0].onload();
        const [command, target, key, callback] = window.dataLayer.at(-1);
        assert.deepEqual([command, target, key], ['get', id, 'client_id']);
        callback(value);
    };
    return { start, requests, respond, port, notices, expired, window };
}

test('only the public site can initialize the dedicated frame', () => {
    for (const config of [{ direct: true }, { origin: site }, { origin: 'https://other.example' }]) {
        const frame = embedded(config);
        frame.start();
        assert.equal(frame.requests.length, 0);
    }
    for (const override of [{ origin: 'http://aixlarity.com' }, { origin: site + '.example' },
        { source: {} }, { ports: [] }, { data: null }, { data: { id: [id], client, lang: 'en', page: 'faq' } },
        { data: { id, client, lang: 'en', page: 'faq?token=secret' } }]) {
        const frame = embedded();
        frame.start(override);
        assert.equal(frame.requests.length, 0);
    }
    assert.match(asset('_headers'), /frame-ancestors https:\/\/aixlarity\.com\n/);
    assert.match(asset('index.html'), /default-src 'none'/);
});

test('a loaded script alone cannot enable the questionnaire', () => {
    const frame = embedded();
    frame.start();
    frame.respond('unexpected');
    assert.deepEqual(frame.notices, ['unavailable']);
});

test('only a configured tag receives events and revocation stops the client', () => {
    const frame = embedded();
    frame.start();
    const [script] = frame.requests;
    assert.equal(script.referrerPolicy, 'no-referrer');
    assert.equal(script.src, 'https://www.googletagmanager.com/gtag/js?id=' + id);
    const config = frame.window.dataLayer.find(call => call[0] === 'config')[2];
    const bootstrap = frame.window.dataLayer.findIndex(call => call[0] === 'js');
    const preset = frame.window.dataLayer.findIndex(call => call[0] === 'set' && call[1]?.client_id);
    assert.ok(preset >= 0 && preset < bootstrap, 'a real stream can initialize as soon as js runs');
    assert.deepEqual(frame.window.dataLayer[preset][1], config);
    assert.match(config.client_id, /^\d{1,10}\.\d{1,10}$/);
    assert.ok(Number(config.client_id.split('.')[0]) < 0x80000000);
    frame.respond(config.client_id);
    assert.deepEqual(frame.notices, ['ready']);
    assert.equal(config.page_location, site + '/en/faq/');
    assert.equal(config.page_referrer, '');
    assert.equal(config.send_page_view, false);
    assert.equal(config.cookie_domain, 'usage.aixlarity.com');
    assert.equal(config.cookie_expires, 0);
    assert.equal(config.allow_ad_personalization_signals, false);
    frame.port.onmessage({ data: null });
    assert.equal(frame.window['ga-disable-' + id], true);
    assert.deepEqual(frame.notices, ['ready', 'stopped', 'closed']);
    assert.equal(frame.expired.length, 2);
    for (const line of frame.expired) assert.match(line, /^_ga[^=]*=; Max-Age=0; Domain=usage\.aixlarity\.com;/);
});
