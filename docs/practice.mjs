// A recorded branch is useful only for the exact goal someone can download.
// Keep the runs out of the desktop app. It already knows how to run each file.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';

const ids = ['shop', 'transit', 'notes', 'audio', 'archive', 'access'];
const graph = { source: [], permission: [], check: ['source'], join: ['permission'], finish: ['check', 'join'] };
const paths = ['allow,retry', 'deny,retry', 'retry,allow', 'retry,deny'];

// These are checkpoints, not final outcomes. In particular, retrying
// the transit check must leave the permission ticket open.
const recapAt = new Map([['shop', 'allow,retry'], ['transit', 'retry'], ['notes', 'deny']]);

export function practice(scenarios, { version, runs }, allocation) {
    // Keep the explanation and the recorded seats in sync. The Rust example
    // checks the same fixture against the real scheduler in CI.
    assert.equal(allocation.version, version);
    assert.deepEqual(allocation.batches.map(b => [b.limits, b.starts, b.reserve]), [
        [[6, 2], 3, 6], [[6, 0], 3, 6], [[0, 2], 2, 2], [[2, 6], 3, 6],
    ]);
    assert.deepEqual(allocation.batches.map(b => b.rows.map(r => r.why === 'ready' ? r.executor : r.why)), [
        ['claude', 'codex', 'claude', 'workers', 'prerequisite'],
        ['claude', 'quota', 'claude', 'claude', 'prerequisite'],
        ['codex', 'codex', 'provider_capacity', 'provider_capacity', 'prerequisite'],
        ['codex', 'codex', 'claude', 'workers', 'prerequisite'],
    ]);
    for (const { rows } of allocation.batches) {
        assert.deepEqual(rows.map(r => r.id), ['prices', 'receipt', 'coupon', 'guide', 'total']);
    }
    assert.equal(scenarios.length, 2 * ids.length);
    assert.equal(runs.length, paths.length * scenarios.length);
    assert.match(version, /^\d+\.\d+\.\d+$/);
    const downloads = new Map();
    const cases = new Map();
    for (const { id, lang, goal, ...text } of scenarios) {
        assert.ok(ids.includes(id) && ['en', 'zh-Hant'].includes(lang));
        const file = (lang === 'en' ? 'en/' : '') + 'try/goals/' + id + '.json';
        assert.ok(!downloads.has(file), 'duplicate exercise ' + file);
        assert.equal(goal.executor, 'fake');
        assert.ok(!goal.allow_unsandboxed_checks && !goal.reviewer && !goal.team && !goal.services);
        assert.equal(goal.tickets.length, Object.keys(graph).length);
        assert.deepEqual(Object.fromEntries(goal.tickets.map(t => [t.id, t.depends_on ?? []])), graph);
        assert.ok(goal.tickets.every(t => !t.executor && t.checks.length && t.mandate.write.length));
        const digest = createHash('sha256').update(JSON.stringify(goal)).digest('hex');
        const recorded = runs.filter(run => run.lang === lang && run.id === id);
        assert.deepEqual(recorded.map(run => run.actions.join(',')).sort(), paths, file);
        const steps = {}, waits = {}, reports = {};
        let recap;
        for (const { actions, states, resultCounts, teamReport, sha256, waits: pathsAtStep, recap: sample } of recorded) {
            if (sample) assert.ok(Number.isInteger(sample.step) && sample.step >= 0 && sample.step < states.length);
            assert.equal(sha256, digest, 'Re-run experiments/try/verify.py for ' + file);
            assert.equal(states.length, actions.length + 1);
            assert.equal(pathsAtStep.length, states.length);
            assert.equal(resultCounts.length, states.length);
            const { order, reran } = teamReport;
            assert.deepEqual(order.toSorted(), Object.keys(graph).sort(), 'Missing integration for ' + file);
            assert.ok(reran.every(key => order.includes(key)) && new Set(reran).size === reran.length);
            for (const [i, key] of order.entries()) {
                assert.ok(graph[key].every(dep => order.indexOf(dep) < i), 'Integrated before a dependency');
            }
            for (const [step, state] of states.entries()) {
                const prefix = actions.slice(0, step);
                // Let either intervention go first. A later choice must never
                // change the earlier screen, even if both routes end alike.
                const replied = prefix.some(action => action !== 'retry');
                const retried = prefix.includes('retry');
                assert.deepEqual(state, {
                    source: 'integrated', permission: replied ? 'integrated' : 'asking',
                    check: retried ? 'integrated' : 'parked', join: replied ? 'integrated' : 'waiting',
                    finish: replied && retried ? 'integrated' : 'waiting',
                }, file + ' ' + prefix);
                // The samples only add files. Require a CLI comparison with every
                // earlier point the reader can have open on this particular path.
                const integrated = Object.keys(state).filter(id => state[id] === 'integrated');
                // Rehearsing a different choice must not change the history
                // shown before that choice, even when the final files match.
                const sequence = order.slice(0, integrated.length);
                assert.deepEqual(sequence.toSorted(), integrated.toSorted());
                const proof = { order: sequence, reran: reran.filter(key => sequence.includes(key)) };
                const at = prefix.join(',');
                if (Object.hasOwn(reports, at)) assert.deepEqual(proof, reports[at], 'Inconsistent report for ' + file);
                reports[at] = proof;
                const changes = states.slice(0, step).map(then =>
                    integrated.filter(id => then[id] !== 'integrated').length);
                assert.deepEqual(resultCounts[step], [integrated.length, ...changes],
                    'Recheck the reviewed result for ' + file + ' ' + prefix);
                const expected = {};
                if (!replied) expected.permission = { join: 'permission', finish: 'join' };
                if (!retried) expected.check = { finish: 'check' };
                assert.deepEqual(pathsAtStep[step], expected, 'Recheck wait paths for ' + file);
                if (sample?.step === step) {
                    assert.equal(recap, undefined, 'Duplicate recap for ' + file);
                    assert.equal(prefix.join(','), recapAt.get(id), 'Wrong recap checkpoint for ' + file);
                    const stages = Object.values(state);
                    assert.deepEqual(sample.counts, {
                        updated: stages.filter(s => s !== 'waiting').length,
                        problems: 1, recovered: Number(retried), reviews: 0,
                        integrated: stages.filter(s => s === 'integrated').length,
                    }, 'Recheck the CLI recap for ' + file);
                    recap = { at: prefix.join(','), counts: sample.counts };
                }
                waits[prefix.join(',')] = pathsAtStep[step];
                steps[prefix.join(',')] = state;
            }
        }
        assert.equal(Boolean(recap), recapAt.has(id), 'Missing or unexpected recap for ' + file);
        const source = JSON.stringify(goal, null, 2) + '\n';
        downloads.set(file, source);
        if (!cases.has(lang)) cases.set(lang, []);
        cases.get(lang).push({ id, ...text, goal, steps, waits, reports, recap, url: '/' + file });
    }
    function markup(lang) {
        const list = cases.get(lang);
        const data = JSON.stringify({ version, cases: list, batches: allocation.batches }).replaceAll('<', '\\u003c');
        return '<script type="application/json" id="practice-data">' + data + '</script>';
    }
    function fallback(lang) {
        const list = cases.get(lang);
        const links = list.map(({ label, url }) => {
            assert.doesNotMatch(label, /[<>&]/);
            return '<a download href="' + url + '">' + label + '</a>';
        }).join(' · ');
        return '<p>' + links + '</p>';
    }
    return { downloads, markup, fallback };
}
