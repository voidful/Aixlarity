import { aixChinese, aixLabel, aixText } from '../common/aixlarityStrings.js';
import { append, $ } from '../../../../base/browser/dom.js';
import type { TaskVerificationPassport } from './aixlarityVerificationModel.js';

// Only these counts (never user comments or tool output) are produced by the
// verifier. Translate their display without changing the exported audit record.
function verificationDetail(value: string): string {
	if (!aixChinese) { return value; }
	const num = /^(\d+) (.+)$/.exec(value);
	if (!num) { return aixLabel(value); }
	switch (num[2]) {
		case 'rejected artifact': case 'rejected artifacts': return aixText('{0} rejected artifacts', num[1]);
		case 'open review thread': case 'open review threads': return aixText('{0} open review threads', num[1]);
		case 'artifact rejected.': case 'artifacts rejected.': return aixText('{0} artifacts rejected.', num[1]);
		case 'open review thread remaining.': case 'open review threads remaining.': return aixText('{0} open review threads remaining.', num[1]);
		case 'artifact waiting for review.': case 'artifacts waiting for review.': return aixText('{0} artifacts waiting for review.', num[1]);
		default: return value;
	}
}

function summary(passport: TaskVerificationPassport): string {
	if (!aixChinese || passport.status === 'empty' || passport.status === 'ready') {
		return aixLabel(passport.summary);
	}
	const missing = [...passport.missing, ...passport.humanHarness.missing].map(aixLabel).join(aixChinese ? '、' : ', ');
	if (passport.status === 'blocked') {
		const blockers = passport.blockers.map(verificationDetail).join(aixChinese ? '、' : ', ');
		return aixText('Blocked: {0}.{1}', blockers, missing ? aixText(' Missing: {0}.', missing) : '');
	}
	return aixText('Missing: {0}.', missing);
}

export function renderTaskVerificationPassport(container: HTMLElement, passport: TaskVerificationPassport, onCopy: () => void): HTMLElement {
	const card = append(container, $(`div.aixlarity-verification-passport.${passport.status}`));
	const top = append(card, $('div.aixlarity-verification-top'));
	const title = append(top, $('div.aixlarity-verification-title'));
	append(title, $('span.codicon.codicon-verified'));
	append(title, $('span')).textContent = aixText('Ready Check');
	const score = append(top, $('button.aixlarity-verification-score'));
	score.title = aixText('Copy the detailed verification report');
	append(score, $('span')).textContent = `${passport.score}%`;
	append(score, $('span.codicon.codicon-copy'));
	score.addEventListener('click', event => {
		event.stopPropagation();
		onCopy();
	});

	const steps = append(card, $('div.aixlarity-verification-steps'));
	for (const step of passport.steps) {
		const item = append(steps, $(`span.aixlarity-verification-step.${step.blocked ? 'blocked' : step.satisfied ? 'ok' : 'missing'}`, {
			title: verificationDetail(step.detail),
		}));
		append(item, $(`span.codicon.codicon-${step.blocked ? 'error' : step.satisfied ? 'pass' : 'circle-large-outline'}`));
		append(item, $('span')).textContent = aixLabel(step.label);
	}
	const harness = append(card, $('div.aixlarity-verification-harness'));
	append(harness, $('span.aixlarity-verification-harness-label')).textContent = aixText('Safety Check');
	for (const item of passport.humanHarness.dimensions) {
		const chip = append(harness, $(`span.aixlarity-verification-step.${item.blocked ? 'blocked' : item.satisfied ? 'ok' : 'missing'}`, {
			title: verificationDetail(item.detail),
		}));
		append(chip, $(`span.codicon.codicon-${item.blocked ? 'error' : item.satisfied ? 'pass' : 'circle-large-outline'}`));
		append(chip, $('span')).textContent = aixLabel(item.label);
	}
	append(card, $('div.aixlarity-verification-summary')).textContent = summary(passport);
	return card;
}
