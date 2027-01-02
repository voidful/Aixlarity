// The screen as a whole: what is open, what the user does, and when to draw.
// Every other module turns this state into a part of the page.

import { address, call, enter, follow, here, isGuest, Locked, Lost, whereabouts } from './api.js';
import { reviewLimits } from './allocation.js';
import { initAppearance } from './appearance.js';
import { refresh } from './offer.js';
import { newWish } from './planning.js';
import { preparingPictures } from './pictures.js';
import { choose, chooseOpen, toggle } from './choice.js';
import { coordination, openActivity } from './coordination.js';
import { desk } from './desk.js';
import { h, render } from './dom.js';
import { isUnsaved } from './form.js';
import { header } from './header.js';
import { language, t } from './i18n.js';
import { isWanted, neighbour, place } from './layout.js';
import { besides, list, showLine } from './list.js';
import { arrange, needs } from './needs.js';
import { requests } from './requests.js';
import { sameEvidence, serverNow, take } from './news.js';
import { callAbout } from './notify.js';
import { destination, openSwitcher, switcher, watchOverview } from './overview.js';
import { hearHall, nothingChosen, openFolder, projects } from './projects.js';
import { deliveries, openCorrections, refreshDeliveries, refreshIssues, revisitDeliveries } from './deliveries.js';
import { openRecap, recap } from './recap.js';
import { explanation } from './explain.js';
import { oversight, leaveOversight } from './oversight.js';
import { readResult, result } from './result.js';
import { GUTTER, pointed, score, TOP } from './score.js';
import { looksOn, nothingToSee } from './share.js';
import { before, blank, locked, start } from './start.js';
import { ticket } from './ticket.js';
import { waits } from './waits.js';
import { agents, fold, standing } from './words.js';
import { usage } from './usage.js';
import { usageSettings } from './usage-settings.js';

const root = document.getElementById('app');
// invalid does not bubble. Reveal a hidden user override before the
// browser tries to focus it and explain what needs correcting.
root.addEventListener('invalid', event => {
	const panel = event.target.closest('.advanced');
	if (panel) panel.open = true;
}, true);
document.documentElement.lang = language;
initAppearance();
const VIEW = 'aixlarity-view';
usage.notify = () => {
	if (!usage.post) app.usageDialog = undefined;
	schedule();
};
document.addEventListener('visibilitychange', () => {
	if (!document.hidden) usage.active();
});
window.addEventListener('pagehide', () => {
	app.usageDialog = undefined;
	usage.stop();
});

const app = {
	// For labels only. The server enforces the guest's access in share.rs.
	get guest() { return isGuest(); },
	get onHandoff() { return Boolean(document.activeElement?.closest('.coordination .handoff')); },
	locked: false,
	/** Since when the program does not answer. */
	lost: undefined,
	/** The folder of the project that is open, its goals, and goal files in it. */
	project: undefined,
	workspace: undefined,
	files: undefined,
	/** Who can do the work. */
	executors: undefined,
	/** What is open on GitHub, once somebody asked, and the request that is not answered yet. */
	issues: undefined,
	/** The parts of the project, once somebody wants to give agents only some of them. */
	parts: undefined,
	/** What each goal takes from the disk. */
	sizes: {},
	size: undefined,
	/** For the page where a project is chosen. */
	hall: nothingChosen(),
	/** What the user is about to ask for, on the first page. */
	wish: newWish(),
	...nothingOpen(),

	schedule, go, open, close, select, closeTicket, focusDesk, tell, act, load, look, read, report, show, see,
	showUnread: origin => openSwitcher(app, false, origin),
	unselect: () => choose(app, []),
	/** While nothing is heard, nothing is known: the picture stands still. */
	now: () => app.goal.running && app.goal.mode !== 'draft' ? serverNow(app) : app.goal.updated_at,
	/** The present in the picture, which has no nights and no other breaks. */
	present: () => app.scene.now + (app.scene.runs ? serverNow(app) - app.scene.at : 0),
	/** Where the ticket with this name is in every list, or -1. */
	indexOf(id) {
		const index = app.places.get(id);
		return app.rows[index]?.id === id ? index : -1;
	},
	/** What is known about a kind of agent; without a name, about the goal's own. */
	offer: name => app.executors?.find(({ id }) => id === (name || app.goal.executor)),
	/** Whether a ticket is what the user is looking for. */
	matches(row) {
		if (app.view === 'team' && app.dispatchFilter && row.dispatch?.reason !== app.dispatchFilter) return false;
		const words = fold(app.filter).trim();
		const review = row.review_by ? `${agents(row.review_by.executor)} ${row.review_by.model || ''}` : '';
		const text = fold(`${row.id} ${row.title} ${row.area} ${agents(row.executor || app.goal.executor)} ${row.model || ''} ${review}`);
		return isWanted(row) && (!app.only || app.only.includes(standing(row))) && text.includes(words);
	},
};

