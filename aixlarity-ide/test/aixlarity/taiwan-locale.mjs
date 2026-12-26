// Source tests run before building Electron. Keep the dictionary independent of VS Code services.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { wordsFor, zhTW } from '../../src/vs/workbench/contrib/aixlarity/common/aixlarityLocale.ts';
import { safetyPresets, starterPrompts } from '../../src/vs/workbench/contrib/aixlarity/browser/aixlarityOnboardingModel.ts';
import { createRuntimeApprovalConsequenceSummary } from '../../src/vs/workbench/contrib/aixlarity/browser/aixlarityArtifactModel.ts';

const browser = new URL('../../src/vs/workbench/contrib/aixlarity/browser/', import.meta.url);
const source = name => readFileSync(new URL(name, browser), 'utf8');
const tw = wordsFor('zh-TW', 'en');
const en = wordsFor('en-US');
for (const code of ['zh', 'zh-Hant', 'ZH_tw', 'zh-Hant-TW', 'zh-CN']) {
	assert.equal(wordsFor(code, 'en').chinese, true);
}
assert.equal(wordsFor(undefined, 'zh-tw').chinese, true);
assert.equal(wordsFor('en', 'zh-tw').chinese, false);
assert.equal(wordsFor('zho').chinese, false);
assert.equal(tw.fixed('__proto__'), '__proto__');
assert.equal(tw.fixed('constructor'), 'constructor');
assert.equal(tw.fixed('Custom Plugin'), 'Custom Plugin');

const slots = text => [...text.matchAll(/\{(\d+)\}/g)].map(match => Number(match[1])).sort((a, b) => a - b);
for (const [key, value] of Object.entries(zhTW)) {
	assert.ok(value.trim().length > 0, key);
	assert.equal(tw.fixed(key), value);
	assert.equal(en.fixed(key), key);
	assert.deepEqual(slots(value), slots(key), key);
	const values = slots(key).map(i => '$&{0}<path>Open:' + i);
	assert.equal(tw.text(key, ...values), value.replace(/\{(\d+)\}/g, (_, index) => values[index]));
	assert.equal(en.text(key, ...values), key.replace(/\{(\d+)\}/g, (_, index) => values[index]));
}
assert.equal(tw.text('Open {0}', 'Review'), '開啟 Review');
const code = 'const Open = "{1} $&"; // 使用者原文';
assert.equal(tw.text('Selected code:\n```\n{0}\n```', code), '選取的程式碼：\n```\n' + code + '\n```');
assert.equal(tw.text('File: {0}', 'Review'), '檔案：Review');
const commitPrompt = Object.keys(zhTW).find(key => key.startsWith('Please write a concise git commit'));
assert.deepEqual(tw.fixed(commitPrompt).match(/`[^`]+`/g), ['`git diff --cached`', '`git diff`', '`git commit`']);
assert.match(tw.fixed(commitPrompt), /禁止執行 `git commit` 或其他指令/);
assert.match(tw.fixed('Use read-only inspection unless I explicitly ask you to edit.'), /唯讀/);
assert.equal(tw.text('Aixlarity daemon failed to start: {0}', 'Open {0}'), '無法啟動 Aixlarity 背景服務，Open {0}');
assert.equal(tw.text('Approval {0}: {1}', '已拒絕', 'Open {0} $&'), '授權結果：已拒絕，Open {0} $&');
assert.equal(tw.text('This approval applies once.'), '這次核准只適用於這項操作。');
for (const level of ['low', 'medium', 'high']) {
	const risk = createRuntimeApprovalConsequenceSummary(level, ['local command execution']);
	for (const message of [risk.label, risk.detail, risk.recovery, ...risk.reasons]) {
		assert.notEqual(tw.fixed(message), message);
	}
}
for (const { label, description, prompt } of [...safetyPresets(), ...starterPrompts()]) {
	for (const copy of [label, description, prompt].filter(Boolean)) {
		assert.notEqual(tw.fixed(copy), copy);
	}
}

const view = source('aixlarityView.ts');
for (const protectedText of [
	"currentPersona: string = 'General'",
	"'[ARTIFACT: Inline Edit Draft]'",
	"evidenceValue('Active file')",
	"this.artifactEvidenceValue(artifact, 'Command')",
	"this.artifactEvidenceValue(artifact, 'CWD')",
	"this.resolveApprovalRequest(callId, 'deny', 'Denied', noteInput.value)",
	"this.resolveApprovalRequest(approval.callId, 'deny', 'Denied', noteInput.value)",
	'this.renderApprovalImpact(card, consequence, impactSource)',
	"this.renderApprovalImpact(card, approval.consequence, approval.impactSource ?? 'estimate')",
]) {
	assert.ok(view.includes(protectedText), protectedText);
}
for (const name of ['aixlarityView.ts', 'aixlarityKnowledgeView.ts', 'aixlarityDiffReviewView.ts', 'aixlarityUiComponents.ts', 'aixlarityVerificationView.ts']) {
	const file = source(name);
	assert.doesNotMatch(file, /\b(?:id|permission|command|kind|scope|action|sandbox|type|value):\s*aixText\(/);
	assert.doesNotMatch(file, /\b(?:evidenceValue|aixText)\(aixText\(/);
	// Literal lookup calls must have a translation even in a checkout with no TypeScript compiler.
	for (const [, key] of file.matchAll(/\baixText\('((?:\\.|[^'\\])*)'/g)) {
		const literal = key.replace(/\\'/g, "'").replace(/\\n/g, '\n').replace(/\\\\/g, '\\');
		assert.ok(Object.hasOwn(zhTW, literal), name + ' missing ' + literal);
	}
}
console.log('Aixlarity IDE verified ' + Object.keys(zhTW).length + ' bilingual messages and protected identifiers.');
