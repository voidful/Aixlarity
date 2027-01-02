// Offline by default. --live reads only the relay's public pages and flags.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = file => readFileSync(new URL(file, import.meta.url), 'utf8');
const data = JSON.parse(read('metadata.json'));
const privacy = JSON.parse(read('privacy.json'));
const { apple, google, version, buildNumber, iosBuildNumber, packageName, bundleId } = data;
const site = 'https://mobile.aixlarity.com/';
const eula = 'https://www.apple.com/legal/internet-services/itunes/dev/stdeula/';
const stores = ['apple', 'google'];
const args = process.argv.slice(2);
assert.ok(!args.length || (args[0] === '--live' && args.slice(1).every(store => stores.includes(store))),
    'Usage: node mobile/store/check.mjs [--live [apple] [google]]');
assert.equal(data.schemaVersion, 1);
assert.equal(packageName, 'ai.aixlarity.mobile');
assert.equal(bundleId, packageName);
assert.ok(read('../pubspec.yaml').split(/\r?\n/).includes(`version: ${version}+${buildNumber}`));
// Play and App Store Connect advance independently. Do not accidentally
// reuse the Android version code for an iOS-only upload.
assert.ok(Number.isSafeInteger(iosBuildNumber) && iosBuildNumber > 0);
assert.ok(read('../README.md').includes(`flutter build ipa --release --build-number=${iosBuildNumber}`));
assert.ok(read('../ios/Runner.xcodeproj/project.pbxproj').includes(`PRODUCT_BUNDLE_IDENTIFIER = ${bundleId};`));
assert.ok(read('../android/app/build.gradle.kts').includes(`applicationId = "${packageName}"`));

function bounded(name, value, limit, bytes = false) {
    assert.equal(typeof value, 'string', name);
    assert.ok(value.trim().length && value.trim() === value, name);
    const size = bytes ? Buffer.byteLength(value, 'utf8') : [...value].length;
    assert.ok(size <= limit, `${name} ${size}/${limit}`);
    return size;
}
assert.equal(apple.appInfoLocalizations.length, 2);
assert.equal(apple.appStoreVersionLocalizations.length, 2);
assert.equal(google.listings.length, 2);
for (const [locale, language] of [['zh-Hant', 'zh-TW'], ['en-US', 'en-US']]) {
    const info = apple.appInfoLocalizations.find(item => item.locale === locale);
    const page = apple.appStoreVersionLocalizations.find(item => item.locale === locale);
    const listing = google.listings.find(item => item.language === language);
    assert.ok(info && page && listing, locale);
    assert.equal(info.name, 'Aixlarity');
    assert.equal(listing.title, info.name);
    assert.equal(info.privacyPolicyUrl, site + 'privacy');
    assert.equal(page.supportUrl, site);
    assert.equal(page.marketingUrl, site);
    bounded('name', info.name, 30);
    bounded('subtitle', info.subtitle, 30);
    bounded('promotionalText', page.promotionalText, 170);
    const bytes = bounded('keywords', page.keywords, 100, true);
    for (const keyword of page.keywords.split(',')) {
        assert.ok(keyword.trim() === keyword && [...keyword].length > 2);
        assert.notEqual(keyword.toLowerCase(), info.name.toLowerCase());
    }
    const short = bounded('shortDescription', listing.shortDescription, 80);
    for (const description of [page.description, listing.fullDescription]) {
        bounded('description', description, 4000);
        assert.ok(description.includes('aixlarity 0.7.0'));
        assert.ok(description.includes(locale === 'zh-Hant' ? '離線試用，不用登入' : 'Try demo without signing in'));
        const zh = locale === 'zh-Hant';
        const free = description.split(zh ? '免費版\n' : 'Free plan\n')[1]?.split('\n\n')[0];
        assert.ok(free?.includes(zh ? '簡要進度' : 'basic progress'));
        assert.doesNotMatch(free, /暫停|預算|pause|budget/i);
        assert.ok(description.includes(zh ? '需要詳細狀態或遠端操作時，請訂閱 Pro' :
            'Detailed status and remote controls require Pro'));
        for (const part of ['Aixlarity Pro', site + 'privacy',
            ...(zh ? ['月繳', '年繳', '自動續訂', '回復購買項目', '取消', '五台'] :
                ['monthly', 'annual', 'renew automatically', 'Restore purchases', 'Cancel', 'five computers'])]) {
            assert.ok(description.includes(part), locale + ' / ' + part);
        }
        assert.doesNotMatch(description, /沒有販售訂閱|No subscriptions|demo only|NT\$|US\$/i);
    }
    assert.ok(page.description.includes(eula) && page.description.includes('App Store'));
    assert.ok(page.description.includes(locale === 'zh-Hant' ? '24 小時' : '24 hours'));
    assert.ok(listing.fullDescription.includes('Google Play'));
    assert.doesNotMatch(listing.fullDescription, /App Store|Apple|24 hours|24 小時/);
    console.log(`${locale} / ${language} · Apple keywords ${bytes} bytes · Play short description ${short} characters`);
}
assert.equal(google.supportUrl, site);
assert.equal(google.supportEmail, 'support@eric-lam.com');
assert.equal(privacy.scope.privacyContact, google.supportEmail);
const mailto = `href="mailto:${google.supportEmail}">${google.supportEmail}</a>`;
function checkSupport(html, source) {
    // A working contact needs both a readable address and a matching mailto
    // target in each language, including when scripts are blocked.
    assert.ok(html.includes('id="support"'), source);
    assert.equal(html.split(mailto).length - 1, 2, 'Check both email links in ' + source);
}
checkSupport(read('../../cloud/src/pages.ts'), 'cloud/src/pages.ts');
for (const file of ['README.md', '../README.md']) {
    assert.ok(read(file).includes('mailto:' + google.supportEmail), file);
}
assert.equal(google.accountDeletionUrl, site + 'delete');
assert.equal(google.privacyPolicyUrl, site + 'privacy');
bounded('Apple review notes', apple.reviewNotes, 4000, true);
bounded('Play access instructions', google.reviewNotes, 500); // Our concise English version.
for (const [notes, platform] of [[apple.reviewNotes, 'Apple'], [google.reviewNotes, 'Google Play']]) {
    for (const label of ['Only the Aixlarity review account supplied to ' + platform, 'test purchases',
        'See store prices', 'Restore purchases', 'monthly', 'yearly']) assert.ok(notes.includes(label), label);
}
const ui = ['main', 'welcome', 'compose', 'access', 'dashboard', 'common', 'dispatch', 'account']
    .map(name => read('../lib/' + name + '.dart')).join('\n');