function nothingOpen() {
	return {
		id: undefined, goal: undefined, info: undefined, overview: undefined, inspection: undefined, busyWith: undefined,
		// The host address is shared, but a QR code takes its recipient to one particular goal.
		sharing: undefined,
		/** The key for an agent that somebody is typing. */
		keying: undefined,
		/** By the position of the ticket: what it is, and where it goes in the picture. */
		rows: [], clips: [], places: new Map(),
		/** What is around the tickets, what is expected, and what happened by itself. */
		scene: undefined, forecast: undefined, lately: [],
		view: localStorage.getItem(VIEW) ?? 'timeline', zoom: 1, picture: undefined,
		/** Elements that are drawn on their own, and the part of the picture that is. */
		layers: {}, window: undefined,
		filter: '', only: undefined, dispatchFilter: undefined,
		quotaEdit: undefined, savingAllocation: undefined,
		handoffs: undefined, expandedTeam: undefined, teamLimit: undefined, teamChildren: undefined, teamSort: 'impact',
		teamOrder: undefined, teamInUse: 0,
		/** The list: what it is sorted by, what is folded, and its order while it is in use. */
		sort: undefined, folds: new Set(['integrated']), arranged: undefined, inUse: 0,
		/** The decisions in order, and by ticket. */
		needs: [], asks: new Map(),
		requests: undefined, located: undefined, explanation: undefined,
		deliveries: undefined, instructionIssues: undefined, recap: undefined, seenThrough: undefined, waits: undefined, waitSummary: undefined,
		/** Whom the user means, and the frame while the mouse is drawing one. */
		chosen: new Set(), frame: undefined,
		/** The ticket in the drawer, the one with the keyboard, the one under the mouse. */
		selected: undefined, cursor: undefined, hover: undefined,
		/** What the user is writing: for the planner, for agents, and as a ticket. */
		words: { plan: '', tell: '' }, verb: undefined, form: undefined,
		/** Pictures that go along, by the box they are at. */
		pictures: {},
		/** What the user has said about tickets of a plan and not sent yet. */
		remarks: [],
		/** A new ticket that should open as soon as it is on the list. */
		expect: undefined,
		dossier: undefined, popover: undefined, times: undefined, found: undefined,
		/** The result, and by file which tickets it is from. */
		preview: undefined, readingResult: undefined, resultFailed: false, sendingResult: undefined,
		/** From the program, from this page, and what went wrong. */
		message: undefined, toast: undefined, problem: undefined, importProblem: undefined, importRequest: undefined,
		/** Something the user did has not reached the program. */
		unheard: false,
		/** Requests that are answered, tickets left out of an answer, and decisions that show all. */
		sent: new Set(), spared: new Set(), unfolded: new Set(),
		/** The decision that is being refused, and what to do instead. */
		refusing: undefined, instead: '',
	};
}

// ---- what is open ----

let watching;

/** What there is to choose from: the projects, or the goals of one. */
async function load() {
	const { project } = app;
	const route = watching;
	try {
		if (!project) {
			const known = await call('projects/list');
			if (route !== watching) return;
			app.hall.known = known;
		} else {
			const [workspace, { files }] = await Promise.all([call('goals/list', { compact: true }), call('goals/files')]);
			if (route !== watching) {
				return;
			}
			Object.assign(app, { workspace, files, loadingHistory: false });
			// Counting many files takes a while, and nobody has to wait for it.
			workspace.goals.length > 0 && call('goals/sizes').then(({ sizes }) => {
				Object.assign(app, project === app.project && { sizes: sizes ?? {} });
				schedule();
			}, () => {});
		}
		app.lost = undefined;
	} catch (error) {
		if (route !== watching) return;
		// A folder that an old link names may be gone, or no repository any more.
		if (project && !(error instanceof Locked || error instanceof Lost)) {
			go();
			app.afterRoute = () => openFolder(app, 'projects/open', { path: project });
			return;
		}
		fail(error);
	}
	schedule();
}

