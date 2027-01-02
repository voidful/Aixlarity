import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { jsonLocation, languageFor, reader, speaker } from '../i18n.js';
import { jsonIssues, program, units, words } from '../zh.js';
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
	for (const [sentence, chinese] of [...Object.entries(words), ...Object.entries(program), ...Object.entries(jsonIssues)]) {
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
	// spec::links composes these from a relationship and its failure reason.
	const dependency = readFileSync(join(core, 'aixlarity-core/src/goals/spec.rs'), 'utf8');
	const template = dependency.match(/"(ticket '\{\}' \{\} '\{name\}', which \{problem\})"/)?.[1];
	assert.ok(template);
	const dependencies = new Set();
	for (const link of ['depends on', 'relies on']) {
		for (const why of ['does not exist', 'was removed', 'promises nothing']) {
			if (why === 'promises nothing' && link !== 'relies on') continue;
			for (const literal of [link, why]) assert.ok(dependency.includes(`"${literal}"`));
			const message = template.replace(' {} ', ` ${link} `).replace('{name}', '{}').replace('{problem}', why);
			assert.ok(program[message], message);
			dependencies.add(message);
		}
	}
	// These are put together from words, see `describe_edit`, `held_back`,
	// `reason_to_leave_out` and `has_room`.
	const isBuilt = sentence => /^(Add|Change|Remove) |agents? works?|agent is busy|agents are busy|^\{\} \((looks|larger|another)|^ticket '\{\}': it may|^no working directory: only/.test(sentence);
	for (const sentence of Object.keys(program).filter(sentence => !isBuilt(sentence) && !refusals.has(sentence) && !dependencies.has(sentence))) {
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
	assert.equal(read('All 8 agents are busy; 12 more tickets are ready'), '8 個代理都在忙，還有 12 項任務可以開始');
	assert.equal(read('$0.10 of $5.00 is left. That is too little for the next ticket'), '總預算 $5.00，剩下 $0.10，不足以執行下一項任務');
	assert.equal(read('destructive operation, network or dependency side effect'), '可能刪除或破壞資料，可能連上網路或安裝套件');
	assert.equal(read('No plan: ran out of time'), '尚未產生計畫：超過時間上限');
	assert.equal(read('Add 3 tickets, remove 1'), '增加 3 項任務，移除 1 項');
	assert.equal(read('workspace-scoped provider switching is blocked for untrusted workspaces'), '尚未信任這個工作區，無法在這裡切換服務商。');
	assert.equal(read('error[E0277]: something'), 'error[E0277]: something');
	assert.equal(read("there is no ticket 'ran out of time'"), '找不到任務「ran out of time」');
	assert.equal(read("there is no ticket '$&{0}'"), '找不到任務「$&{0}」');
	assert.equal(read(undefined), undefined);
	assert.equal(reader()('ran out of time'), 'ran out of time');
});

test('JSON diagnostics translate at the boundary without treating IDs or byte columns as text offsets', () => {
	const read = reader(program, jsonIssues);
	const field = '檔案📍 at line 999 column 0 $&{0}';
	const raw = 'duplicate field `' + field + '` at line 2 column 52';
	assert.deepEqual(jsonLocation(raw), { line: 2, location: 'at line 2 column 52', body: 'duplicate field `' + field + '`' });
	assert.equal(read(raw), 'JSON 第 2 行（第 52 個位元組）：欄位「' + field + '」重複出現。請核對內容後只保留一個。');
	assert.equal(read('EOF while parsing a value at line 1 column 0'), 'JSON 第 1 行開頭：缺少完整的值。請確認 JSON 內容是否齊全。');
	assert.equal(read('invalid type: string "a sequence", expected a sequence at line 1 column 7'),
		'JSON 第 1 行（第 7 個位元組）：這裡需要陣列，目前填的是字串「a sequence」。');
	assert.equal(read('unknown field `action`, expected `executor` or `model` at line 3 column 15'),
		'JSON 第 3 行（第 15 個位元組）：找不到欄位「action」。請使用「executor」或「model」。');
	assert.equal(read("ticket 'ran out of time': mandate.write must list what it may change"),
		'任務「ran out of time」：請在 mandate.write 列出允許修改的檔案或資料夾。');
	for (const text of ['a sequence', 'expected value', 'expected value at line ? column 2', 'service down at line 8 column 3']) {
		assert.equal(read(text), text);
	}
	assert.equal(jsonLocation(undefined), undefined);
	assert.equal(jsonLocation('expected value at line X column 5'), undefined);
	assert.equal(reader()(raw), raw);
});

test('takes the language that was chosen, then the first of the browser that is there', () => {
	assert.equal(languageFor(null, ['fr', 'zh-TW', 'en']), 'zh-Hant');
	assert.equal(languageFor(null, ['en-GB', 'zh-TW']), 'en');
	assert.equal(languageFor('zh-Hant', ['en']), 'zh-Hant');
	assert.equal(languageFor('constructor', ['zh_TW']), 'zh-Hant');
	assert.equal(languageFor('__proto__', ['en']), 'en');
	assert.equal(languageFor('klingon', ['de']), 'en');
});
