#!/usr/bin/env node
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import schema from './feedback.js';
import { studySummary } from './summary.mjs';

// Markdown in an issue remains editable after the form is submitted. A
// checked box under a different statement cannot attest to this consent.
const publicConsent = 'I am sharing my own experience publicly and agree to aggregate reporting. 我自願公開自己的使用經驗，並同意納入彙整統計。';

const { parse } = schema;

// Keep GitHub accounts, comments and file contents out of both the report and
// its review sheet. Only an issue number or a local receipt identifies a source.
export function fromIssues(issues) {
    if (!Array.isArray(issues)) throw Error('Expected an array of issues.');
    return issues.filter(issue => String(issue?.title).startsWith('[Task feedback]')).map(issue => {
        const lines = String(issue.body).split(/\r?\n/).map(line => line.trim()).filter(Boolean);
        const agreed = lines[0] === '### Aixlarity JSON' && lines[1] === '```json' &&
            lines.at(-3) === '```' && lines.at(-2) === '### Public response / 公開回覆' &&
            /^- \[[xX]\] /.test(lines.at(-1)) && lines.at(-1).slice(6) === publicConsent;
        return { receipt: 'issue-' + issue.number, answer: agreed ? parse(lines.slice(2, -3).join('\n')) : null };
    });
}

function fraction(count, total) {
    return total ? count / total : null;
}

function group(rows, key) {
    const groups = new Map();
    for (const row of rows) {
        const value = row[key];
        if (!groups.has(value)) groups.set(value, []);
        groups.get(value).push(row);
    }
    return groups;
}

function tally(rows, key) {
    return Object.fromEntries([...group(rows, key)].map(([name, group]) => [name, group.length]));
}

// Keep ties and "unsure" in the paired denominator. A stated preference can
// coexist with a tied satisfaction score, so report the stronger claim separately.
function comparison(row) {
    if (row.alternative === 'none') return 'unpaired';
    if (row.satisfaction !== '5') return 'belowFive';
    if (row.otherSatisfaction === '5') return 'equalFive';
    if (row.choice !== 'aixlarity') return 'otherChoice';
    return 'topAndPreferred';
}

function counts(rows) {
    const paired = rows.filter(row => row.alternative !== 'none');
    const firstChoice = paired.filter(row => row.choice === 'aixlarity');
    const topAndPreferred = firstChoice.filter(row => comparison(row) === 'topAndPreferred').length;
    const topRating = rows.filter(row => row.satisfaction === '5').length;
    return {
        n: rows.length, paired: paired.length, unpaired: rows.length - paired.length,
        topRating, firstChoice: firstChoice.length, topAndPreferred,
        topRatingShare: fraction(topRating, rows.length),
        pairedFirstChoiceShare: fraction(firstChoice.length, paired.length),
        pairedTopAndPreferredShare: fraction(topAndPreferred, paired.length),
        allTopAndPreferredShare: fraction(topAndPreferred, rows.length),
        satisfaction: tally(rows, 'satisfaction'), otherSatisfaction: tally(paired, 'otherSatisfaction'),
        choice: tally(paired, 'choice'), outcome: tally(rows, 'outcome'), blocker: tally(rows, 'blocker'),
        progress: tally(rows, 'progress'), action: tally(rows, 'action'),
        connection: tally(rows.filter(row => row.connection), 'connection'),
    };
}

// Preserve the distinction between a person who sometimes struggled to
// follow the team and a person for whom the question never came up.
function visibility(rows) {
    const item = key => {
        const applicable = rows.filter(row => row[key] !== 'na');
        return { applicable: applicable.length, unclear: applicable.filter(row => row[key] !== 'yes').length };
    };
    const unclear = rows.filter(row => ['progress', 'action'].some(key => ['partial', 'no'].includes(row[key])));
    return {
        n: rows.length, progress: item('progress'), action: item('action'), eitherUnclear: unclear.length,
        stoppedOrBlocked: rows.filter(row => ['blocked', 'stopped'].includes(row.outcome)).length,
        comparison: tally(rows.map(row => ({ reason: comparison(row) })), 'reason'),
    };
}

function coordination(rows) {
    // The same product can be easy to build and hard to supervise. Never
    // collapse those two tasks into one diagnosis for the product.
    const scenarios = [];
    for (const [domain, products] of group(rows, 'domain')) {
        for (const [task, matching] of group(products, 'task')) {
            scenarios.push({ domain, task, ...visibility(matching) });
        }
    }
    scenarios.sort((a, b) => b.eitherUnclear - a.eitherUnclear || b.stoppedOrBlocked - a.stoppedOrBlocked ||
        b.n - a.n || a.domain.localeCompare(b.domain, 'en') || a.task.localeCompare(b.task, 'en'));
    return { ...visibility(rows), scenarios };
}

function breakdown(rows) {
    const by = (key, groupRows = rows) => Object.fromEntries([...group(groupRows, key)]
        .map(([value, members]) => [value, counts(members)]));
    // A comparison about monitoring a deployment can hide a very different
    // experience when writing code. Never pool the two to infer either one.
    const alternatives = members => Object.fromEntries([...group(members, 'alternative')]
        .map(([tool, records]) => [tool, {
            ...counts(records), byTask: by('task', records), byDomain: by('domain', records),
        }]));
    // Group only after checking the original digest and resolving people
    // across versions. A person using two builds still gets one primary vote.
    const byBuild = {};
    for (const [build, members] of group(rows, 'build')) {
        byBuild[build ?? 'legacy'] = {
            ...counts(members), bySurface: by('surface', members), byAlternative: alternatives(members),
        };
    }
    return { ...counts(rows), byDomain: by('domain'), byTask: by('task'), bySurface: by('surface'),
        byAlternative: alternatives(rows), byBuild };
}