/** To a goal, to a project, or to the list of projects. */
let navigating;
const drafts = new Map();
let landingDraft;
const DRAFT = 'aixlarity-local-draft';
// Attachments, keys and account choices never go to draft storage.
// A same-tab reload can recover plain text once. A reload never resumes
// billing or starts work. A new sign-in discards even that copy.
window.addEventListener('pagehide', () => {
	if (app.guest || app.locked || app.id || !app.wish.text.trim() || app.wish.submitting) return;
	try {
		sessionStorage.setItem(DRAFT, JSON.stringify({ project: app.project, text: app.wish.text }));
	} catch { /* Private browsing can disallow tab storage. */ }
});
let firstArrival = true;
function recoverDraft() {
	if (!firstArrival) return;
	firstArrival = false;
	try {
		const raw = sessionStorage.getItem(DRAFT);
		sessionStorage.removeItem(DRAFT);
		if (!raw || app.guest || app.id || performance.getEntriesByType('navigation')[0]?.type !== 'reload') return;
		const draft = JSON.parse(raw);
		if (draft.project === app.project && typeof draft.text === 'string') {
			app.wish.text = draft.text;
			app.wish.reviewFirst = true;
			app.routeWarning = t`Draft restored. Check attachments and settings before planning.`;
		}
	} catch { /* Never block the composer on a stale draft. */ }
}
function go(project, goal, request) {
	// A local navigation hint lasts one route. It never becomes part of a
	// link, history entry, guest view or request to the program.
	if (!app.project && project && !goal && preparingPictures(app)) {
		app.routeWarning = t`Wait for your pictures to finish loading.`;
		app.schedule();
		return;
	}
	const carry = !isGuest() && !app.project && project && !goal && (app.wish.text || app.pictures.wish?.length) ? {
		text: app.wish.text, pictures: app.pictures.wish ?? [], review: app.wish.reviewFirst,
	} : undefined;
	navigating = (request || carry) && !isGuest() ? { project, goal, request, carry } : undefined;
	location.hash = address(project, goal);
}

function open(id) {
	go(app.project, id);
}

function close() {
	app.panel = 'history';
	go(app.project);
}

/** A new link may be opened in a page that is already here. */
async function arrive() {
	try {
		if (new URLSearchParams(location.hash.slice(1) || location.search).has('enter')) {
			drafts.clear();
			landingDraft = app.draftChoice = navigating = undefined;
			app.wish = newWish();
			app.pictures = {};
			sessionStorage.removeItem(DRAFT);
		}
		await enter();
		app.locked = false;
	} catch (error) {
		return fail(error);
	}
	route();
}

function route() {
	const { project, id } = whereabouts();
	watching?.abort();
	const leaving = app.project;
	app.focusHistory = !id && project && project === leaving && app.panel === 'history' && app.id;
	const pictures = app.pictures.wish ?? [];
	if (project !== app.project) {
		if (app.guest) {
			drafts.clear();
			landingDraft = undefined;
		} else if (!leaving) {
			landingDraft = app.wish.text || pictures?.length ? { wish: app.wish, pictures } : undefined;
		} else if (!app.wish.submitting) {
			if (app.wish.text || pictures?.length) drafts.set(leaving, { wish: app.wish, pictures });
			else drafts.delete(leaving);
		}
		// Never carry a pasted project draft, selected folders or a billing
		// override from one project into another.
		Object.assign(app, { wish: newWish(), parts: undefined, pictures: {}, panel: undefined, keying: undefined, draftChoice: undefined,
			workspace: undefined, files: undefined, issues: undefined, sizes: {}, hall: nothingChosen(), routeWarning: undefined });
	}
	Object.assign(app, nothingOpen(), { project, id, executors: undefined, machine: undefined, checking: undefined, inventory: undefined,
		checkedAt: undefined, keyUses: undefined, keyRevision: undefined, keying: undefined });
	if (!app.guest && !project && landingDraft) {
		app.wish = landingDraft.wish;
		app.pictures.wish = landingDraft.pictures;
		landingDraft = undefined;
	}
	if (!app.guest && project && project === leaving) app.pictures.wish = pictures;
	if (!app.guest && project && project !== leaving && drafts.has(project)) {
		const saved = drafts.get(project);
		app.wish = saved.wish;
		app.pictures.wish = saved.pictures;
		drafts.delete(project);
	}
	if (!isGuest() && !id && project && navigating?.project === project && navigating.carry) {
		const incoming = navigating.carry;
		const useIncoming = () => {
			// An existing project can have a different payer or reviewer.
			// Start over with client quota when adopting a new brief.
			app.wish = { ...newWish(), text: incoming.text,
				reviewFirst: !!incoming.review };
			app.pictures = { wish: incoming.pictures };
			landingDraft = app.parts = app.keying = app.routeWarning = undefined;
		};
		if (app.wish.text || app.pictures.wish?.length) {
			app.draftChoice = replace => {
				if (isGuest() || app.project !== project || app.id) return;
				app.draftChoice = undefined;
				if (replace) {
					const switched = app.wish.funding !== 'client';
					useIncoming();
					if (switched) {
						app.executors = app.machine = app.inventory = undefined;
						refresh(app);
					}
				}
				app.focusBrief = true;
				app.schedule();
			};
		} else {
			useIncoming();
		}
	}
	recoverDraft();
	app.requested = !isGuest() && navigating?.goal === id && navigating?.project === project
		? navigating?.request : undefined;
	navigating = undefined;
	document.title = project?.split(/[\\/]/).filter(Boolean).at(-1) ?? 'Aixlarity';
	watching = new AbortController();
	const { signal } = watching;
	if (!isGuest()) watchOverview(app, signal, () => refreshIssues(app, true));
	watch({ project, id }, signal);
	if (!isGuest() && !id) {
		app.tabbed = false;
		app.focusBrief = !app.panel || app.panel === 'compose';
		app.loadingHistory = !!app.focusHistory;
	}
	if (id) {
		call('goals/view', { goal: id, with_position: !isGuest() }).then(info => {
			if (signal.aborted) return;
			app.info = info;
			if (!isGuest()) refresh(app);
			if (Number.isSafeInteger(info.seen_through)) app.seenThrough ??= info.seen_through;
			schedule();
		}, error => { if (!signal.aborted) fail(error); });
	} else if (!isGuest()) {
		load();
		if (project) refresh(app);
	}
	app.afterRoute?.();
	app.afterRoute = undefined;
	schedule();
}

