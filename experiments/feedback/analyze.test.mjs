import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import schema from './feedback.js';
import { analyze, draft, fromIssues } from './analyze.mjs';
import { website } from '../../cloud/feedback/report.mjs';

// In-memory fixtures exercise classification only. Never store them as evidence.
function fixture(n, overrides = {}) {
    const answer = {
        schema: 'aixlarity.feedback.v1', consent: true, id: n.toString(16).padStart(32, '0'),
        source: 'real', task: 'fix', domain: 'mobile', surface: 'desktop',
        progress: 'yes', action: 'partial', blocker: 'conflict', outcome: 'rework',
        satisfaction: '5', alternative: 'cursor', otherSatisfaction: '4', choice: 'aixlarity', ...overrides,
    };
    if (answer.alternative === 'none') {
        delete answer.choice;
        delete answer.otherSatisfaction;
    }
    return { receipt: 'private-' + n, answer };
}

function checked(entries) {
    return draft(entries).map((entry, index) => ({ ...entry, person: 'p' + (index + 1), checkedRealUse: true }));
}

function current(n, overrides = {}) {
    return fixture(n, { schema: 'aixlarity.feedback.v2', build: 'app-v0.7.0', ...overrides });
}

const phone = { surface: 'ios', build: 'mobile-1.0.0-1', task: 'monitor', domain: 'web' };

test('private web responses are self-reports until reviewed, with no second vote for an email copy', () => {
    const local = current(1);
    const replies = website(() => [{ seq: 34, answer: JSON.stringify(local.answer) }]);
    assert.equal(replies[0].receipt, 'web-34');
    const initial = analyze([local, ...replies]);
    assert.equal(initial.reviewed.n, 0);
    assert.equal(initial.selfReported.n, 1);
    const decisions = checked(replies);
    assert.equal(analyze(replies, decisions).reviewed.n, 1);
    const withdrawn = analyze([local], decisions);
    assert.equal(withdrawn.reviewed.n, 0);
    assert.equal(withdrawn.review.stale, 1);
});

test('a paginated inbox tolerates receipt gaps and rejects withdrawals during a read', () => {
    const rows = Array.from({ length: 501 }, (_, i) =>
        ({ seq: i * 2 + 1, answer: JSON.stringify(current(i + 1).answer) }));
    function read(total) {
        return sql => {
            if (sql.includes('COUNT(*)')) return [{ total }];
            const after = Number(sql.match(/seq > (\d+)/)[1]);
            return rows.filter(row => row.seq > after).slice(0, 500);
        };
    }
    const responses = website(read(501));
    assert.equal(responses.at(-1).receipt, 'web-1001');
    assert.equal(analyze(responses).goal.met, false);
    assert.throws(() => website(read(500)), /inbox changed/);
    assert.throws(() => website(() => [{ seq: -1 }]), /sequence/);
});

test('empty input reports zero participants, no percentage and an unmet target', () => {
    const report = analyze([]);
    assert.equal(report.goal.reviewedPeople, 0);
    assert.equal(report.goal.peopleStillNeeded, 500);
    assert.equal(report.goal.allReviewedTopAndPreferred, null);
    assert.equal(report.goal.met, false);
    assert.equal(report.goal.singleBuildMet, false);
    assert.equal(report.goal.singleBuild, null);
    assert.deepEqual(report.reviewed.byBuild, {});
    assert.equal(report.reviewed.pairedFirstChoiceShare, null);
    assert.equal(report.selfReported.topRatingShare, null);
});

test('existing review sheets remain valid and v1 cannot acquire v2 fields or choices', () => {
    const saved = {
        receipt: 'private-1', person: 'p1', checkedRealUse: true,
        sha256: 'e32b001432cb8077fa71cd4f016dc0c51bf7271f838605f84ed07d81740c3dba',
    };
    const { reviewed, goal } = analyze([fixture(1)], [saved]);
    assert.equal(reviewed.byBuild.legacy.n, 1);
    assert.equal(goal.singleBuild, null);
    for (const extra of [{ build: 'app-v0.6.0' }, { surface: 'ios' }, { task: 'monitor' }, { blocker: 'pairing' }])
        assert.equal(schema.validate(fixture(1, extra).answer), null);
});

