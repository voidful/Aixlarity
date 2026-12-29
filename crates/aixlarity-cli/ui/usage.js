// A window starts with no permission, no observations and no queue. Keep
// everything in memory. The local server checks each event independently.
import { desktopPains, desktopNeeds } from './usage-codes.js';

const lifetime = 24 * 60 * 60 * 1000;

const requests = new Map([
	['projects/open', 'project'], ['projects/begin', 'project'], ['projects/copy', 'project'],
	['goals/demo', 'demo'], ['goals/plan', 'plan'], ['goals/create', 'goal'],
	['goals/recap', 'recap'], ['goals/explain', 'report'], ['goals/diff', 'review'],
	['goals/accept', 'accept'], ['oversight/review', 'oversight'], ['oversight/audit', 'oversight'],
]);
const commands = new Map([['workers', 'quota'], ['budget', 'quota'], ['request', 'direct'], ['say', 'direct']]);

// Only user actions with a real RPC response. Exclude polling, passive quota
// previews, permission decisions, raw errors and all command arguments.
function operation(method, command) {
	if (method !== 'goals/command') return requests.get(method);
	if (command?.do === 'mode' && command.mode === 'running') return 'dispatch';
	return commands.get(command?.do);
}

export const optedOut = (settings = globalThis.navigator) => settings?.globalPrivacyControl === true
	|| ['1', 'yes'].includes(settings?.doNotTrack);

export class WindowUsage {
	constructor(blocked = optedOut) {
		this.blocked = blocked;
		this.notify = () => {};
	}

	configure(post) {
		this.post = post;
		this.stop();
	}

	async allow(lang) {
		if (!this.post || this.blocked() || this.session || !['zh_tw', 'en'].includes(lang)) return;
		const session = this.session = {
			seen: new Map(), tail: Promise.resolve(), post: this.post, expires: Date.now() + lifetime,
		};
		// A quiet window should show that sharing is off even if nobody
		// performs another operation. Suspended windows also check on wake.
		session.timer = setTimeout(() => {
			if (session === this.session) this.stop();
		}, lifetime);
		session.timer.unref?.();
		this.failed = false;
		this.notify();
		const reply = await session.post({ kind: 'allow', lang }).catch(() => undefined);
		if (reply?.ok && typeof reply.permit === 'string' && reply.permit) session.permit = reply.permit;
		if (session !== this.session || this.blocked() || Date.now() >= session.expires) {
			if (session === this.session) this.stop();
			else this.revoke(session);
			return;
		}
		if (!session.permit) return this.stop(true);
		this.notify();
	}

	revoke(session) {
		if (session?.permit) session.post({ kind: 'stop', permit: session.permit }).catch(() => {});
	}

	stop(failed = false) {
		const session = this.session;
		if (session) clearTimeout(session.timer);
		this.session = undefined;
		this.failed = failed;
		this.revoke(session);
		this.notify();
	}

	active(session = this.session) {
		if (!session?.permit || session !== this.session) return false;
		if (!this.blocked() && Date.now() < session.expires) return true;
		this.stop();
		return false;
	}

	// The form may be filled more quickly than its opening can be observed.
	// Keep those operations in order. A stop invalidates every queued item.
	record(session, event) {
		session.tail = session.tail.then(async () => {
			if (!this.active(session)) return false;
			const reply = await session.post({ kind: 'record', permit: session.permit, event }).catch(() => undefined);
			if (!this.active(session)) return false;
			if (!reply?.ok) this.stop(true);
			return !!reply?.ok;
		});
		return session.tail;
	}

	// Capture eligibility at the start of an operation. Opting in while it
	// runs cannot report it, nor can an old reply enter a new session.
	begin(method, command) {
		const session = this.session;
		if (!this.active(session)) return;
		const task = operation(method, command);
		if (!task || session.seen.get(task)) return;
		return ok => {
			if (!this.active(session) || typeof ok !== 'boolean') return;
			if (session.seen.has(task) && (session.seen.get(task) || !ok)) return;
			session.seen.set(task, ok);
			return this.record(session, { kind: 'operation', task, ok });
		};
	}

	survey(kind, pain, need) {
		const session = this.session;
		if (!this.active(session) || session.sent || session.sending) return;
		if (kind === 'need_submit') {
			if (!session.open || !desktopPains.includes(pain) || !desktopNeeds.includes(need)) return;
			session.sending = true;
			this.notify();
			return this.record(session, { kind, pain, need }).then(sent => {
				if (this.active(session)) {
					session.sending = false;
					session.sent = sent;
					session.open = false;
					this.notify();
				}
				return sent;
			});
		}
		if (!['need_open', 'need_cancel'].includes(kind) || !!session.open === (kind === 'need_open')) return;
		session.open = kind === 'need_open';
		this.notify();
		if (session.seen.has(kind)) return;
		session.seen.set(kind, true);
		return this.record(session, { kind });
	}
}

export const usage = new WindowUsage();