async function watch(what, signal) {
	while (!signal.aborted) {
		const front = inFront(signal);
		try {
			await follow(what, news => signal.aborted || hear(news), front.signal);
		} catch (error) {
			if (error instanceof Locked) {
				return fail(error);
			}
		}
		if (front.signal.aborted) {
			await readTitles(what.id, signal);
		} else {
			front.abort();
			app.lost ??= serverNow(app);
			schedule();
			await pause(1000);
		}
	}
}

const pause = ms => new Promise(done => setTimeout(done, ms));
const AWAY_MS = 10_000;
const TITLE_MS = 20_000;

/**
 * Ends when nobody has looked at this tab for a while. For all its tabs together, a
 * browser keeps six connections to a program like ours. If each tab in the background
 * kept listening on one, the seventh would stay empty.
 */
function inFront(signal) {
	const front = new AbortController();
	let timer;
	const turn = () => {
		clearTimeout(timer);
		// This only hints that things have moved while this tab was away.
		// Only a deliberate click in the recap advances the saved mark.
		if (document.hidden) app.seenThrough ??= app.goal?.sequence;
		timer = document.hidden && setTimeout(() => front.abort(), AWAY_MS);
	};
	document.addEventListener('visibilitychange', turn, { signal: front.signal });
	window.addEventListener('focus', () => revisitDeliveries(app), { signal: front.signal });
	signal.addEventListener('abort', () => front.abort(), { once: true });
	turn();
	return front;
}

/** All that is needed until somebody looks at the tab again. */
async function readTitles(id, signal) {
	while (document.hidden && !signal.aborted) {
		const shown = new Promise(done => document.addEventListener('visibilitychange', done, { once: true }));
		await Promise.race([shown, pause(TITLE_MS)]);
		if (!document.hidden || signal.aborted) {
			return;
		}
		const news = await (id ? call('goals/view', { goal: id }) : here()).catch(() => undefined);
		if (news?.goal && !signal.aborted) {
			entitle(news.goal);
		}
	}
}

function hear(news) {
	app.lost = undefined;
	if (news.gone) {
		return close();
	}
	if (news.error) {
		app.problem = news.error;
	} else if (news.hall) {
		return hearHall(app, news.hall);
	} else if (news.message) {
		app[news.message.error ? 'problem' : 'message'] = news.message.text;
	} else {
		take(app, news);
		refreshDeliveries(app);
		refreshIssues(app);
		entitle();
	}
	schedule();
}

/** In a tab that is not in front this is all that happens, and nothing is drawn. */
function entitle(goal = app.goal) {
	const { needs, title: name } = goal;
	callAbout(app.id, goal);
	const title = `${needs.length ? '● ' : ''}${name}`;
	if (document.title !== title) {
		document.title = title;
	}
}

function fail(error) {
	if (error instanceof Locked) {
		usage.configure(undefined);
		app.locked = true;
	} else if (error instanceof Lost) {
		app.lost ??= serverNow(app);
	} else {
		app.problem = error.message;
	}
	schedule();
}

// ---- what the user does ----

let acting;
async function act(method, params = {}, project = app.project, onProblem) {
	const route = watching;
	const request = acting = {};
	app.problem = undefined;
	app.unheard = false;
	app.busyWith = method;
	try {
		if (method === 'goals/command' && app.goal?.funding === 'api') {
			params = { ...params, key_revision: app.keyRevision };
		}
		const result = await call(method, { goal: app.id, ...params }, project);
		if (route !== watching) return;
		app.lost = undefined;
		// The follow stream can outrun the command response. Never move
		// back behind tickets already on screen, even after the last update.
		if (result.goal && project === app.project && result.goal.id === app.id
			&& result.goal.sequence >= (app.goal?.sequence ?? 0)) {
			app.goal = result.goal;
			refreshDeliveries(app);
			refreshIssues(app);
			entitle();
		}
		return result;
	} catch (error) {
		if (route !== watching) return;
		// A lost response does not mean a lost stream. An idle goal may send only heartbeats.
		app.unheard = error instanceof Lost;
		told = {};
		// A rejected form can point to the problem in its own field.
		// Connection loss and expired access still belong to the whole page.
		if (onProblem && !app.unheard && !(error instanceof Locked)) onProblem(error.message);
		else if (!app.unheard) fail(error);
	} finally {
		if (route === watching) {
			if (acting === request) app.busyWith = undefined;
			schedule();
		}
	}
}