test('Muse Code and Grok Build retain their own comparisons without relabelling older votes', () => {
    const build = 'app-v0.10.0';
    const entries = [
        current(1, { build, alternative: 'muse', choice: 'alternative', satisfaction: '3', task: 'monitor', domain: 'web' }),
        current(2, { build, alternative: 'grok', choice: 'tie', otherSatisfaction: '5', task: 'steer' }),
        current(3, { build, alternative: 'muse' }),
        fixture(4, { alternative: 'cursor' }),
        fixture(5, { alternative: 'other' }),
    ];
    const { reviewed } = analyze(entries, checked(entries));
    assert.equal(reviewed.n, 5);
    assert.equal(reviewed.byAlternative.muse.paired, 2);
    assert.equal(reviewed.byAlternative.muse.choice.alternative, 1);
    assert.equal(reviewed.byAlternative.muse.topAndPreferred, 1);
    assert.equal(reviewed.byAlternative.muse.byTask.monitor.choice.alternative, 1);
    assert.equal(reviewed.byAlternative.muse.byDomain.mobile.topAndPreferred, 1);
    assert.equal(reviewed.byAlternative.muse.byDomain.web.topAndPreferred, 0);
    assert.equal(reviewed.byBuild[build].byAlternative.grok.byTask.steer.choice.tie, 1);
    assert.equal(reviewed.byAlternative.grok.byTask.monitor, undefined);
    assert.equal(reviewed.byBuild[build].byAlternative.grok.choice.tie, 1);
    assert.equal(reviewed.byAlternative.grok.topAndPreferred, 0);
    assert.equal(reviewed.byBuild.legacy.byAlternative.cursor.n, 1);
    assert.equal(reviewed.byBuild.legacy.byAlternative.other.n, 1);
    for (const alternative of ['muse', 'grok'])
        assert.equal(schema.validate(fixture(6, { alternative }).answer), null);
});

test('the form lists current surfaces while historical replies retain their original digest', () => {
    assert.deepEqual(schema.questions.surface[3].map(([id]) => id),
        ['desktop', 'browser', 'cli', 'ios', 'android', 'other']);
    const older = fixture(1, { surface: 'ide' });
    const recent = current(2, { surface: 'ide', build: 'source' });
    assert.equal(schema.validate(recent.answer), null);
    assert.deepEqual(schema.validate(older.answer), older.answer);
    assert.deepEqual(schema.validate(recent.answer, { archived: true }), recent.answer);
    const entries = [older, recent];
    assert.equal(analyze(entries, checked(entries)).reviewed.bySurface.ide.n, 2);
    assert.equal(schema.validate({ ...recent.answer, surface: 'unlisted' }, { archived: true }), null);
});

test('build choices are closed and compatible with the surface and real mobile use', () => {
    const missing = current(1);
    delete missing.answer.build;
    assert.equal(schema.validate(missing.answer), null);
    for (const wrong of [
        { build: 'app-v9.9.9' }, { build: '/private/path' }, { build: phone.build },
        { surface: 'android', connection: 'linked' }, { surface: 'ide' }, { connection: 'linked' },
        phone, { ...phone, connection: 'demo' }, { ...phone, source: 'demo', connection: 'linked' },
        { ...phone, connection: 'linked', pairingCode: '123456' },
    ]) assert.equal(schema.validate(current(1, wrong).answer), null);
    for (const build of ['source', 'unknown']) {
        const entries = [current(1, { build })];
        const { goal, reviewed } = analyze(entries, checked(entries));
        assert.equal(goal.singleBuild, null);
        assert.equal(reviewed.byBuild[build].n, 1);
    }
});

test('the current CLI release leads the desktop family and retains reviewed 0.7.0 records', () => {
    const manifest = readFileSync(new URL('../../crates/aixlarity-cli/Cargo.toml', import.meta.url), 'utf8');
    const build = 'app-v' + manifest.match(/^version = "(\d+\.\d+\.\d+)"$/m)[1];
    const surfaces = ['desktop', 'browser', 'cli'];
    for (const surface of surfaces) {
        const versions = schema.builds(surface).map(([id]) => id);
        assert.equal(versions[0], build);
        assert.equal(new Set(versions).size, versions.length);
        assert.ok(versions.includes('app-v0.14.0'));
        assert.ok(versions.includes('app-v0.13.0'));
        assert.ok(versions.includes('app-v0.12.1'));
        assert.ok(versions.includes('app-v0.12.0'));
        assert.ok(versions.includes('app-v0.11.0'));
        assert.ok(versions.includes('app-v0.10.0'));
        assert.ok(versions.includes('app-v0.9.0'));
        assert.ok(versions.includes('app-v0.8.0'));
        assert.ok(versions.includes('app-v0.7.0'));
    }
    const entries = [current(1), ...surfaces.map((surface, i) => current(i + 2, { surface, build }))];
    const result = analyze(entries, checked(entries));
    assert.equal(result.reviewed.byBuild[build].n, 3);
    assert.equal(result.reviewed.byBuild['app-v0.7.0'].n, 1);
    assert.equal(result.goal.singleBuild, null);
    for (const surface of ['ide', 'ios', 'android', 'other'])
        assert.ok(!schema.builds(surface).some(([id]) => id === build));
});

