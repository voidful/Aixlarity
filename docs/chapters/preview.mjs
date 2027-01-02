// Only the text area in this tab holds the draft. No page query, form,
// storage, telemetry or request includes it. This is a worked example,
// independent of the scripted tickets and their permission checks.
const section = document.querySelector('.goal-preview');
if (section) {
	const field = section.querySelector('textarea');
	const run = section.querySelector('[data-preview-run]');
	const result = section.querySelector('.preview-result');
	const sources = [...section.querySelectorAll('[data-preview-source]')];
	const say = (zh, en) => document.documentElement.lang.startsWith('zh') ? zh : en;
	const label = run.textContent;
	const show = (what, line) => { section.querySelector(`[data-preview-${what}]`).textContent = line; };
	const initial = () => {
		run.textContent = field.value.trim() ? say('預覽分工', 'Preview') : label;
		result.hidden = true;
	};
	function explain(funding) {
		const client = funding === 'client';
		const text = field.value.trim() || field.placeholder;
		const agent = (id, percent_left) => ({
			id, most_workers: 8, window: { percent_left, until: Date.now() + 3600000 },
		});
		const app = {
			wish: { ...newWish(), text, funding },
			machine: { processors: 8, free_bytes: 40 * 2 ** 30 },
			// Fictional readings only, never inferred from a visitor's browser.
			executors: client ? [agent('Claude', 46), agent('Codex', 76)] : [{ id: 'OpenAI API', most_workers: 8 }],
		};
		suggestPlanner(app);
		const { parallel, total, factors } = amounts(app);
		const name = app.wish.executor;
		for (const button of sources) button.setAttribute('aria-pressed', String(button.dataset.previewSource === funding));
		const review = asksForPlan(text);
		show('lead', say(`由 ${name} 規劃${review ? '，等你確認' : ''}`, `${name} plans${review ? ' and waits for approval' : ''}`));
		show('work', say(`${review ? '確認後' : '接著'}最多 ${parallel} 個代理分工。驗證後由你決定是否套用。`,
			`${review ? 'After approval, up' : 'Up'} to ${parallel} ${parallel === 1 ? 'agent' : 'agents'} can work at once. You decide what to apply after checks.`));
		show('note', client
			? say(`模擬 8 核心電腦，最多同時執行 ${factors.processors} 個代理。Codex 剩 76%，Claude 剩 46%。不消耗額度。`,
				`8 simulated cores allow up to ${factors.processors} agents. Codex has 76% left and Claude has 46%. No credits used.`)
			: say(`模擬 8 核心電腦。額度未知，最多先估 ${factors.available} 個代理。預估上限 US$${total}，示範不計費。`,
				`8 simulated cores. With no quota reading, we allow up to ${factors.available} agents. Estimated limit US$${total}. This demo is free.`));
		result.hidden = false;
	}
	field.addEventListener('input', initial);
	field.addEventListener('keydown', event => {
		if (event.key !== 'Enter' || event.shiftKey || !(event.ctrlKey || event.metaKey) ||
			event.isComposing || event.keyCode === 229 || event.repeat) return;
		event.preventDefault();
		run.click();
	});
	run.addEventListener('click', () => {
		if (!field.value.trim()) field.value = field.placeholder;
		initial();
		explain('client');
	});
	sources.forEach(button => button.addEventListener('click', () => explain(button.dataset.previewSource)));
	initial();
	section.hidden = false;
}
