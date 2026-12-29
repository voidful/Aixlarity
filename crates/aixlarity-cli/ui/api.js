// Talking to the program that serves this page.
import { usage } from './usage.js';

/** The link was used already, or the program was started again. */
export class Locked extends Error { }

/** No answer, or one that is not from the program. */
export class Lost extends Error { }

const KEY = 'aixlarity-key';

/**
 * Whether the program runs on another machine, in a GitHub codespace. What lies in
 * between has answers of its own, for example when GitHub wants a new sign-in.
 */
export const isAway = () => !['127.0.0.1', 'localhost'].includes(location.hostname);
/** Who comes by a way of the user's own does not depend on a sign-in at GitHub. */
export const isAtGitHub = () => location.hostname.endsWith('.github.dev');

const GUEST = 'aixlarity-guest';
const BUILD = 'aixlarity-build';
const DESKTOP = 'aixlarity-desktop';
// Capability only. Consent and the per-window permission are never stored.
const OFFERS_USAGE = 'aixlarity-offers-usage';
/** A tab of its own, or a phone that is meant to keep its key. */
const kept = name => sessionStorage.getItem(name) ?? localStorage.getItem(name);

/** Whether this page may only look. The program decides that, not this. */
export const isGuest = () => kept(GUEST) === 'yes';

// Build a fresh address from a closed set of values. A copy of the current
// URL would carry project names, goal IDs and potentially an entrance code.
export function feedbackUrl(language, tab = globalThis.sessionStorage, shared = globalThis.localStorage) {
	const lang = language === 'zh-Hant' ? 'zh-TW' : 'en';
	const surface = tab?.getItem(DESKTOP) === 'yes' ? 'desktop' : 'browser';
	const build = tab?.getItem(BUILD) ?? shared?.getItem(BUILD) ?? '';
	const hint = /^(source|app-v[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3})$/.test(build) ? `&build=${build}` : '';
	return `https://aixlarity.com/feedback/index.html?lang=${lang}#surface=${surface}${hint}`;
}

/** What the address says is open: a project, and maybe a goal in it. */
export function whereabouts() {
	const { project, goal } = Object.fromEntries(new URLSearchParams(location.hash.slice(1)));
	return { project, id: project && goal };
}

/** The same as an address. Slashes stay, so that people can read it. */
export function address(project, goal) {
	const parts = Object.entries({ project, goal }).filter(([, value]) => value);
	return `#${parts.map(([name, value]) => `${name}=${encodeURIComponent(value).replaceAll('%2F', '/')}`).join('&')}`;
}

/**
 * Trade the code in the link for a key. It lives as long as this tab, except on the
 * user's own phone: there a message opens a new tab. It is of no use any more as soon
 * as the program ends.
 */
export async function enter() {
	// On the way through GitHub's sign-in only the other part of an address survives.
	const link = new URLSearchParams(location.hash.slice(1) || location.search);
	const code = link.get('enter');
	if (!code) {
		if (!usage.post && sessionStorage.getItem(OFFERS_USAGE) === 'yes' && !isAway() && !isGuest()) {
			usage.configure(sendUsage);
		}
		return;
	}
	// A new entrance can be for a guest. Drop the old permission with
	// the old authorization header, before any work on the next link.
	usage.configure(undefined);
	sessionStorage.removeItem(OFFERS_USAGE);
	history.replaceState(null, '', `/${address(link.get('project'), link.get('goal'))}`);
	const response = await ask('/api/enter', { method: 'POST', body: code });
	if (response.ok) {
		const { key, guest, build, usage: offered } = await response.json();
		const place = link.get('keep') === 'yes' && isAway() ? localStorage : sessionStorage;
		[sessionStorage, localStorage].forEach(place => [KEY, GUEST, BUILD].forEach(name => place.removeItem(name)));
		sessionStorage.removeItem(DESKTOP);
		if (!guest && build) place.setItem(BUILD, build);
		if (!guest && link.get('desktop') === 'yes' && !isAway()) {
			sessionStorage.setItem(DESKTOP, 'yes');
			if (offered === true) {
				sessionStorage.setItem(OFFERS_USAGE, 'yes');
				usage.configure(sendUsage);
			}
		}
		place.setItem(KEY, key);
		place.setItem(GUEST, guest ? 'yes' : 'no');
	} else if (!kept(KEY)) {
		throw new Locked();
	}
}

/** An answer from the program: yes, or that it does not know this page. */
async function ask(path, options) {
	const response = await fetch(path, options).catch(() => undefined);
	const ours = response?.headers.get('content-type')?.match(/^application\/(x-nd)?json\b/);
	if (!ours || !response.ok && response.status !== 401) {
		throw new Lost();
	}
	return response;
}

async function send(path, options) {
	const authorization = `Bearer ${kept(KEY)}`;
	const response = await ask(path, { ...options, headers: { authorization } });
	if (response.status === 401) {
		throw new Locked();
	}
	return response;
}

// This request never contains the location, project or a regular RPC body.
async function sendUsage(message) {
	const response = await send('/api/usage', {
		method: 'POST', body: JSON.stringify(message), keepalive: message.kind === 'stop',
	});
	return response.json();
}

/** `project`: the folder that this is about. */
export async function call(method, params = {}, project = whereabouts().project) {
	// Only these object snapshots contain times that must be compared with
	// the host clock. Keep the stamp out of saved runs and tool arguments.
	const clock = method === 'projects/list' || method === 'projects/forget' || method === 'goals/list'
		|| ['oversight/open', 'oversight/demo', 'oversight/canary', 'oversight/audit', 'oversight/review'].includes(method);
	const body = JSON.stringify({ project, method, params, clock: clock || undefined });
	const observe = usage.begin(method, params?.command);
	const answer = await (await send('/api/call', { method: 'POST', body })).json().catch(() => {
		throw new Lost();
	});
	if (answer.error !== undefined) {
		observe?.(false);
		throw new Error(answer.error);
	}
	observe?.(answer.result?.repository !== false);
	return clock && Number.isSafeInteger(answer.at) ? { ...answer.result, at: answer.at } : answer.result;
}

/** Says that somebody still has this page, although they do not look at it. */
export function here() {
	return send('/api/here', { method: 'POST' });
}

/**
 * Calls `tell` for every change of a goal until `signal` ends it. Without a goal it
 * hears what is copied from GitHub, and who signs in.
 */
export async function follow({ project, id }, tell, signal) {
	const body = JSON.stringify({ project, goal: id });
	const response = await send('/api/follow', { method: 'POST', body, signal });
	const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
	let rest = '';
	while (true) {
		const { value, done } = await reader.read();
		if (done) {
			return;
		}
		const lines = (rest + value).split('\n');
		rest = lines.pop();
		for (const line of lines) {
			if (line) {
				tell(JSON.parse(line));
			}
		}
	}
}
