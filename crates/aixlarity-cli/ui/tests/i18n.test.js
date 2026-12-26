import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { languageFor, reader, speaker } from '../i18n.js';
import { program, units, words } from '../zh.js';
import { sentencesOf } from './sentences.js';

const ui = join(import.meta.dirname, '..');
const modules = readdirSync(ui).filter(name => name.endsWith('.js') && !['i18n.js', 'zh.js'].includes(name));
const text = modules.map(name => readFileSync(join(ui, name), 'utf8')).join('\n');
const said = new Set(modules.flatMap(name => sentencesOf(readFileSync(join(ui, name), 'utf8'))));

test('finds sentences where they hide', () => {
	assert.deepEqual(sentencesOf('t`a ${b ? t`c` : `d`} e`; /`/.test(x); // t`no`\nset`f`'), ['c', 'a {} e']);
});

test('every sentence of the page is there in Chinese, and nothing else', () => {
	assert.ok(said.size > 500);
	assert.deepEqual([...said].filter(sentence => words[sentence] === undefined), []);
	assert.deepEqual(Object.keys(words).filter(sentence => !said.has(sentence)), []);
	const counted = new Set([...text.matchAll(/count\((?:[^()]|\([^()]*\))*?, '([^']+)'/g)].map(([, one]) => one));
	assert.deepEqual([...counted].filter(one => !units[one]), []);
});

test('a translation uses only values that its sentence has', () => {
	for (const [sentence, chinese] of [...Object.entries(words), ...Object.entries(program)]) {
		const values = sentence.split('{}').length - 1;
		const used = [...chinese.matchAll(/\{\+?(\d)\}/g)].map(([, i]) => Number(i));
		assert.ok(used.every(i => i < values), sentence);
		assert.doesNotMatch(chinese, /\{\}|[\u4e00-\u9fff][,;?!]/, sentence);
	}
});

test('the program still says what we translate', () => {
	const core = join(ui, '../..');
	const rust = ['aixlarity-core/src', 'aixlarity-cli/src'].flatMap(folder =>
		readdirSync(join(core, folder), { recursive: true })
			.filter(name => name.endsWith('.rs')).map(name => readFileSync(join(core, folder, name), 'utf8')))
		// A sentence over several lines, and signs that are written differently there.
		.join('\n').replace(/\\\n\s*/g, '').replace(/\\"/g, '"').replace(/\\n/g, '\n');
	// Expand just the three fixed verbs used by ensure_workspace_scope_allowed.
	// A missing caller or a changed message must still fail the translation check.
	const providers = readFileSync(join(core, 'aixlarity-core/src/app.rs'), 'utf8');
	const scopeTemplate = providers.match(/"(workspace-scoped provider \{\} is blocked for untrusted workspaces)"/)?.[1];
	const refusals = new Set([...providers.matchAll(/ensure_workspace_scope_allowed\(&trust, scope, "([^"]+)"\)/g)]
		.map(([, action]) => scopeTemplate?.replace('{}', action)));
	assert.equal(refusals.size, 3);
	for (const refusal of refusals) {
		assert.ok(program[refusal], refusal);
	}
	// These are put together from words, see `describe_edit`, `held_back`,
	// `reason_to_leave_out` and `has_room`.
	const isBuilt = sentence => /^(Add|Change|Remove) |agents? works?|agent is busy|agents are busy|^\{\} \((looks|larger|another)|^ticket '\{\}': it may|^no working directory: only/.test(sentence);
	for (const sentence of Object.keys(program).filter(sentence => !isBuilt(sentence) && !refusals.has(sentence))) {
		for (const piece of sentence.split('{}').map(piece => piece.replace(/^, /, '')).filter(piece => piece.length > 3)) {
			assert.ok(rust.includes(piece), `${sentence}\n  nobody says: ${piece}`);
		}
	}
});

test('puts values where the other language wants them', () => {
	const t = speaker({ '{} of {} files': '{1} 個檔案中的 {0} 個', 'Stop': '停止', 'for {}': '交給 {0}' });
	const say = (some, all) => t`${some} of ${all} files`;
	assert.equal(say(2, 5), '5 個檔案中的 2 個');
	assert.equal(say(3, 5), '5 個檔案中的 3 個');
	assert.equal(t`Stop`, '停止');
	assert.equal(['Claude', '假代理'].map(who => t`for ${who}`).join(), '交給 Claude,交給假代理');
	assert.equal(t`Nobody translated ${'this'}`, 'Nobody translated this');
	assert.equal(speaker(undefined)`${1} of ${2}.`, '1 of 2.');
});

test('reads sentences of the program, and leaves alone what it does not know', () => {
	const read = reader(program);
	assert.equal(read('All 8 agents are busy; 12 more tickets are ready'), '8 個代理都在忙，還有 12 張工單可以開始');
	assert.equal(read('$0.10 of $5.00 is left. That is too little for the next ticket'), '總預算 $5.00，剩下 $0.10，不足以執行下一張工單');
	assert.equal(read('destructive operation, network or dependency side effect'), '可能刪除或破壞資料，可能連上網路或安裝套件');
	assert.equal(read('No plan: ran out of time'), '尚未產生計畫：超過時間上限');
	assert.equal(read('Add 3 tickets, remove 1'), '增加 3 張工單，移除 1 張');
	assert.equal(read('workspace-scoped provider switching is blocked for untrusted workspaces'), '尚未信任這個工作區，無法在這裡切換服務商。');
	assert.equal(read('error[E0277]: something'), 'error[E0277]: something');
	assert.equal(read("there is no ticket 'ran out of time'"), '找不到工單「ran out of time」');
	assert.equal(read("there is no ticket '$&{0}'"), '找不到工單「$&{0}」');
	assert.equal(read(undefined), undefined);
	assert.equal(reader()('ran out of time'), 'ran out of time');
});

test('takes the language that was chosen, then the first of the browser that is there', () => {
	assert.equal(languageFor(null, ['fr', 'zh-TW', 'en']), 'zh-Hant');
	assert.equal(languageFor(null, ['en-GB', 'zh-TW']), 'en');
	assert.equal(languageFor('zh-Hant', ['en']), 'zh-Hant');
	assert.equal(languageFor('constructor', ['zh_TW']), 'zh-Hant');
	assert.equal(languageFor('__proto__', ['en']), 'en');
	assert.equal(languageFor('klingon', ['de']), 'en');
});