test('separate phone previews and desktop releases from project type, keeping failed connections', () => {
    const entries = [
        fixture(1), current(2, { ...phone, source: 'demo' }), current(3, { ...phone, source: 'simulation' }),
        current(4, { ...phone, connection: 'linked', task: 'steer', blocker: 'sync' }),
        current(5, { ...phone, surface: 'android', connection: 'attempted', blocker: 'pairing',
            satisfaction: '1', outcome: 'blocked', alternative: 'none' }),
        current(6), current(7, { surface: 'cli', build: 'app-v0.6.0', choice: 'tie' }),
    ];
    const { goal, reviewed, selfReported, intake } = analyze(entries, checked(entries));
    assert.equal(intake.demo, 1);
    assert.equal(intake.simulation, 1);
    assert.equal(reviewed.n, 5);
    assert.equal(selfReported.n, 5);
    assert.equal(reviewed.byDomain.mobile.n, 3);
    assert.equal(reviewed.byDomain.web.n, 2);
    assert.equal(reviewed.byBuild.legacy.n, 1);
    assert.equal(reviewed.byBuild['app-v0.6.0'].byAlternative.cursor.choice.tie, 1);
    assert.equal(reviewed.byBuild['app-v0.7.0'].topAndPreferred, 1);
    const mobile = reviewed.byBuild[phone.build];
    assert.deepEqual(mobile.connection, { linked: 1, attempted: 1 });
    assert.equal(mobile.bySurface.android.blocker.pairing, 1);
    assert.equal(mobile.bySurface.ios.blocker.sync, 1);
    assert.equal(mobile.byAlternative.none.outcome.blocked, 1);
    assert.equal(mobile.paired, 1);
    assert.equal(mobile.allTopAndPreferredShare, 0.5);
    assert.equal(goal.singleBuild, null);
    assert.equal(goal.allReviewedTopAndPreferred, false);
});

test('a single-build claim requires one known build and the entire reviewed cohort', () => {
    const entries = Array.from({ length: 500 }, (_, i) => current(i + 1));
    const original = checked(entries);
    const { goal } = analyze(entries, original);
    assert.equal(goal.singleBuild, 'app-v0.7.0');
    assert.equal(goal.singleBuildMet, true);
    entries[0].answer.build = 'app-v0.6.0';
    const revised = analyze(entries, original);
    assert.equal(revised.review.stale, 1);
    assert.equal(revised.goal.singleBuildMet, false);
    const mixed = analyze(entries, checked(entries));
    assert.equal(mixed.goal.met, true);
    assert.equal(mixed.goal.singleBuild, null);
    assert.equal(mixed.goal.singleBuildMet, false);
    const alias = checked(entries);
    alias[0].person = alias[1].person;
    const disputed = analyze(entries, alias);
    assert.equal(disputed.review.disputedPeople, 1);
    assert.equal(disputed.reviewed.n, 498);
    assert.equal(disputed.goal.singleBuildMet, false);
});

