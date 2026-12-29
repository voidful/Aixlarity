// Exercise the same vocabulary the page uses. No requests to Google or the relay.
import test from 'node:test';
import assert from 'node:assert/strict';
import { pages, build } from '../../docs/build.mjs';
import { pageName, actionFor, topicFor, signal, pains, needs, privacySignal, visit } from '../../docs/usage.mjs';

test('guide topics are counted at their destination without query strings or arbitrary fragments', () => {
    const topic = path => topicFor(new URL(path, 'https://aixlarity.com/'));
    assert.equal(topic('/faq/?contact=private#pro'), 'plan_help');
    assert.equal(topic('/en/many-agents/#allocation'), 'quota_help');
    assert.equal(topic('/many-agents/#waits'), 'waiting_help');
    assert.equal(topic('/en/many-agents/#section-1'), 'install_options');
    assert.equal(topic('/many-agents/#section-123456'), undefined);
    assert.equal(topic('/faq/#private'), undefined);
    assert.equal(topic('/feedback/index.html'), undefined);
    assert.equal(topic('/en/try/#shop'), undefined);
    assert.equal(topic('https://play.google.com/apps/testing/ai.aixlarity.mobile'), undefined);
});

test('a recovery requires a later success on the same page, never just another click', () => {
    const scope = { page: 'web-version', lang: 'zh_tw' };
    const events = [];
    const record = visit(scope, e => events.push(e.params.ax_step));
    for (const step of ['repo_recovered', 'repo_invalid', 'repo_invalid', 'copy_install',
        'search_pick', 'search_miss', 'repo_valid', 'repo_valid', 'search_pick', 'search_pick']) record(step);
    assert.deepEqual(events, ['repo', 'repo_invalid', 'copy', 'copy_install', 'search', 'search_pick', 'search_miss',
        'repo_valid', 'repo_recovered', 'search_recovered']);
    visit(scope, e => events.push(e.params.ax_step))('repo_valid');
    assert.equal(events.at(-1), 'repo_valid');
});

test('the built site keeps practice and study data independent of the analytics choice', () => {
    const site = build();
    for (const [path, body] of site) {
        if (!path.endsWith('.html')) continue;
        const excluded = path.startsWith('feedback/') || path.endsWith('try/index.html');
        assert.equal(body.includes('src="/usage-site.mjs?'), !excluded, path);
        assert.equal((body.match(/id="site-usage"/g) ?? []).length, excluded ? 0 : 1, path);
        assert.doesNotMatch(body, /googletagmanager|google-analytics\.com/, path);
        if (/(?:android|participate)\/index\.html$/.test(path)) {
            assert.ok(body.indexOf('id="site-usage"') > body.indexOf('id="invite"'), path);
        }
    }
});

test('no answer is sent by opening a form, canceling or resubmitting', () => {
    const events = [];
    let available = false;
    const record = visit({ page: 'home', lang: 'en' }, e => available && events.push(e));
    const answer = { pain: 'quota', need: 'examples' };
    assert.equal(record('need_open'), false);
    available = true;
    assert.equal(record('need_submit', answer), false);
    for (const step of ['need_open', 'need_cancel', 'need_open', 'need_submit', 'need_submit', 'need_cancel']) record(step, answer);
    assert.deepEqual(events.map(e => e.name), ['ax_need_open', 'ax_need_cancel', 'ax_need_submit']);
    assert.equal(events.filter(e => e.params.ax_pain).length, 1);
});

test('only canonical, public pages are measurable, in either language', () => {
    for (const page of pages) {
        const expected = page.id === 'try' ? undefined : page.id;
        assert.equal(pageName(page.address), expected, page.address);
    }
    for (const path of ['/en/try/', '/try/', '/feedback/', '/feedback/index.html', '/login/',
        '/en/mobile/', '/feedback/worksheet-en.html', '/project/secret/', '/#token', '/?email=secret',
        '/en/../', '/en/unknown/', '/__proto__/', '/constructor/', '/toString/']) {
        assert.equal(pageName(path), undefined, path);
    }
});

