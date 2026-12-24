// Calls the user when they look at something else and are needed.
//
// Agents work for minutes or hours, and whoever has to come back to see whether one
// of them waits either comes too often or too late. But a program that calls for
// every agent gets muted on the first day. So this calls only when nothing waited
// and now something does, when a plan is ready, and when everything is done; once,
// however many agents it is about. What an agent wants to run is not in the message,
// because it may show on a screen that others see.
//
// The macOS app has no such messages. It marks its icon in the Dock instead.

import { t } from './i18n.js';

const KEPT = 'aixlarity-call-me';
const possible = () => typeof Notification !== 'undefined';

export const canCall = () => possible() && Notification.permission !== 'denied';
export const willCall = () => possible() && Notification.permission === 'granted' && localStorage.getItem(KEPT) === 'yes';

/** The browser asks the user the first time, and only after a click. */
export async function callMe(on) {
	const allowed = on && await Notification.requestPermission() === 'granted';
	localStorage.setItem(KEPT, allowed ? 'yes' : 'no');
	return allowed;
}

/** Why somebody should look at a goal, or nothing. */
export function reasonToLook({ state, needs, counts }) {
	return state === 'finished' ? 'finished'
		: needs.length > 0 ? 'needed'
			: state === 'draft' && counts.total > 0 ? 'planned' : undefined;
}

const SAYS = {
	finished: t`All tickets are integrated. The result waits for you.`,
	needed: t`Something waits for your answer.`,
	planned: t`The plan is ready.`,
};

let before = {};

/** Tell it every state of the goal that is open. It speaks up if one is news. */
export function callAbout(id, goal) {
	const reason = reasonToLook(goal);
	const isNews = before.id === id && before.reason !== reason;
	before = { id, reason };
	if (!isNews || !reason || !willCall() || !document.hidden && document.hasFocus()) {
		return;
	}
	// The same tag replaces an older message about this goal.
	const call = new Notification(goal.title, { body: SAYS[reason], tag: `${id} ${reason}`, icon: '/icon.svg' });
	call.onclick = () => {
		window.focus();
		call.close();
	};
}