for (const label of ['Try demo without signing in', 'Sign up free or sign in', 'Create a free account', 'Sign in with a recovery code',
    'Dispatch preview', 'Link desktop', 'Review deletion', 'Delete permanently', '離線試用，不用登入', '派工預覽',
    'See store prices', '查看商店價格', 'Restore purchases', '回復購買項目', eula]) {
    assert.ok(ui.includes(label), 'Check app label ' + label);
    assert.ok(JSON.stringify(data).includes(label), 'Review instructions missing ' + label);
}
for (const language of ['zh-TW', 'en-US']) {
    bounded('Play release notes (' + language + ')', google.releaseNotes[language], 500);
}
assert.equal(privacy.scope.app, packageName);
assert.equal(privacy.scope.version, version);
assert.equal(privacy.scope.buildNumber, buildNumber);
assert.equal(privacy.scope.iosBuildNumber, iosBuildNumber);
assert.equal(privacy.scope.configUrl, site + 'v1/config');
assert.deepEqual(privacy.scope.flags, { recovery: true, email: false, billing: false });
const proxy = read('../../cloud/src/index.ts');
assert.ok(proxy.includes('store !== undefined && billingReady(env, store)'), 'legacy billing suppression');
for (const store of stores) {
    assert.equal(privacy.scope.storeConfigUrls[store], site + 'v1/config?store=' + store);
    assert.ok(proxy.includes('?store=' + store));
    assert.ok(read('../README.md').includes('/v1/config?store=' + store));
}
const orders = privacy.flows.find(flow => flow.id === 'purchases');
assert.ok(orders.appleCandidates.types.includes('Purchase History'));
assert.ok(orders.googleCandidates.types.includes('Financial info / Purchase history'));
assert.ok(!privacy.offByConfiguration.some(flow => flow.id === 'purchases'));
for (const period of ['monthly', 'yearly']) {
    const sku = packageName + '.pro.' + period;
    assert.ok(read('../lib/storefront.dart').includes(sku), sku);
    assert.ok(read('../README.md').includes(sku), sku);
}
assert.equal(google.dataDeletionUrl, site + 'unlink');
assert.equal(privacy.deletion.url, google.accountDeletionUrl);
assert.equal(privacy.status, 'review_required');
assert.ok(Object.values(privacy.ownerDeclarations).every(value => value === null));
for (const item of [privacy.relay, privacy.deletion, ...privacy.flows]) {
    for (const path of item.sources) assert.ok(read('../../' + path).length, path);
}
console.log(`Aixlarity ${version} · Android ${buildNumber} · iOS ${iosBuildNumber} · local checks passed`);

if (args.includes('--live')) {
    for (const path of ['', 'privacy', 'terms', 'delete', 'unlink', 'v1/config',
        ...stores.map(store => 'v1/config?store=' + store)]) {
        const url = site + path;
        const response = await fetch(url, {
            method: 'GET', redirect: 'error', credentials: 'omit', signal: AbortSignal.timeout(10000),
        });
        assert.equal(response.status, 200, url);
        if (path.startsWith('v1/config')) {
            const store = new URL(url).searchParams.get('store');
            const flags = await response.json();
            // A staged release can enable each store independently. The old
            // route must still hide subscriptions on submitted free builds.
            assert.equal(typeof flags.billing, 'boolean');
            assert.deepEqual(flags, { ...privacy.scope.flags, billing: store ? flags.billing : false }, url);
            if (args.includes(store)) assert.equal(flags.billing, true, store + ' billing is disabled');
            console.log(`${store ?? 'legacy'} billing=${flags.billing}`);
        } else {
            const html = await response.text();
            checkSupport(html, url);
            if (!path) assert.ok(html.includes('0.7.0'), url);
            if (path === 'unlink') {
                assert.ok(html.includes('select Unlink and confirm'), url);
                assert.ok(!html.includes('<form'), url);
            }
            if (path === 'delete') assert.ok(html.includes('id="erase"'), url);
        }
        console.log('Checked ' + url);
    }
}