const TWICE_MS = 1000;
let told = {};

/** Give the goal a command, see `Command` in the program. */
async function tell(command, more) {
	// A draft estimate can be much lower than the saved limits. Never start
	// or resume in this window while that choice is still unresolved.
	if (reviewLimits(app, command)) return;
	// Until the news arrive a button is still there, and some people click twice.
	const text = JSON.stringify([app.project, app.id, command]);
	if (text === told.text && Date.now() - told.at < TWICE_MS) {
		return;
	}
	told = { text, at: Date.now() };
	app.popover = app.toast = undefined;
	return act('goals/command', { command, ...more });
}

/** Say what came of something the user did, and maybe offer a way back. */
function report(text, name, act) {
	const toast = app.toast = { text, name, act };
	schedule();
	setTimeout(() => {
		if (app.toast === toast) {
			app.toast = undefined;
			schedule();
		}
	}, act ? 20_000 : 6000);
}

/** Bring a decision into view, because the user asked for it. */
function show(kind) {
	app.toast = undefined;
	schedule();
	app.afterDraw = () => root.querySelector(`.decision.${kind}`)?.focus();
}

/** Look at the goal as a timeline or as a list, the next one as well. */
function see(view) {
	if (view !== 'team') app.dispatchFilter = undefined;
	app.view = view;
	localStorage.setItem(VIEW, view);
	schedule();
}

/** Select one ticket and show what there is to read about it. */
function select(index) {
	if (isUnsaved(app)) {
		return;
	}
	// A linked prerequisite or conflict may sit outside this filter.
	if (app.view === 'team' && !app.matches(app.rows[index])) {
		app.dispatchFilter = app.only = undefined;
		app.filter = '';
	}
	choose(app, [index]);
	app.selected = app.cursor = app.reveal = index;
	back();
	read();
}

/** From the result to whatever was there before. */
function back() {
	app.view = app.view === 'result' ? localStorage.getItem(VIEW) ?? 'timeline' : app.view;
}

function closeTicket() {
	app.selected = app.dossier = undefined;
}

function focusDesk() {
	schedule();
	app.afterDraw = () => root.querySelector('.desk textarea')?.focus();
}

/** The words behind a ticket; several changes in a row are read once. */
let reading = 0;

function read() {
	const wait = app.dossier?.index === app.selected ? 700 : 0;
	const mine = ++reading;
	const { signal } = watching;
	setTimeout(async () => {
		const index = app.selected;
		if (mine !== reading || signal.aborted || index === undefined || !app.rows[index]) {
			return;
		}
		const row = app.rows[index];
		const params = { goal: app.id, ticket: row.id };
		const isNew = app.rows[index].suggested === 'add';
		// An old request can finish after switching to a different project
		// whose ticket happens to occupy the exact same position.
		const current = () => !signal.aborted && index === app.selected && sameEvidence(app.rows[index], row);
		try {
			const [data, { diff, binding, file_index }] = await Promise.all([
				call('goals/dossier', params),
				isNew ? { diff: '' } : call('goals/ticket_diff', params),
			]);
			if (current() && mine >= (app.dossier?.read ?? 0)) {
				app.dossier = { index, data, diff, binding, file_index, read: mine };
			}
		} catch (error) {
			if (current() && mine === reading) fail(error);
		}
		schedule();
	}, wait);
}

/** The whole result, file by file. */
function look(recent = false) {
	if (isUnsaved(app)) {
		return;
	}
	app.view = 'result';
	app.dispatchFilter = undefined;
	app.unselect();
	refreshIssues(app, true);
	return readResult(app, recent === true);
}

// ---- drawing ----

let due = false;
let clock;

function schedule() {
	if (!due) {
		due = true;
		// WebKit can withhold every frame when a native window opens
		// fully covered, including the first frame of the macOS trial.
		// Keep ordinary browser tabs on the browser's own frame schedule.
		if (document.hidden && globalThis.webkit?.messageHandlers?.chooseFolder) {
			setTimeout(draw, 250);
		} else {
			requestAnimationFrame(draw);
		}
	}
}

