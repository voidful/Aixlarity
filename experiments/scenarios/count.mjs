#!/usr/bin/env node
/*
 * How many of the 200 scenarios does the product carry?
 *
 *     node experiments/scenarios/count.mjs           the numbers
 *     node experiments/scenarios/count.mjs --open    what still stands in the way
 *
 * A scenario is as good as the weakest thing that it cannot do without. So a need counts
 * by the people it stops, not by how large the feature is. The grades in needs.json say
 * what was tried and what was not. They are our own, no user gave them.
 */

import { readFileSync } from 'node:fs';

const read = name => JSON.parse(readFileSync(new URL(name, import.meta.url), 'utf8'));
const needs = read('needs.json');
const people = read('scenarios.json');
const scenarios = people.flatMap(({ who, scenarios }) => scenarios.map(scenario => ({ who, ...scenario })));

const unknown = scenarios.flatMap(({ must, nice }) => [...must, ...nice]).filter(name => !needs[name]);
const unused = Object.keys(needs).filter(name => !scenarios.some(({ must, nice }) => [...must, ...nice].includes(name)));
if (people.length !== 20 || scenarios.length !== 200 || unknown.length || unused.length) {
	console.error('Expected 20 people with 10 scenarios each.', { people: people.length, scenarios: scenarios.length, unknown, unused });
	process.exit(1);
}

const grade = (name, when) => (when === 'after' ? needs[name].after : undefined) ?? needs[name].before;
const verdict = (scenario, when) => Math.min(...scenario.must.map(name => grade(name, when)));
const share = when => [2, 1, 0].map(result => scenarios.filter(scenario => verdict(scenario, when) === result).length);

const line = (name, [well, barely, not]) => console.log(`${name.padEnd(8)}${String(well).padStart(6)}${String(barely).padStart(8)}${String(not).padStart(6)}`);
console.log('          well  barely   not');
line('before', share('before'));
line('after', share('after'));

if (process.argv.includes('--open')) {
	const stops = Object.keys(needs)
		.map(name => ({ name, stopped: scenarios.filter(scenario => scenario.must.includes(name) && grade(name, 'after') < 2) }))
		.filter(({ stopped }) => stopped.length)
		.sort((a, b) => grade(a.name, 'after') - grade(b.name, 'after') || b.stopped.length - a.stopped.length);
	for (const { name, stopped } of stops) {
		const { title, why_before: before, why_after: after } = needs[name];
		console.log(`\n${grade(name, 'after') ? 'barely' : 'not   '}  ${stopped.length} × ${title}: ${after ?? before}`);
		for (const { who, does } of stopped) console.log(`          ${who}：${does}`);
	}
}