function digest(answer) {
    return createHash('sha256').update(JSON.stringify(answer)).digest('hex');
}

function inspect(entries) {
    const receipts = new Set();
    const intake = { received: entries.length, invalid: 0, demo: 0, simulation: 0, realClaims: 0 };
    const eligible = [];
    for (const { receipt, answer } of entries) {
        if (!/^(issue|private|web)-[1-9]\d{0,11}$/.test(receipt) || receipts.has(receipt)) {
            throw Error('Use one unique issue-N or private-N receipt for each source. Website receipts are reserved.');
        }
        receipts.add(receipt);
        const record = schema.validate(answer, { archived: true });
        if (!record) intake.invalid++;
        else if (record.source !== 'real') intake[record.source]++;
        else {
            eligible.push({ receipt, record, sha256: digest(record) });
            intake.realClaims++;
        }
    }
    return { intake, eligible };
}

export function draft(entries) {
    return inspect(entries).eligible.map(({ receipt, sha256 }) =>
        ({ receipt, sha256, person: '', checkedRealUse: false }));
}

function reviewSources(eligible, sheet) {
    if (!Array.isArray(sheet)) throw Error('Expected a JSON array of review rows without duplicate keys.');
    const current = new Map(eligible.map(entry => [entry.receipt, entry]));
    const accepted = [];
    let stale = 0;
    const seen = new Set();
    for (const entry of sheet) {
        if (typeof entry?.checkedRealUse !== 'boolean' || seen.has(entry.receipt)) {
            throw Error('Each review receipt needs a single true/false decision.');
        }
        seen.add(entry.receipt);
        if (!entry.checkedRealUse) continue;
        if (typeof entry.person !== 'string' || !/^p[1-9]\d{0,8}$/.test(entry.person)) {
            throw Error('Assign a stable participant alias such as p1 before checking a receipt.');
        }
        const match = current.get(entry.receipt);
        if (!match || match.sha256 !== entry.sha256) {
            stale++;
            continue;
        }
        accepted.push({ ...match.record, person: entry.person });
    }

    // No automatic "best answer" rule. If the same copy was attributed to two
    // people or a person has two different approved answers, resolve it locally.
    const disputed = new Set();
    for (const rows of group(accepted, 'id').values()) {
        if (new Set(rows.map(row => row.person)).size > 1) {
            for (const row of rows) disputed.add(row.person);
        }
    }
    const primary = [];
    for (const [person, rows] of group(accepted, 'person')) {
        if (new Set(rows.map(digest)).size > 1) disputed.add(person);
        if (!disputed.has(person)) primary.push(rows[0]);
    }
    return {
        primary,
        review: {
            stale, matchedReceipts: accepted.length, unconfirmedReceipts: eligible.length - accepted.length,
            disputedPeople: disputed.size,
            repeatReceipts: accepted.length - group(accepted, 'person').size,
        },
    };
}

export function analyze(entries, sheet = []) {
    const { intake, eligible } = inspect(entries);
    const unique = new Map(eligible.map(({ record, sha256 }) => [sha256, record]));
    intake.duplicateCopies = eligible.length - unique.size;
    const codes = [...group(unique.values(), 'id').values()];
    intake.conflictingCodes = codes.filter(rows => rows.length > 1).length;
    const selfReported = breakdown(codes.filter(rows => rows.length === 1).flat());
    const { primary, review } = reviewSources(eligible, sheet);
    const reviewed = breakdown(primary);
    const target = 500;
    const met = reviewed.n >= target && reviewed.topAndPreferred === reviewed.n && !review.stale && !review.disputedPeople;
    const builds = Object.keys(reviewed.byBuild);
    const singleBuild = builds.length === 1 && !['legacy', 'source', 'unknown'].includes(builds[0]) ? builds[0] : null;
    return {
        intake, review,
        goal: {
            target, reviewedPeople: reviewed.n, topAndPreferred: reviewed.topAndPreferred,
            peopleStillNeeded: Math.max(0, target - reviewed.n),
            allReviewedTopAndPreferred: reviewed.n ? reviewed.n === reviewed.topAndPreferred : null,
            met, singleBuild, singleBuildMet: met && singleBuild !== null,
        },
        coordination: coordination(primary), reviewed, selfReported,
    };
}

async function run() {
    const { values } = parseArgs({ options: {
        responses: { type: 'string' }, issues: { type: 'string' }, review: { type: 'string' }, draft: { type: 'boolean' },
        online: { type: 'boolean' }, summary: { type: 'string' },
    } });
    if (values.summary !== undefined && (!['zh-TW', 'en'].includes(values.summary) || values.draft)) {
        throw Error('Use --summary zh-TW or --summary en separately from --draft.');
    }
    const entries = [];
    if (values.responses) {
        for (const file of readdirSync(values.responses).sort()) {
            if (!file.endsWith('.json')) continue;
            if (file.startsWith('web-')) throw Error('Website receipts must come from --online.');
            const answer = parse(readFileSync(join(values.responses, file), 'utf8'));
            entries.push({ receipt: file.slice(0, -5), answer });
        }
    }
    if (values.issues) entries.push(...fromIssues(parse(readFileSync(values.issues, 'utf8'))));
    if (values.online) entries.push(...(await import('../../cloud/feedback/report.mjs')).website());
    const sheet = values.review ? parse(readFileSync(values.review, 'utf8')) : [];
    if (values.summary) console.log(studySummary(analyze(entries, sheet), values.summary));
    else console.log(JSON.stringify(values.draft ? draft(entries) : analyze(entries, sheet), null, 2));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await run();