function draw() {
	due = false;
	const log = root.querySelector('.did ol');
	const atEnd = !log || log.scrollHeight - log.scrollTop - log.clientHeight < 30;
	const side = root.querySelector('.side');
	const answering = side?.contains(document.activeElement);
	const wanted = app.scene && !isGuest() && app.requested;
	const corrections = wanted?.kind === 'corrections';
	const catchUp = wanted?.kind === 'recap';
	const activity = wanted?.kind === 'quiet';
	const request = wanted && !corrections && !catchUp && !activity && destination(app.goal.needs, wanted);
	if (app.scene) {
		app.requested = undefined;
		arrange(app, side?.matches(':hover, :has(.decision:focus-within)'), request, wanted?.oldestFirst);
	}
	if (app.scene && app.size) {
		app.picture = place({
			frame: app.scene.frame, clips: app.clips, now: app.present(), zoom: app.zoom, kept: app.picture?.kept,
			width: app.size.width - GUTTER - 40, height: app.size.height - TOP - 12,
		});
	}
	render(root, screen(), usageSettings(app));
	if (app.focusHistory && app.workspace && !app.id) {
		// Return to this goal even when it is outside the ten most recent.
		const goal = [...root.querySelectorAll('.history .goals [data-goal]')]
			.find(button => button.dataset.goal === app.focusHistory);
		if (goal || !app.loadingHistory) {
			app.focusHistory = undefined;
			if (document.activeElement === document.body) (goal ?? root.querySelector('.nav-row[aria-current]'))?.focus();
		}
	}
	const input = app.focusBrief && root.querySelector('.draft-choice button, .draft textarea');
	// Never raise a touch keyboard on arrival or steal focus during a
	// slow preflight. Tabbing from an empty window goes straight to work.
	if (input) {
		app.focusBrief = false;
		// A small window can scroll the document itself, including the
		// project name and billing mode. Don't inherit the project list's
		// scroll offset when bringing a draft into a different workspace.
		window.scrollTo(0, 0);
		input.closest('.writing, .browser-pane')?.scrollTo(0, 0);
		if (document.activeElement === document.body && matchMedia('(pointer: fine)').matches)
			input.focus({ preventScroll: true });
	}
	pointed(app);
	settle();
	const drawn = root.querySelector('.did ol');
	if (drawn && atEnd) {
		drawn.scrollTop = drawn.scrollHeight;
	}
	const afterDraw = app.afterDraw;
	app.afterDraw = undefined;
	afterDraw?.();
	if (activity) {
		openActivity(app);
	} else if (catchUp) {
		openRecap(app, undefined, wanted);
	} else if (corrections) {
		openCorrections(app);
	} else if (wanted) {
		const id = request?.items[0].ticket;
		const card = id && [...root.querySelectorAll('.decision[data-tickets]')]
			.find(node => node.dataset.tickets.split(' ').includes(id));
		if (card) {
			card.focus({ preventScroll: true });
			card.scrollIntoView({ block: 'start' });
		} else {
			report(t`The request changed. Check the current decisions before answering.`);
		}
	}
	if (answering) {
		stayAmongDecisions();
	}
	reveal();
	keepTime();
}

/**
 * Decisions move up when one is answered, and down when a more urgent one comes.
 * A click must not allow what slid under the mouse a moment ago, so for that long
 * a decision takes no answer.
 */
function settle() {
	for (const card of root.querySelectorAll('.decision')) {
		// The preview and apply buttons can occupy exactly the same pixels.
		const primary = card.classList.contains('accept') && card.querySelector('.buttons .primary')?.dataset.result;
		const place = [card.offsetTop, card.offsetHeight, card.dataset.tickets, card.dataset.revision, primary].join(' ');
		if (card.place !== place) {
			card.place = place;
			card.toggleAttribute('data-moved', true);
			clearTimeout(card.settled);
			card.settled = setTimeout(() => card.toggleAttribute('data-moved', false), 500);
		}
	}
}

function screen() {
	if (app.locked) {
		return locked();
	}
	if (isGuest() && !app.goal) {
		return [nothingToSee(app), app.toast && toast()];
	}
	if (app.inspection && !app.goal && !isGuest()) return [oversight(app), app.toast && toast()];
	if (!app.goal) {
		return [app.project ? start(app) : projects(app), app.toast && toast()];
	}
	const view = app.rows.some(isWanted) ? { timeline: score, list, team: coordination, result }[app.view] : blank;
	return h('div.goal', { class: app.lost && 'lost', onclick: closePopover },
		header(app),
		h('main', {},
			h('div.stage', {}, view(app), (app.form || app.selected !== undefined) && ticket(app), app.toast && toast()),
			app.view !== 'result' && !app.form && !isGuest() && desk(app)),
		isGuest() ? looksOn(app) : app.goal.mode === 'draft' ? before(app) : needs(app),
		app.requests && !isGuest() && requests(app),
		app.deliveries && !isGuest() && deliveries(app),
		app.recap && recap(app),
		app.explanation && !isGuest() && explanation(app),
		app.waits && waits(app),
		app.overview?.open && switcher(app));
}

function toast() {
	const { text, name, act } = app.toast;
	const close = () => {
		app.toast = undefined;
		schedule();
	};
	return h('p.toast', { key: 'toast', role: 'status' }, text,
		act && h('button', { type: 'button', onclick: act }, name),
		h('button.close', { type: 'button', 'aria-label': t`Close`, onclick: close }, '×'));
}

function closePopover(event) {
	if (app.popover && !event.target.closest('.popover, .opens, .usage-settings')) {
		app.popover = undefined;
		schedule();
	}
}