test('phone previews 1, 2 and 3 remain distinct, including when the reported build changes', () => {
    const earlier = current(1, { ...phone, connection: 'linked', choice: 'tie' });
    const newer = current(2, { ...phone, connection: 'linked', build: 'mobile-1.0.0-2' });
    const entries = [earlier, newer];
    const original = checked(entries);
    const latest = current(3, { ...phone, build: 'mobile-1.0.0-3', surface: 'android',
        connection: 'attempted', outcome: 'blocked', alternative: 'none', satisfaction: '1' });
    const nextReview = { ...draft([latest])[0], person: 'p3', checkedRealUse: true };
    const { reviewed, goal } = analyze([...entries, latest], [...original, nextReview]);
    assert.equal(reviewed.byBuild['mobile-1.0.0-1'].bySurface.ios.choice.tie, 1);
    assert.equal(reviewed.byBuild['mobile-1.0.0-2'].bySurface.ios.topAndPreferred, 1);
    assert.equal(reviewed.byBuild['mobile-1.0.0-3'].bySurface.android.outcome.blocked, 1);
    assert.equal(reviewed.n, 3);
    assert.equal(reviewed.paired, 2);
    assert.equal(goal.singleBuild, null);
    earlier.answer.build = newer.answer.build;
    assert.equal(analyze(entries, original).review.stale, 1);
    assert.equal(analyze(entries, checked(entries)).goal.singleBuild, 'mobile-1.0.0-2');
});

test('iOS build 4 is separate from Android build 3 and cannot be reported on Android', () => {
    const ios = current(1, { ...phone, build: 'mobile-1.0.0-4', connection: 'linked' });
    const android = current(2, { ...phone, build: 'mobile-1.0.0-3', surface: 'android', connection: 'linked' });
    const wrong = current(3, { ...phone, build: ios.answer.build, surface: 'android', connection: 'linked' });
    const entries = [ios, android, wrong];
    const { intake, reviewed } = analyze(entries, checked(entries));
    assert.equal(schema.validate(wrong.answer), null);
    assert.equal(intake.invalid, 1);
    assert.equal(reviewed.n, 2);
    assert.equal(reviewed.byBuild[ios.answer.build].bySurface.ios.n, 1);
    assert.equal(reviewed.byBuild[android.answer.build].bySurface.android.n, 1);
});

test('the newest feedback choice matches each store build', () => {
    const meta = JSON.parse(readFileSync(new URL('../../mobile/store/metadata.json', import.meta.url), 'utf8'));
    for (const [surface, build] of [['ios', meta.iosBuildNumber], ['android', meta.buildNumber]]) {
        assert.equal(schema.builds(surface)[0][0], `mobile-${meta.version}-${build}`);
    }
});

for (const build of ['mobile-1.0.0-5', 'mobile-1.0.0-6', 'mobile-1.0.0-7']) {
    test(build + ' keeps each platform’s results distinct', () => {
        const entries = [
            current(1, { ...phone, build, connection: 'linked' }),
            current(2, { ...phone, build, surface: 'android', connection: 'attempted',
                outcome: 'blocked', alternative: 'none', satisfaction: '1' }),
        ];
        for (const [surface, versions] of [['ios', [7, 6, 5, 4, 3, 2, 1]], ['android', [7, 6, 5, 3, 2, 1]]]) {
            assert.deepEqual(schema.builds(surface).map(([value]) => value).filter(id => id.startsWith('mobile-')),
                versions.map(number => `mobile-1.0.0-${number}`));
        }
        const { reviewed, goal } = analyze(entries, checked(entries));
        assert.equal(goal.singleBuild, build);
        assert.equal(reviewed.n, 2);
        assert.equal(reviewed.byBuild[build].bySurface.ios.topAndPreferred, 1);
        assert.equal(reviewed.byBuild[build].bySurface.android.outcome.blocked, 1);
    });
}

test('500 simulations and a demo cannot enter a review sheet or either denominator', () => {
    const entries = Array.from({ length: 500 }, (_, i) => fixture(i + 1, { source: 'simulation' }));
    entries.push(fixture(501, { source: 'demo' }));
    assert.deepEqual(draft(entries), []);
    const { intake, selfReported, reviewed, goal } = analyze(entries);
    assert.equal(intake.simulation, 500);
    assert.equal(intake.demo, 1);
    assert.equal(selfReported.n, 0);
    assert.equal(reviewed.n, 0);
    assert.equal(goal.met, false);
});

test('target arithmetic requires every reviewed comparison, including the last respondent', () => {
    const entries = Array.from({ length: 500 }, (_, i) => fixture(i + 1));
    const sheet = checked(entries);
    assert.equal(analyze(entries, sheet.slice(0, 499)).goal.met, false);
    assert.equal(analyze(entries, sheet).goal.met, true);
    entries[499].answer.choice = 'tie';
    assert.equal(analyze(entries, checked(entries)).goal.met, false);
    entries.push(fixture(501));
    assert.equal(analyze(entries, checked(entries)).goal.met, false);
});

