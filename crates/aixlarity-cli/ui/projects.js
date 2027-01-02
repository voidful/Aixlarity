// Which project: one that was open before, one from GitHub, or a folder here.

import { jumps } from './inspector.js';
import { brief } from './brief.js';
import { newWish } from './planning.js';
import { icon, wordmark } from './appearance.js';
import { call } from './api.js';
import { h } from './dom.js';
import { strip } from './header.js';
import { preferences } from './help.js';
import { fromProgram, language, t } from './i18n.js';
import { overview } from './overview.js';
import { launchOversight } from './oversight.js';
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
		return h('main.start', {}, strip(app), !app.problem && h('p.dim', {}, t`Reading…`));
	}
	const { projects: known } = hall.known;
	app.wish ??= newWish();
	app.pictures ??= {};
	const [bare, button, listing] = fromHere(app);
	const github = hall.section === 'github' || hall.news?.copying || hall.news?.code;
	const tab = (id, glyph, label) => h('button.nav-row', {
		type: 'button', 'aria-current': (github ? id === 'github' : id === 'local') ? 'page' : undefined,
		onclick: () => { hall.section = id; app.schedule(); },
	}, icon(glyph), label);
	return h('main.start.welcome', {},
		h('nav.rail', { 'aria-label': t`Project navigation` },
			h('div.brand', {}, wordmark(true), h('b', {}, 'Aixlarity')),
			tab('local', 'folder', t`From this computer`),
			tab('github', 'branch', t`From GitHub`),
			h('section.rail-history', {},
				h('h2', {}, t`Recent projects`),
				known.length ? h('ul.goals', {}, known.slice(0, SHOWN).map(project => entry(app, project))) :
					h('p.dim', {}, t`Open a folder to get started.`)),
			h('div.rail-foot', {}, launchOversight(app), preferences(app))),
		h('section.workspace', {},
			h('header.workspace-bar', {}, h('h1', {}, github ? t`From GitHub` : t`Projects`), !github && jumps(app, true)),
			strip(app),
			h('div.browser-pane', {},
				github ? h('section.remote', {}, fromGitHub(app)) :
					[h('section.local', {}, brief(app, undefined, { button, recent: known[0], other: [bare, listing] })),
					overview(app),
					known.length > 0 && h('section.recent', {},
						h('h2', {}, icon('clock'), t`Recent projects`),
						h('ul.goals', {}, known.map(project => entry(app, project))))],
				h('div.practice', {}, demoLink(app), h('span.dim', {}, t`30 tickets, 10 simulated agents. No login or AI usage.`)))));
}

function demoLink(app) {
	const begin = async () => {
		const example = await app.act('projects/example');
		const answer = example && await app.act('goals/demo', { language }, example.path);
		if (answer) {
			app.go(example.path, answer.goal.id);
		}
	};
	// The app looks for this mark when it tests itself, in whatever language the page is.
	return h('button.link', { type: 'button', 'data-demo': '', onclick: begin }, icon('play'), t`Try the demo`);
}

