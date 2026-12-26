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
import { pathToFileURL } from 'node:url';

const read = name => JSON.parse(readFileSync(new URL(name, import.meta.url), 'utf8'));
const needs = read('needs.json');
const people = read('scenarios.json');
const scenarios = people.flatMap(({ who, scenarios }) => scenarios.map(scenario => ({ who, ...scenario })));

const unknown = scenarios.flatMap(({ must, nice }) => [...must, ...nice]).filter(name => !needs[name]);
const unused = Object.keys(needs).filter(name => !scenarios.some(({ must, nice }) => [...must, ...nice].includes(name)));
if (people.length !== 20 || new Set(people.map(p => p.who)).size !== 20 ||
	people.some(p => p.scenarios.length !== 10 || p.scenarios.some(s => !s.must.length)) || unknown.length || unused.length) {
	throw new Error('Expected 20 roles with 10 scenarios each. ' + JSON.stringify({ unknown, unused }));
}

const grade = (name, when) => (when === 'after' ? needs[name].after : undefined) ?? needs[name].before;
const verdict = (scenario, when) => Math.min(...scenario.must.map(name => grade(name, when)));
const share = (when, rows = scenarios) => [2, 1, 0].map(result => rows.filter(scenario => verdict(scenario, when) === result).length);

// The written self-assessment has historical scores too. Only compare the
// baseline and latest aggregate, then each current role. A new need can
// change one row without changing the total. Survey records are independent.
export function matchesReport(markdown) {
	const total = Object.keys(needs).length;
	const rows = markdown.split('\n').filter(line => /^\|[^|]+\| \d+ \| \d+ \| \d+ \|$/.test(line));
	return markdown.includes(`共 ${total} 項`) &&
		rows.at(0)?.endsWith(`| ${share('before').join(' | ')} |`) &&
		rows.at(-1)?.endsWith(`| ${share('after').join(' | ')} |`) &&
		people.every(({ who, scenarios }) => markdown.includes(
			`| ${who} | ${share('before', scenarios).join('／')} | ${share('after', scenarios).join('／')} |`));
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) printSummary();

function printSummary() {
	const zh = /^zh([-_.@]|$)/i.test(process.env.AIXLARITY_LANG || process.env.LC_ALL || process.env.LC_MESSAGES || process.env.LANG || 'zh-TW');

	const line = (name, [well, barely, not]) => console.log(`${name.padEnd(8)}${String(well).padStart(6)}${String(barely).padStart(8)}${String(not).padStart(6)}`);
	if (zh) {
		console.log(`團隊自評 · ${people.length} 種角色 · ${scenarios.length} 個情境 · ${Object.keys(needs).length} 項需求`);
		for (const [label, when] of [['修改前', 'before'], ['修改後', 'after']]) {
			const [well, barely, blocked] = share(when);
			console.log(`${label}　順利 ${well}　勉強可用 ${barely}　走不通 ${blocked}`);
		}
	} else {
		console.log('          well  barely   not');
		line('before', share('before'));
		line('after', share('after'));
	}

	if (process.argv.includes('--open')) {
		const stops = Object.keys(needs)
			.map(name => ({ name, stopped: scenarios.filter(scenario => scenario.must.includes(name) && grade(name, 'after') < 2) }))
			.filter(({ stopped }) => stopped.length)
			.sort((a, b) => grade(a.name, 'after') - grade(b.name, 'after') || b.stopped.length - a.stopped.length);
		for (const { name, stopped } of stops) {
			const { title, why_before: before, why_after: after } = needs[name];
			const level = grade(name, 'after') ? (zh ? '勉強可用' : 'barely') : (zh ? '走不通' : 'not   ');
			console.log(`\n${level}  ${stopped.length} × ${title}　${after ?? before}`);
			for (const { who, does } of stopped) console.log(`          ${who}：${does}`);
		}
	}
}
