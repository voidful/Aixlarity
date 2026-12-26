// A recorded branch is useful only for the exact goal someone can download.
// Keep the runs out of the desktop app. It already knows how to run each file.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';

const ids = ['shop', 'transit', 'notes', 'audio', 'archive', 'access'];
const graph = { source: [], permission: [], check: ['source'], join: ['permission'], finish: ['check', 'join'] };
const paths = ['allow,retry', 'deny,retry', 'retry,allow', 'retry,deny'];

export function practice(scenarios, { version, runs }) {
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
        const steps = {};
        for (const { actions, states, sha256 } of recorded) {
            assert.equal(sha256, digest, 'Re-run experiments/try/verify.py for ' + file);
            assert.equal(states.length, actions.length + 1);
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
                steps[prefix.join(',')] = state;
            }
        }
        const source = JSON.stringify(goal, null, 2) + '\n';
        downloads.set(file, source);
        if (!cases.has(lang)) cases.set(lang, []);
        cases.get(lang).push({ id, ...text, goal, steps, url: '/' + file });
    }
    function markup(lang) {
        const list = cases.get(lang);
        const data = JSON.stringify({ version, cases: list }).replaceAll('<', '\\u003c');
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
