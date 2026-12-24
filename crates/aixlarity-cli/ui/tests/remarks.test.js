import assert from 'node:assert/strict';
import { test } from 'node:test';
import { forgetGone, sendRemarks, wishOf } from '../remarks.js';

const rows = [
	{ id: 'search-box', title: 'Search box', stage: 'waiting' },
	{ id: 'index', title: 'Index', stage: 'waiting' },
	{ id: 'old', title: 'Old', stage: 'dropped' },
];

function page(remarks, answer = {}) {
	const told = [];
	return {
		rows, remarks, told,
		indexOf: id => rows.findIndex(row => row.id === id),
		tell: async command => {
			told.push(command);
			return answer;
		},
	};
}

test('remarks become one wish that names the tickets', () => {
	const remarks = [{ tickets: ['search-box', 'index'], text: 'also ingredients' }, { tickets: [], text: 'in Chinese' }];
	assert.equal(wishOf(page(remarks), remarks),
		'“Search box”, “Index”: also ingredients\nin Chinese');
});

test('what stands in the box goes with them, and nothing is said twice', async () => {
	const app = page([{ tickets: ['index'], text: 'smaller' }]);
	await sendRemarks(app, ['index', 'search-box'], 'without a server');
	assert.deepEqual(app.told, [{
		do: 'request', about: ['index', 'search-box'],
		text: '“Index”: smaller\n“Index”, “Search box”: without a server',
	}]);
	assert.deepEqual(app.remarks, []);
});

test('remarks stay if the program did not take them', async () => {
	const app = page([{ tickets: ['index'], text: 'smaller' }], undefined);
	app.tell = async () => undefined;
	await sendRemarks(app, [], '');
	assert.equal(app.remarks.length, 1);
});

test('remarks about tickets that are gone are forgotten', () => {
	const app = page([
		{ tickets: ['old'], text: 'a' }, { tickets: ['old', 'index'], text: 'b' },
		{ tickets: ['nobody'], text: 'c' }, { tickets: [], text: 'd' },
	]);
	forgetGone(app);
	assert.deepEqual(app.remarks.map(remark => remark.text), ['b', 'd']);
});
