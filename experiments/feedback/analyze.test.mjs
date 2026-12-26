import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import schema from './feedback.js';
import { analyze, draft, fromIssues } from './analyze.mjs';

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

test('empty input reports zero participants, no percentage and an unmet target', () => {
    const report = analyze([]);
    assert.equal(report.goal.reviewedPeople, 0);
    assert.equal(report.goal.peopleStillNeeded, 500);
    assert.equal(report.goal.allReviewedTopAndPreferred, null);
    assert.equal(report.goal.met, false);
    assert.equal(report.reviewed.pairedFirstChoiceShare, null);
    assert.equal(report.selfReported.topRatingShare, null);
});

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
    const unchecked = fromIssues([{ ...issue, body: issue.body.replace('[x]', '[ ]') }]);
    assert.equal(analyze(unchecked).intake.invalid, 1);
    const withdrawn = fromIssues([{ ...issue, body: issue.body.replace(consent, 'I withdraw consent.') }]);
    assert.equal(analyze(withdrawn, checked(entries)).review.stale, 1);
    assert.equal(analyze(withdrawn, checked(entries)).reviewed.n, 0);
});

test('CLI can match local evidence after reformatting but detects edits and missing sources', t => {
    const dir = mkdtempSync(join(tmpdir(), 'aix-feedback-'));
    t.after(() => rmSync(dir, { recursive: true, force: true }));
    const cli = (...args) => JSON.parse(execFileSync(process.execPath,
        [fileURLToPath(new URL('analyze.mjs', import.meta.url)), ...args], { encoding: 'utf8' }));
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
    writeFileSync(file, JSON.stringify({ ...answer, choice: 'tie' }));
    assert.equal(cli('--responses', dir, '--review', review).review.stale, 1);
    assert.equal(cli('--review', review).reviewed.n, 0);
});