test('an unchecked or unpaired 500th response cannot satisfy the target on 0.10.0', () => {
    const build = 'app-v0.10.0';
    const entries = Array.from({ length: 500 }, (_, i) => current(i + 1, { build }));
    const sheet = checked(entries);
    assert.equal(analyze(entries, sheet).goal.singleBuildMet, true);
    sheet.at(-1).checkedRealUse = false;
    const pending = analyze(entries, sheet);
    assert.equal(pending.review.unconfirmedReceipts, 1);
    assert.equal(pending.goal.reviewedPeople, 499);
    assert.equal(pending.goal.met, false);
    entries[499] = current(500, { build, alternative: 'none' });
    const unpaired = analyze(entries, checked(entries));
    assert.equal(unpaired.goal.reviewedPeople, 500);
    assert.equal(unpaired.goal.topAndPreferred, 499);
    assert.equal(unpaired.reviewed.paired, 499);
    assert.equal(unpaired.goal.met, false);
    assert.equal(unpaired.goal.singleBuildMet, false);
});

test('consent, paired questions, allowed codes and the exact schema are required', () => {
    for (const overrides of [
        {schema: 'v2'}, {consent: false}, {consent: 'yes'}, {project: 'private'}, {id: 'contact'},
        {source: 'unknown'}, {satisfaction: '6'}, {domain: '__proto__'}, {choice: undefined},
    ]) assert.equal(schema.validate(fixture(1, overrides).answer), null);
    const stale = fixture(1);
    stale.answer.alternative = 'none';
    assert.equal(analyze([stale]).intake.invalid, 1);
    for (const [, en, zh, options] of Object.values(schema.questions)) {
        assert.ok(en && zh);
        assert.ok(options.every(([value, english, chinese]) => value && english && chinese));
    }
});

test('report all outcomes and both denominators, even with no preference or tied ratings', () => {
    const entries = [
        fixture(1), fixture(2, { otherSatisfaction: '5' }), fixture(3, { choice: 'tie' }),
        fixture(4, { alternative: 'none' }), fixture(5, { choice: 'unsure' }),
        fixture(6, { choice: 'alternative', satisfaction: '2', blocker: 'status', domain: 'web', outcome: 'stopped' }),
        fixture(7, { choice: 'neither', satisfaction: '1', progress: 'no' }),
    ];
    assert.equal(analyze(entries).reviewed.n, 0);
    const { reviewed, goal } = analyze(entries, checked(entries));
    assert.equal(reviewed.n, 7);
    assert.equal(reviewed.paired, 6);
    assert.equal(reviewed.topRating, 5);
    assert.equal(reviewed.firstChoice, 2);
    assert.equal(reviewed.topAndPreferred, 1);
    assert.equal(reviewed.pairedFirstChoiceShare, 2 / 6);
    assert.equal(reviewed.pairedTopAndPreferredShare, 1 / 6);
    assert.equal(reviewed.allTopAndPreferredShare, 1 / 7);
    assert.equal(reviewed.byDomain.web.blocker.status, 1);
    assert.equal(reviewed.byTask.fix.progress.no, 1);
    assert.equal(reviewed.bySurface.desktop.outcome.stopped, 1);
    assert.equal(reviewed.byAlternative.none.pairedFirstChoiceShare, null);
    assert.equal(goal.allReviewedTopAndPreferred, false);
});

test('duplicates, changed copies and multiple reports from one person cannot add votes', () => {
    const first = fixture(1);
    const copy = { ...first, receipt: 'issue-29' };
    const entries = [first, copy];
    const twoPeople = checked(entries);
    const onePerson = twoPeople.map(row => ({ ...row, person: 'p1' }));
    assert.equal(analyze(entries).intake.duplicateCopies, 1);
    assert.equal(analyze(entries).selfReported.n, 1);
    assert.equal(analyze(entries, onePerson).reviewed.n, 1);
    assert.equal(analyze(entries, twoPeople).review.disputedPeople, 2);
    assert.equal(analyze(entries, twoPeople).reviewed.n, 0);
    copy.answer = { ...first.answer, satisfaction: '1' };
    assert.equal(analyze(entries).intake.conflictingCodes, 1);
    assert.equal(analyze(entries).selfReported.n, 0);
    assert.equal(analyze(entries, onePerson).review.stale, 1);
    const renewed = [first, fixture(2)];
    const doubled = checked(renewed).map(row => ({ ...row, person: 'p1' }));
    assert.equal(analyze(renewed, doubled).reviewed.n, 0);
    assert.equal(analyze(renewed, doubled).review.repeatReceipts, 1);
    assert.throws(() => analyze(renewed, [...doubled, doubled[0]]));
    assert.throws(() => analyze([first, first]));
});

