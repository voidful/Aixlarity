// Pictures next to the user's words: pasted, dropped, or chosen. A screenshot often
// says in a second what is wrong. Large ones are made smaller here, because agents
// see no more in them, and pay for every pixel.

import { icon } from './appearance.js';
import { h } from './dom.js';
import { t } from './i18n.js';

/** As in `goals/pictures.rs`. */
const MARK = /\[Picture, look at it by reading the file: ([^\]]*)\]/g;
const KINDS = ['image/png', 'image/jpeg', 'image/gif', 'image/webp'];
const LONGEST_EDGE = 2000;
const HEAVY = 1_500_000;
const MOST = 8;

/** For people: the name instead of a long path. */
export const readable = text => text.replace(MARK, (_, path) => t`[picture ${path.split(/[\\/]/).pop()}]`);

/** The pictures that wait next to a box, by the name of the box. */
export const waiting = (app, box) => app.pictures[box] ?? [];

export const forServer = pictures => pictures.map(({ name, data }) => ({ name, data }));

const loading = new WeakMap();
export const preparingPictures = app => !!loading.get(app.pictures);

async function add(app, box, files) {
	if (box !== 'wish') return append(app, box, files);
	if (app.wish?.submitting) return;
	const pictures = app.pictures;
	loading.set(pictures, (loading.get(pictures) ?? 0) + 1);
	app.schedule();
	try {
		await append(app, box, files);
	} finally {
		loading.set(pictures, loading.get(pictures) - 1);
		app.schedule();
	}
}

async function append(app, box, files) {
	const destination = app.pictures;
	const pictures = [...files].filter(file => file.type.startsWith('image/'));
	for (const file of pictures) {
		try {
			if (waiting(app, box).length >= MOST) {
				throw new Error(t`At most ${MOST} pictures at once.`);
			}
			const blob = await lighter(file);
			const url = await asUrl(blob);
			// Async decoding may finish after the user changes projects, or
			// after a different paste has already filled the last slot.
			if (app.pictures !== destination || (box === 'wish' && app.wish?.submitting)) return;
			if (waiting(app, box).length >= MOST) throw new Error(t`At most ${MOST} pictures at once.`);
			app.pictures[box] = [...waiting(app, box), { name: file.name || 'picture', url, data: url.slice(url.indexOf(',') + 1) }];
		} catch (error) {
			app.report(error.message);
		}
		app.schedule();
	}
	return pictures.length;
}

async function lighter(file) {
	const isKnown = KINDS.includes(file.type);
	// Not decoded if there is no need: a moving picture would lose all but its first.
	if (isKnown && file.size <= HEAVY) {
		return file;
	}
	const picture = await createImageBitmap(file).catch(() => {
		throw new Error(t`This browser cannot read “${file.name}”.`);
	});
	const scale = Math.min(1, LONGEST_EDGE / Math.max(picture.width, picture.height));
	const canvas = document.createElement('canvas');
	canvas.width = Math.round(picture.width * scale);
	canvas.height = Math.round(picture.height * scale);
	canvas.getContext('2d').drawImage(picture, 0, 0, canvas.width, canvas.height);
	const as = (kind, quality) => new Promise(done => canvas.toBlob(done, kind, quality));
	const png = await as('image/png');
	return png.size <= HEAVY ? png : as('image/jpeg', 0.9);
}

const asUrl = blob => new Promise((done, failed) => {
	const reader = new FileReader();
	reader.onload = () => done(reader.result);
	reader.onerror = () => failed(reader.error);
	reader.readAsDataURL(blob);
});

/** What a box needs to take pictures. */
export function takes(app, box) {
	return {
		onpaste: event => {
			// Copied from an office program, text comes with a picture of itself.
			if (!event.clipboardData.types.includes('text/plain') && event.clipboardData.files.length > 0) {
				event.preventDefault();
				add(app, box, event.clipboardData.files);
			}
		},
		ondragover: event => event.dataTransfer.types.includes('Files') && event.preventDefault(),
		ondrop: event => {
			if (event.dataTransfer.files.length > 0) {
				event.preventDefault();
				add(app, box, event.dataTransfer.files);
			}
		},
	};
}

/** Shows what is there, and has a button for people who neither paste nor drag. */
export function pictures(app, box) {
	const list = waiting(app, box);
	const without = picture => () => {
		app.pictures[box] = list.filter(other => other !== picture);
		app.schedule();
	};
	return h('div.pictures', { key: `pictures-${box}` },
		list.map((picture, i) => h('span.picture', { key: i },
			h('img', { src: picture.url, alt: picture.name, title: picture.name }),
			h('button.close', { type: 'button', title: t`Take it out`, 'aria-label': t`Take out ${picture.name}`, onclick: without(picture) }, '×'))),
		h('label.link', { key: 'choose', title: t`You can also paste a picture or drop it into the box` },
			box === 'wish' && icon('attach'), t`Add a picture`,
			h('input.unseen', { 'aria-label': t`Add a picture`, type: 'file', accept: 'image/*', multiple: true, onchange: event => {
				add(app, box, event.target.files);
				event.target.value = '';
			} })));
}
