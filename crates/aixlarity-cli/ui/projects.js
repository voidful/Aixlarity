// Which project: one that was open before, one from GitHub, or a folder here.

import { call } from './api.js';
import { h } from './dom.js';
import { strip } from './header.js';
import { count } from './words.js';

/** Of a longer list, people find the rest by typing. */
const SHOWN = 8;

export function nothingChosen() {
	return {
		/** The projects that were open before, and the shelf for new ones. */
		known: undefined,
		/** Who is signed in to GitHub, what is being copied, and the code to sign in with. */
		news: undefined,
		/** The user's repositories on GitHub, once somebody asked for them. */
		repositories: undefined,
		from: '', into: undefined,
		/** The folder that is being looked through, and one that is no repository yet. */
		listing: undefined, bare: undefined,
	};
}

export function projects(app) {
	const { hall } = app;
	if (!hall.known) {
		return h('main.start', {}, strip(app), !app.problem && h('p.dim', {}, 'Reading…'));
	}
	const { projects: known } = hall.known;
	return h('main.start', {},
		strip(app),
		h('h1', {}, 'Which project?'),
		known.length > 0
			? h('ul.goals', {}, known.map(project => entry(app, project)))
			: h('p', {}, 'Agents work on a git repository. Bring one from GitHub or choose a folder. Or look around first: ',
				demoLink(app), '.'),
		h('h2', {}, 'From GitHub'),
		fromGitHub(app),
		h('h2', {}, 'From this computer'),
		fromHere(app),
		known.length > 0 && h('p.last', {}, demoLink(app),
			': 30 tickets and 10 pretend agents that follow a script. No AI, no login, no cost.'));
}

function demoLink(app) {
	const begin = async () => {
		const example = await app.act('projects/example');
		const answer = example && await app.act('goals/demo', {}, example.path);
		if (answer) {
			app.go(example.path, answer.goal.id);
		}
	};
	return h('button.link', { type: 'button', onclick: begin }, 'Try the demo');
}

function entry(app, { path, name, goals, running, needs }) {
	const forget = async () => {
		app.hall.known = await app.act('projects/forget', { path }) ?? app.hall.known;
		app.schedule();
	};
	const state = [
		running && 'agents at work',
		goals > 0 ? count(goals, 'goal') : 'no goals yet',
	].filter(Boolean).join(' · ');
	return h('li', { key: path },
		h('button', { type: 'button', onclick: () => app.go(path) },
			h('b', {}, name),
			h('span.dim', {}, state, ' · ', h('span.mono', {}, path))),
		needs > 0 && h('b.number', { title: 'Needs you' }, needs),
		h('button.close', { type: 'button', title: 'Take it off this list. Nothing is deleted.', 'aria-label': `Take ${name} off this list`, onclick: forget }, '×'));
}

/** Open a folder. One that is not a repository cannot be worked on yet. */
export async function openFolder(app, method, params) {
	const { hall } = app;
	hall.bare = undefined;
	const answer = await app.act(method, params);
	if (answer?.repository) {
		app.go(answer.path);
	} else if (answer) {
		hall.bare = answer;
		app.schedule();
	}
	return answer;
}

// ---- GitHub ----

function fromGitHub(app) {
	const { hall } = app;
	const { shelf } = hall.known;
	const { github, copying } = hall.news ?? {};
	if (copying) {
		const [name, line] = copying;
		return h('div.copying', { key: 'copying', role: 'status' },
			h('p', {}, 'Copying ', h('b', {}, name), '…'),
			h('p.mono.dim', {}, line || 'Asking GitHub'),
			h('button', { type: 'button', onclick: () => app.act('projects/copy_stop') }, 'Stop'));
	}
	const copy = from => openFolder(app, 'projects/copy', { from, into: hall.into?.trim() || shelf });
	const words = hall.from.trim().toLowerCase();
	const found = (hall.repositories ?? []).filter(({ name }) => name.toLowerCase().includes(words));
	const ask = async () => {
		if (hall.repositories || github !== 'signed_in' && github !== 'given') {
			return;
		}
		hall.repositories = [];
		hall.repositories = (await app.act('projects/repositories'))?.repositories;
		app.schedule();
	};
	const type = name => event => {
		hall[name] = event.target.value;
		app.schedule();
	};
	return [
		h('form.copy', { key: 'copy', onsubmit: event => {
			event.preventDefault();
			copy(hall.from);
		} },
			h('label', {}, h('span', {}, 'Repository'), h('input', {
				name: 'from', required: true, value: hall.from, oninput: type('from'), onfocus: ask,
				placeholder: 'owner/name, or its address', spellcheck: 'false', autocapitalize: 'off', autocomplete: 'off',
			})),
			h('label', {}, h('span', {}, 'Into the folder'), h('input.mono', {
				name: 'into', required: true, value: hall.into ?? shelf, oninput: type('into'), spellcheck: 'false',
			})),
			h('button.primary', { type: 'submit' }, 'Copy it here')),
		found.length > 0 && h('ul.found', { key: 'found', 'aria-label': 'Your repositories' },
			found.slice(0, SHOWN).map(({ name, private: closed }) => h('li', { key: name },
				h('button.link', { type: 'button', onclick: () => copy(name) }, name),
				closed && h('span.dim', {}, 'private'))),
			found.length > SHOWN && h('li.dim', { key: 'more' }, `and ${count(found.length - SHOWN, 'other')}`)),
		account(app),
	];
}