test('GitHub import requires an explicit public opt-in and omits identities', () => {
    const answer = fixture(1).answer;
    const template = readFileSync(new URL('../../.github/ISSUE_TEMPLATE/feedback.yml', import.meta.url), 'utf8');
    const consent = template.match(/- label: (I am sharing .+)/)[1];
    const issue = {
        number: 7, title: '[Task feedback] Aixlarity', author: 'private-username',
        body: ['### Aixlarity JSON', '', '```json', JSON.stringify(answer, null, 2), '```', '',
            '### Public response / 公開回覆', '', '- [x] ' + consent].join('\r\n'),
    };
    const entries = fromIssues([issue, { ...issue, title: 'unrelated' }]);
    assert.deepEqual(entries, [{ receipt: 'issue-7', answer }]);
    assert.ok(!JSON.stringify(analyze(entries, checked(entries))).includes(answer.id));
    const mobile = current(2, { ...phone, connection: 'linked' }).answer;
    const uploaded = fromIssues([{ ...issue, body: issue.body.replace(JSON.stringify(answer, null, 2), JSON.stringify(mobile)) }]);
    assert.equal(analyze(uploaded, checked(uploaded)).reviewed.byBuild[phone.build].connection.linked, 1);
    assert.equal(analyze(uploaded, checked(entries)).review.stale, 1);
    const unchecked = fromIssues([{ ...issue, body: issue.body.replace('[x]', '[ ]') }]);
    assert.equal(analyze(unchecked).intake.invalid, 1);
    const withdrawn = fromIssues([{ ...issue, body: issue.body.replace(consent, 'I withdraw consent.') }]);
    assert.equal(analyze(withdrawn, checked(entries)).review.stale, 1);
    assert.equal(analyze(withdrawn, checked(entries)).reviewed.n, 0);
    // An edited response containing two contradictory answers must not
    // still match an existing check just because the last field is unchanged.
    const ambiguous = fromIssues([{ ...issue, body: issue.body.replace('"alternative":',
        '"alternative": "none", "alternative":') }]);
    assert.equal(analyze(ambiguous, checked(entries)).reviewed.n, 0);
    assert.equal(analyze(ambiguous, checked(entries)).review.stale, 1);
});

test('CLI can match local evidence after reformatting but detects edits and missing sources', t => {
    const dir = mkdtempSync(join(tmpdir(), 'aix-feedback-'));
    t.after(() => rmSync(dir, { recursive: true, force: true }));
    const cli = (...args) => JSON.parse(execFileSync(process.execPath,
        [fileURLToPath(new URL('analyze.mjs', import.meta.url)), ...args], { encoding: 'utf8', stdio: 'pipe' }));
    const file = join(dir, 'private-1.json');
    const review = join(dir, 'review.txt');
    const { answer } = fixture(1);
    writeFileSync(file, JSON.stringify(answer));
    const sheet = cli('--responses', dir, '--draft');
    assert.equal(sheet[0].checkedRealUse, false);
    writeFileSync(review, JSON.stringify([{ ...sheet[0], checkedRealUse: true, person: 'p8' }]));
    writeFileSync(file, JSON.stringify(Object.fromEntries(Object.entries(answer).reverse()), null, 2));
    const reviewed = cli('--responses', dir, '--review', review);
    assert.equal(reviewed.reviewed.n, 1);
    assert.equal(reviewed.goal.met, false);
    const approved = readFileSync(review, 'utf8');
    writeFileSync(review, approved.replace('"checkedRealUse":true',
        '"checkedReal\\u0055se":false,"checkedRealUse":true'));
    assert.throws(() => cli('--responses', dir, '--review', review), /duplicate keys/);
    writeFileSync(review, approved);
    const issues = join(dir, 'issues.txt');
    writeFileSync(issues, JSON.stringify([{ title: 'Other issue', body: 'Note: "a:b" \\ path' }]));
    assert.equal(cli('--responses', dir, '--review', review, '--issues', issues).reviewed.n, 1);
    writeFileSync(file, JSON.stringify(answer).replace('"consent":true', '"consent":false,"consent":true'));
    const conflicting = cli('--responses', dir, '--review', review);
    assert.equal(conflicting.intake.invalid, 1);
    assert.equal(conflicting.review.stale, 1);
    assert.equal(conflicting.reviewed.n, 0);
    writeFileSync(file, JSON.stringify({ ...answer, choice: 'tie' }));
    assert.equal(cli('--responses', dir, '--review', review).review.stale, 1);
    assert.equal(cli('--review', review).reviewed.n, 0);
});