/** Time passes also when nothing happens: move by about a pixel at a time. */
function keepTime() {
	clearTimeout(clock);
	if (app.goal) {
		const least = app.rows.length > 300 ? 500 : 100;
		const pixel = app.view === 'timeline' && app.scene?.runs && app.picture ? 1 / app.picture.scale : 1000;
		clock = setTimeout(schedule, app.goal.running ? Math.min(1000, Math.max(least, pixel)) : 20_000);
	}
}

/** Bring a ticket that was chosen elsewhere into view, above the drawer. */
function reveal() {
	const index = app.reveal;
	const box = root.querySelector('.scroll');
	const clip = app.picture?.clips[index];
	if (index === undefined || !app.rows[index]) {
		return;
	}
	const drawer = root.querySelector('.drawer')?.offsetHeight ?? 0;
	// An expanded decision can be taller than the sidebar. Show the actual request.
	const request = root.querySelector(`.decision .which[data-ticket="${app.rows[index].id}"]`);
	if (request) {
		const decision = request.closest('.decision');
		const room = Math.min(window.innerHeight, decision.parentElement.clientHeight);
		if (decision.offsetHeight <= room) decision.scrollIntoView({ block: 'nearest' });
		else request.closest('li').scrollIntoView({ block: 'center' });
	}
	if (app.view === 'list') {
		app.reveal = undefined;
		return showLine(app, index, drawer);
	}
	if (app.view === 'team') {
		app.reveal = undefined;
		const team = root.querySelector('.coordination');
		const card = team?.querySelector(`.handoff[data-index="${index}"]`);
		if (card) {
			const top = card.offsetTop - team.scrollTop;
			if (top < 0 || top + 96 > team.clientHeight - drawer) team.scrollTop = card.offsetTop - 12;
		}
		return;
	}
	if (!box || !clip) {
		return;
	}
	app.reveal = undefined;
	const [top, bottom] = [clip.y, clip.y + app.picture.lane];
	const room = box.clientHeight - TOP - drawer - 24;
	if (top < box.scrollTop) {
		box.scrollTop = top - 12;
	} else if (bottom > box.scrollTop + room) {
		box.scrollTop = bottom - room;
	}
	const wide = box.clientWidth - GUTTER;
	if (clip.x < box.scrollLeft || clip.x + Math.min(clip.w, wide / 2) > box.scrollLeft + wide) {
		box.scrollLeft = clip.x - wide / 3;
	}
}

// ---- keyboard ----

document.onkeydown = event => {
	// Leave Escape and Tab to the modal. In particular, no approval shortcuts.
	if (app.usageDialog || root.querySelector('.jump-list[open]')) return;
	if (app.inspection) {
		if (event.key === 'Escape' && !event.target.closest('textarea, input, select')) leaveOversight(app);
		return;
	}
	if (app.requests || app.deliveries || app.recap || app.explanation || app.overview?.open || app.waits) return;
	if (!app.goal && !app.tabbed && event.target === document.body && event.key === 'Tab' &&
		!event.altKey && !event.metaKey && !event.ctrlKey && !event.isComposing) {
		// A touch device can have an external keyboard. Give Shift+Tab
		// the same destination as on desktop without raising a software
		// keyboard on load. Focus alone must never change billing.
		const first = root.querySelector(event.shiftKey ? '.workspace-bar .funding button:last-child:enabled' : '.draft textarea');
		if (first?.getClientRects().length && (!event.shiftKey || root.querySelector('.wish textarea')?.getClientRects().length)) {
			app.tabbed = true;
			event.preventDefault();
			first.focus();
			return;
		}
	}
	const field = event.target.closest('input:not([type=checkbox]), textarea, select');
	const withKey = event.metaKey || event.ctrlKey;
	if (withKey && event.key.toLowerCase() === 'k' && !event.isComposing && !event.repeat &&
		!event.shiftKey && !event.altKey && event.keyCode !== 229 && !isGuest() && !app.goal) {
		const trigger = root.querySelector('.workspace-bar .jumps');
		if (trigger) { event.preventDefault(); trigger.click(); }
	} else if (withKey && event.key === 'Enter' && !event.isComposing && !event.repeat && !event.shiftKey &&
		event.keyCode !== 229 && event.target.closest('.wish') && !event.target.closest('textarea, .key')) {
		event.preventDefault();
		event.target.closest('.wish').requestSubmit();
	} else if (withKey && event.key === ',' && !app.goal) {
		const prefs = root.querySelector('details.preferences-menu');
		if (prefs && app.project && !app.navExpanded) { app.navExpanded = true; schedule(); }
		if (prefs) {
			event.preventDefault();
			prefs.open = !prefs.open;
			prefs.querySelector('summary')?.focus();
		}
	} else if (event.key === 'Escape') {
		const menu = root.querySelector('.preferences-menu[open]');
		if (menu) { menu.open = false; menu.querySelector('summary')?.focus(); return; }
		if (app.navExpanded && !app.goal && !field) { app.navExpanded = false; schedule(); root.querySelector('.nav-more')?.focus(); return; }
		escape(field);
	} else if (withKey && event.key === 'a' && !field && app.goal && app.view !== 'result') {
		event.preventDefault();
		chooseOpen(app);
	} else if (field || withKey || event.altKey || !app.goal) {
		return;
	} else if (event.key === '/') {
		event.preventDefault();
		root.querySelector('.filter')?.focus();
	} else if (event.key === '?') {
		event.preventDefault();
		app.popover = app.popover === 'help' ? undefined : 'help';
		schedule();
	} else if (event.key === 'g' && app.overview) {
		event.preventDefault();
		openSwitcher(app, true);
	} else if (event.key === 't') {
		event.preventDefault();
		focusDesk();
	} else if (event.key === 'x' && app.rows[app.cursor] && app.matches(app.rows[app.cursor]) && !app.form) {
		toggle(app, app.cursor);
	} else if (event.key.startsWith('Arrow') && app.view !== 'result') {
		move(event);
	} else if (event.key === 'j' || event.key === 'k') {
		step(event.key === 'j' ? 1 : -1);
	} else if (event.key === ' ' && !event.target.closest('button, input, summary') && app.needs.length > 0) {
		// The largest key for what is needed most: whatever waits for the user next.
		event.preventDefault();
		step(1);
	} else if (event.key === 'y' || event.key === 'n') {
		// Only for a decision that visibly has the keyboard. There is no key that
		// allows something the user has not gone to.
		if (!event.target.closest('[data-located], [data-summary]')) {
			event.target.closest('.decision:not([data-moved])')?.querySelector(`[data-key=${event.key}]`)?.click();
		}
	}
};