/** Public repositories need no account, so signing in is an offer and no gate. */
function account(app) {
	const { hall } = app;
	const { github, code } = hall.news ?? {};
	if (code) {
		return h('div.sign-in', { key: 'code', role: 'status' },
			h('p', {}, 'Type this code on GitHub’s page:'),
			h('p.code', {}, code),
			h('a', { href: hall.known.sign_in_page, target: '_blank', rel: 'noreferrer' }, 'Open GitHub’s page'),
			h('p.dim', {}, 'GitHub’s own program gets and keeps the login. Aixlarity does not see it.'));
	}
	const signIn = async () => {
		if (await app.act('projects/sign_in')) {
			hall.repositories = undefined;
			app.report('You are signed in to GitHub.');
			app.load();
		}
	};
	const offer = h('button.link', { type: 'button', onclick: signIn }, 'Sign in to GitHub');
	switch (github) {
		case 'signed_out': return h('p.dim', { key: 'account' }, 'Public repositories work as they are. For your private ones: ', offer);
		case 'given': return h('p.dim', { key: 'account' }, 'This machine’s own login opens only one repository. For your others: ', offer);
		case 'no_program': return h('p.dim', { key: 'account' }, 'Public repositories work as they are. Private ones need GitHub’s program ', h('code', {}, 'gh'), ', or whatever lets git in when you use a terminal.');
		default: return null;
	}
}

// ---- a folder here ----

/** The window of the app can show the system's own dialog. A browser cannot. */
const dialog = globalThis.webkit?.messageHandlers?.chooseFolder;

function fromHere(app) {
	const { hall } = app;
	const { listing, bare } = hall;
	const look = async path => {
		hall.listing = await app.act('projects/browse', { path }) ?? hall.listing;
		app.schedule();
	};
	const openIt = path => openFolder(app, 'projects/open', { path });
	return [
		bare && h('div.trust', { key: 'bare' },
			h('p', {}, h('b', {}, bare.name), ' is not a git repository yet. Agents need one: each works on a copy of its own, and nothing you have can get lost.'),
			h('button', { type: 'button', onclick: () => openFolder(app, 'projects/begin', { path: bare.path }) }, 'Make it one'),
			' ',
			h('button', { type: 'button', onclick: () => {
				hall.bare = undefined;
				app.schedule();
			} }, 'Choose another')),
		dialog
			? h('button', { key: 'dialog', type: 'button', onclick: () => dialog.postMessage(null) }, 'Choose a folder…')
			: !listing && h('button', { key: 'look', type: 'button', onclick: () => look() }, 'Choose a folder…'),
		listing && h('div.folders', { key: 'folders' },
			h('header', {},
				h('button', { type: 'button', disabled: !listing.above, onclick: () => look(listing.above) }, 'Up'),
				h('span.mono', {}, listing.path),
				h('button', { type: 'button', onclick: () => openIt(listing.path) }, 'Open this folder')),
			h('ul', {}, listing.folders.map(({ name, path, repository }) => h('li', { key: path },
				h('button.link', { type: 'button', onclick: () => look(path) }, name),
				repository && h('button', { type: 'button', onclick: () => openIt(path) }, 'Open')))),
			listing.folders.length === 0 && h('p.dim', {}, 'No folders in here.')),
	];
}

/** While a page has no goal open, it hears what is being copied and who signs in. */
export async function hearHall(app, news) {
	const before = app.hall.news;
	app.hall.news = news;
	if (before?.copying && !news.copying || before?.code && !news.code) {
		// Another page may have asked for it.
		app.hall.known = await call('projects/list').catch(() => app.hall.known);
	}
	app.schedule();
}