test('coordination problems use applicable denominators and count one person once across two gaps', () => {
    const rows = [
        current(1, { progress: 'no', action: 'no', outcome: 'blocked', alternative: 'none' }),
        current(2, { progress: 'na', action: 'partial', satisfaction: '3', outcome: 'stopped' }),
        current(3, { progress: 'partial', action: 'na', otherSatisfaction: '5' }),
        current(4, { progress: 'yes', action: 'yes', choice: 'unsure' }),
        current(5, { progress: 'na', action: 'na', task: 'test' }),
        current(6, { progress: 'no', action: 'no', domain: 'web' }),
        current(7, { domain: 'games', source: 'simulation' }),
        current(8, { domain: 'games', source: 'demo' }),
    ];
    const report = analyze(rows, checked(rows).slice(0, 5));
    const { coordination, reviewed } = report;
    assert.equal(coordination.n, 5);
    assert.equal(coordination.n, reviewed.n);
    assert.equal(coordination.eitherUnclear, 3);
    assert.equal(coordination.stoppedOrBlocked, 2);
    assert.deepEqual(coordination.progress, { applicable: 3, unclear: 2 });
    assert.deepEqual(coordination.action, { applicable: 3, unclear: 2 });
    assert.deepEqual(coordination.comparison, {
        unpaired: 1, belowFive: 1, equalFive: 1, otherChoice: 1, topAndPreferred: 1,
    });
    assert.equal(coordination.comparison.topAndPreferred, reviewed.topAndPreferred);
    assert.deepEqual(coordination.scenarios.map(r => [r.domain, r.task, r.n, r.eitherUnclear]),
        [['mobile', 'fix', 4, 3], ['mobile', 'test', 1, 0]]);
    assert.deepEqual(analyze(rows.reverse(), checked(rows).filter(r => r.receipt !== 'private-6')).coordination, coordination);
});

test('summary keeps incomplete tasks, omits small cross-tabs, and makes no claim for empty data', async () => {
    const { studySummary } = await import('./summary.mjs');
    const rows = Array.from({ length: 5 }, (_, i) =>
        current(i + 1, { task: 'monitor', action: 'na', outcome: 'blocked', progress: 'no', alternative: 'none' }));
    rows.push(current(6, { domain: 'hardware', task: 'steer', action: 'na', progress: 'na' }));
    const reviewed = analyze(rows, checked(rows));
    const tw = studySummary(reviewed, 'zh-TW');
    const en = studySummary(reviewed, 'en');
    assert.match(tw, /已核對 6 人/);
    assert.match(tw, /手機或平板應用程式 · 追蹤代理或查看進度 · 5\/5/);
    assert.match(tw, /沒有適用的回覆/);
    assert.match(en, /Mobile app · Track agents or check progress · 5\/5/);
    assert.match(en, /blocked or stopped 5\/6/);
    assert.match(en, /No same-task comparison · 5/);
    assert.doesNotMatch(en, /hardware|embedded|private-|NaN|Infinity|0\/0/i);
    assert.doesNotMatch(tw, /硬體|嵌入式|private-|NaN|Infinity|0\/0/);
    for (const {answer} of rows) assert.ok(!tw.includes(answer.id) && !en.includes(answer.id));
    const cli = (...args) => execFileSync(process.execPath, [fileURLToPath(new URL('analyze.mjs', import.meta.url)),
        '--summary', ...args], { encoding: 'utf8', stdio: 'pipe' });
    assert.match(cli('zh-TW'), /無法判斷滿意度/);
    assert.match(cli('en'), /Satisfaction is unknown/);
    assert.throws(() => cli('zh-TW', '--draft'), /separately/);
    assert.throws(() => cli('fr'), /summary/);
});