test('only intentional actions count, with no host, query string, hash or clicked text', () => {
    const click = href => actionFor(new URL(href, 'https://aixlarity.com/'));
    assert.equal(click('/en/try/#secret'), 'try_demo');
    assert.equal(click('/try/#allocation'), 'try_quota');
    assert.equal(click('/many-agents/#mobile'), 'pairing_help');
    assert.equal(click('/en/faq/#pro'), 'plan_help');
    assert.equal(click('/en/#install'), 'install_options');
    assert.equal(click('/feedback/index.html?lang=en#surface=android&build=mobile-1.0.0-7'), 'feedback_link');
    assert.equal(click('https://github.com/voidful/Aixlarity/releases/latest/download/Aixlarity-app-mac-x64.dmg?token=secret'), 'mac_intel');
    assert.equal(click('https://play.google.com/apps/testing/ai.aixlarity.mobile'), 'play_opt_in');
    assert.equal(click('https://play.google.com/store/apps/details?id=ai.aixlarity.mobile'), 'play_store');
    for (const dest of ['https://github.com.example.org/voidful/Aixlarity/releases/latest',
        'https://example.org/faq/#pro', 'https://play.google.com/store/apps/details?id=something.else',
        'https://groups.google.com/g/a-different-test/about', '/anything/?email=private', 'mailto:someone@example.org']) {
        assert.equal(click(dest), undefined, dest);
    }
});

test('explicit needs cannot be inferred from opening a panel or clicking a link', () => {
    const scope = { page: 'home', lang: 'en', goal: 'private' };
    assert.equal(signal(scope, 'need_open').name, 'ax_need_open');
    assert.equal(signal(scope, 'plan_help').name, 'ax_interest');
    assert.equal(signal(scope, 'play_opt_in').name, 'ax_android_link');
    assert.equal(signal(scope, 'mac_intel').name, 'ax_install');
    for (const pain of Object.keys(pains)) {
        for (const need of Object.keys(needs)) {
            const sent = signal(scope, 'need_submit', { pain, need, comment: 'private' });
            assert.equal(sent.name, 'ax_need_submit');
            assert.deepEqual(sent.params, {
                ax_surface: 'site', ax_page: 'home', ax_lang: 'en', ax_pain: pain, ax_need: need,
                ax_step: 'need.' + pain + '.' + need,
            });
        }
    }
    for (const bad of ['toString', '__proto__', 'plan_help', 'a@b.test', {}, ['quota'], null, '']) {
        assert.equal(signal(scope, 'need_submit', { pain: 'none', need: bad }), undefined);
        assert.equal(signal(scope, 'need_submit', { pain: bad, need: 'quota' }), undefined);
    }
    assert.equal(signal(scope, 'need_submit'), undefined);
});

test('no interpolation of user input, arbitrary actions or fake page identifiers', () => {
    const scope = { page: 'many-agents', lang: 'zh_tw' };
    for (const bad of ['__proto__', 'toString', 'constructor', 'apiKey', ['copy_install'], 'x?email=me@site.test']) {
        assert.equal(signal(scope, bad), undefined);
        assert.equal(signal({ ...scope, page: bad }, 'view'), undefined);
        assert.equal(signal({ ...scope, lang: bad }, 'view'), undefined);
    }
    assert.equal(signal({ page: 'try', lang: 'en' }, 'view'), undefined);
    assert.equal(signal(scope, 'search_miss').name, 'ax_obstacle');
    assert.equal(signal(scope, 'search_recovered').name, 'ax_recovery');
    assert.equal(signal(scope, 'repo_invalid').name, 'ax_obstacle');
    assert.equal(signal(scope, 'repo_valid').name, 'ax_install');
    assert.deepEqual(signal(scope, 'search_miss', { query: 'credentials', pain: 'quota' }).params,
        { ax_surface: 'site', ax_page: 'many-agents', ax_lang: 'zh_tw', ax_step: 'search_miss' });
});

test('a browser privacy signal overrides a previous choice', () => {
    assert.ok(privacySignal({ globalPrivacyControl: true }));
    assert.ok(privacySignal({ doNotTrack: '1' }));
    assert.ok(privacySignal({ doNotTrack: 'yes' }));
    assert.equal(privacySignal({ doNotTrack: '0' }), false);
    assert.equal(privacySignal({}), false);
});
