// A closed vocabulary shared by the local screen, the relay and the offline
// report. A program method, command object or error must never leave the app.
export const desktopTasks = Object.freeze([
	'project', 'demo', 'plan', 'goal', 'dispatch', 'quota', 'direct',
	'recap', 'report', 'review', 'accept', 'oversight',
]);
export const desktopPains = Object.freeze([
	'setup', 'repo', 'login', 'plan', 'quota', 'waiting', 'approval', 'review', 'mobile', 'other', 'none',
]);
export const desktopNeeds = Object.freeze([
	'setup', 'providers', 'examples', 'quota', 'progress', 'oversight', 'handoff', 'review',
	'recovery', 'alerts', 'mobile', 'other', 'none',
]);

// Rebuild every parameter. A single screen has one denominator, the windows
// in which the owner opted in. Never derive a page from location or a project.
export function desktopSignal(lang, step, pain, need) {
	if (!['zh_tw', 'en'].includes(lang) || typeof step !== 'string') return;
	const params = { ax_surface: 'desktop', ax_page: 'workspace', ax_lang: lang };
	if (step === 'start') return { name: 'ax_desktop_start', params };
	if (step === 'need_open' || step === 'need_cancel') return { name: 'ax_' + step, params };
	if (step === 'need_submit') {
		if (!desktopPains.includes(pain) || !desktopNeeds.includes(need)) return;
		params.ax_pain = pain;
		params.ax_need = need;
		params.ax_step = 'need.' + pain + '.' + need;
		return { name: 'ax_need_submit', params };
	}
	for (const task of desktopTasks) {
		for (const [suffix, name] of [['', 'ax_attempt'], ['_blocked', 'ax_obstacle'],
			['_done', 'ax_success'], ['_recovered', 'ax_recovery']]) {
			if (step === task + suffix) return { name, params: { ...params, ax_step: step } };
		}
	}
}