function entry(app, { path, name, goals, running, needs }) {
	const forget = async () => {
		app.hall.known = await app.act('projects/forget', { path }) ?? app.hall.known;
		app.schedule();
	};
	const state = [
		running && t`agents at work`,
		goals > 0 ? count(goals, 'goal') : t`no goals yet`,
	].filter(Boolean).join(' · ');
	return h('li', { key: path },
		h('button', { type: 'button', onclick: () => app.go(path) },
			h('b', {}, name),
			h('span.dim', {}, state, ' · ', h('span.mono', {}, path))),
		needs > 0 && h('b.number', { title: t`Needs you` }, needs),
		h('button.close', { type: 'button', title: t`Take it off this list. Nothing is deleted.`, 'aria-label': t`Take ${name} off this list`, onclick: forget }, '×'));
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
			h('p', {}, t`Copying `, h('b', {}, name), '…'),
			h('p.mono.dim', {}, fromProgram(line) || t`Asking GitHub`),
			h('button', { type: 'button', onclick: () => app.act('projects/copy_stop') }, t`Stop`));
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
			h('label', {}, h('span', {}, t`Repository`), h('input', {
				name: 'from', required: true, value: hall.from, oninput: type('from'), onfocus: ask,
				placeholder: t`owner/name, or its address`, spellcheck: 'false', autocapitalize: 'off', autocomplete: 'off',
			})),
			h('label', {}, h('span', {}, t`Into the folder`), h('input.mono', {
				name: 'into', required: true, value: hall.into ?? shelf, oninput: type('into'), spellcheck: 'false',
			})),
			h('button.primary', { type: 'submit' }, t`Copy it here`)),
		found.length > 0 && h('ul.found', { key: 'found', 'aria-label': t`Your repositories` },
			found.slice(0, SHOWN).map(({ name, private: closed }) => h('li', { key: name },
				h('button.link', { type: 'button', onclick: () => copy(name) }, name),
				closed && h('span.dim', {}, t`private`))),
			found.length > SHOWN && h('li.dim', { key: 'more' }, t`and ${count(found.length - SHOWN, 'other')}`)),
		account(app),
	];
}

/** Public repositories need no account, so signing in is an offer and no gate. */
function account(app) {
	const { hall } = app;
	const { github, code } = hall.news ?? {};
	if (code) {
		return h('div.sign-in', { key: 'code', role: 'status' },
			h('p', {}, t`Type this code on GitHub’s page:`),
			h('p.code', {}, code),
			h('a', { href: hall.known.sign_in_page, target: '_blank', rel: 'noreferrer' }, t`Open GitHub’s page`),
			h('p.dim', {}, t`GitHub’s own program gets and keeps the login. Aixlarity does not see it.`));
	}
	const signIn = async () => {
		if (await app.act('projects/sign_in')) {
			hall.repositories = undefined;
			app.report(t`You are signed in to GitHub.`);
			app.load();
		}
	};
	const offer = h('button.link', { type: 'button', onclick: signIn }, t`Sign in to GitHub`);
	switch (github) {
		case 'signed_out': return h('p.dim', { key: 'account' }, t`Public repositories work as they are. For your private ones: `, offer);
		case 'given': return h('p.dim', { key: 'account' }, t`This machine’s own login opens only one repository. For your others: `, offer);
		case 'no_program': return h('p.dim', { key: 'account' }, t`Public repositories work as they are. Private ones need GitHub’s program `, h('code', {}, 'gh'), t`, or whatever lets git in when you use a terminal.`);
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
			h('p', {}, h('b', {}, bare.name), t` is not a git repository yet. Agents need one: each works on a copy of its own, and nothing you have can get lost.`),
			h('button', { type: 'button', onclick: () => openFolder(app, 'projects/begin', { path: bare.path }) }, t`Make it one`),
			' ',
			h('button', { type: 'button', onclick: () => {
				hall.bare = undefined;
				app.schedule();
			} }, t`Choose another`)),
		dialog
			? h('button.primary', { key: 'dialog', type: 'button', onclick: () => dialog.postMessage(null) }, t`Choose a folder…`, icon('arrow'))
			: !listing && h('button.primary', { key: 'look', type: 'button', onclick: () => look() }, t`Choose a folder…`, icon('arrow')),
		listing && h('div.folders', { key: 'folders' },
			h('header', {},
				h('button', { type: 'button', disabled: !listing.above, onclick: () => look(listing.above) }, t`Up`),
				h('span.mono', {}, listing.path),
				h('button', { type: 'button', onclick: () => openIt(listing.path) }, t`Open this folder`)),
			h('ul', {}, listing.folders.map(({ name, path, repository }) => h('li', { key: path },
				h('button.link', { type: 'button', onclick: () => look(path) }, name),
				repository && h('button', { type: 'button', onclick: () => openIt(path) }, t`Open`)))),
			listing.folders.length === 0 && h('p.dim', {}, t`No folders in here.`)),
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
