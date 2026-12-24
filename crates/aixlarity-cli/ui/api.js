// Talking to the program that serves this page.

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

/** Trade the code in the link for a key. It lives as long as this tab. */
export async function enter() {
	const code = new URLSearchParams(location.hash.slice(1)).get('enter');
	if (!code) {
		return;
	}
	const { project, id } = whereabouts();
	history.replaceState(null, '', `/${address(project, id)}`);
	const response = await ask('/api/enter', { method: 'POST', body: code });
	if (response.ok) {
		sessionStorage.setItem(KEY, (await response.json()).key);
	} else if (!sessionStorage.getItem(KEY)) {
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
	const authorization = `Bearer ${sessionStorage.getItem(KEY)}`;
	const response = await ask(path, { ...options, headers: { authorization } });
	if (response.status === 401) {
		throw new Locked();
	}
	return response;
}

/** `project`: the folder that this is about. */
export async function call(method, params = {}, project = whereabouts().project) {
	const body = JSON.stringify({ project, method, params });
	const answer = await (await send('/api/call', { method: 'POST', body })).json().catch(() => {
		throw new Lost();
	});
	if (answer.error !== undefined) {
		throw new Error(answer.error);
	}
	return answer.result;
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