function escape(field) {
	if (app.popover) {
		app.popover = undefined;
	} else if (field) {
		if (field.matches('.filter')) {
			app.filter = '';
		}
		field.blur();
	} else if (app.form) {
		// What somebody typed does not go with one key.
		return;
	} else if (app.chosen.size > 0) {
		return app.unselect();
	} else if (app.view === 'result') {
		back();
		// Return to a read-only action. Never focus Apply on dismissal.
		app.afterDraw = () => root.querySelector('[data-result="look"], [data-result="preview"]')?.focus();
	} else {
		app.dispatchFilter = undefined;
		app.only = undefined;
		app.filter = '';
	}
	schedule();
}

function move(event) {
	if (app.view === 'team') {
		if (app.form || !event.target.closest('.coordination') || !['ArrowUp', 'ArrowDown'].includes(event.key)) return;
		const cards = [...root.querySelectorAll('.handoff')];
		const position = cards.indexOf(event.target.closest('.handoff'));
		const next = cards[position + (event.key === 'ArrowDown' ? 1 : -1)];
		const fromSort = position < 0 && event.key === 'ArrowDown' && event.target.closest('[data-sort]');
		if ((!fromSort && position < 0) || !next) return;
		event.preventDefault();
		app.cursor = Number(next.dataset.index);
		next.querySelector('.inspect').focus();
		return;
	}
	const onPage = event.target === document.body || event.target.closest('.score, .list');
	const next = onPage && !app.form
		&& (app.view === 'list' ? besides(app, event.key) : nextTo(event.key));
	if (next === false || next === undefined) {
		return;
	}
	event.preventDefault();
	if (app.selected !== undefined) {
		select(next);
	}
	app.cursor = app.reveal = next;
	draw();
	root.querySelector(`.clip[data-index="${next}"], .line[data-index="${next}"] .link`)?.focus({ preventScroll: true });
}

/** The ticket beside the one with the keyboard, or the first that is not done. */
function nextTo(key) {
	const { clips = [], drawn = [] } = app.picture ?? {};
	const from = clips[app.cursor];
	return (from ? neighbour(drawn, from, key) : drawn.find(clip => !clip.done) ?? drawn[0])?.index;
}

/**
 * A decision goes away with its answer, and the focus with it. Whoever listens to the page
 * would be back at its beginning. Not to the next decision: a second Y would allow that.
 */
function stayAmongDecisions() {
	const { activeElement } = document;
	if (activeElement === document.body || activeElement?.disabled) {
		root.querySelector('.side h2')?.focus({ preventScroll: true });
	}
}

/** To another decision, and around: after the last one comes the first. */
function step(by) {
	const all = [...root.querySelectorAll('.decision')];
	const here = all.indexOf(document.activeElement?.closest('.decision'));
	const next = here === -1 ? (by > 0 ? 0 : -1) : (here + by) % all.length;
	all.at(next)?.focus();
}

// ---- start ----

// Safari gives no focus to a button that is clicked. Then nobody could tell afterwards
// where the user was.
root.addEventListener('click', event => event.target.closest('.decision button')?.focus(), true);
window.onhashchange = arrive;
window.onresize = schedule;
arrive();
