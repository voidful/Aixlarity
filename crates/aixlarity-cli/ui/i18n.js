// What the page says, in the language of its user.
//
// English stands in the code, so that whoever reads the code reads the sentence as
// well: t`Show ${n} more`. A dictionary has the same sentence with `{}` for what
// changes, and says by number where it goes, because word order differs. What a
// dictionary does not have stays English, which is better than an empty button.
//
// Titles of tickets and words of agents and users are never touched.

import * as zh from './zh.js';

const KEPT = 'aixlarity-language';

/** By the name that a browser has for it. */
export const LANGUAGES = { en: 'English', 'zh-Hant': '繁體中文' };
const DICTIONARIES = { 'zh-Hant': zh };

/** The one that was chosen here, or the first of the browser's that we have. */
export function languageFor(kept, wanted) {
	if (Object.hasOwn(LANGUAGES, kept)) {
		return kept;
	}
	const known = wanted.map(name => /^zh(?:[-_.@]|$)/i.test(name) ? 'zh-Hant' : /^en(?:[-_.@]|$)/i.test(name) ? 'en' : undefined);
	return known.find(Boolean) ?? 'en';
}

// Tests have no window, and must not depend on the language of a computer.
export const language = globalThis.window ? languageFor(localStorage.getItem(KEPT), navigator.languages) : 'en';
const dictionary = DICTIONARIES[language];

/** For dates and times. English alone does not say whose, so the browser decides. */
export const place = language === 'zh-Hant' ? 'zh-TW' : [];

/** The sentences of all modules are made once, so a new language needs a new start. */
export function speakIn(name) {
	localStorage.setItem(KEPT, name);
	location.reload();
}

/** The pieces around the values, and the order of the values. */
function cutUp(parts, words) {
	const said = words?.[parts.join('{}')];
	if (said === undefined) {
		return { pieces: parts, order: [...parts.keys()] };
	}
	const split = said.split(/\{(\d)\}/);
	return {
		pieces: split.filter((_, i) => i % 2 === 0),
		order: split.filter((_, i) => i % 2 === 1).map(Number),
	};
}

const isChinese = sign => sign >= '\u3000' && sign <= '\u9fff';

/** A space belongs between Chinese and other letters, but not between Chinese ones. */
function join(text, more) {
	const cut = text.length - 1;
	return text[cut] === ' ' && isChinese(text[cut - 1]) && isChinese(more[0]) ? text.slice(0, cut) + more : text + more;
}

export function speaker(words) {
	/** By sentence as it stands in the code, for the same ones are said many times a second. */
	const cut = new WeakMap();
	return (parts, ...values) => {
		let known = cut.get(parts);
		if (!known) {
			cut.set(parts, known = cutUp(parts, words));
		}
		let text = known.pieces[0];
		for (let i = 1; i < known.pieces.length; i++) {
			text = join(join(text, String(values[known.order[i - 1]])), known.pieces[i]);
		}
		return text;
	};
}

export const t = speaker(dictionary?.words);

/** What is counted, if this language has a word of its own for that. */
export const unit = one => dictionary?.units[one];

/** A sentence that the program wrote. It has them in English only. */
export const fromProgram = reader(dictionary?.program, dictionary?.jsonIssues);

// A column from serde_json counts bytes. The editor can select a line
// without treating that number as an offset into a UTF-16 string.
export function jsonLocation(text) {
	const match = typeof text === 'string' && / at line (\d+) column (\d+)$/.exec(text);
	if (!match) return;
	return { line: Number(match[1]), location: match[0].slice(1), body: text.slice(0, match.index) };
}

export function reader(program = {}, jsonIssues) {
	// Keep terse parser terms like “a string” out of ordinary diagnostics.
	const parser = jsonIssues && reader(jsonIssues);
	const patterns = Object.entries(program).map(([sentence, said]) => ({
		pattern: new RegExp(`^${sentence.split('{}').map(piece => piece.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('([^]*?)')}$`),
		said,
	}));
	const known = new Map();
	return text => {
		if (!text || patterns.length === 0) {
			return text;
		}
		if (parser) {
			const at = jsonLocation(text);
			if (at) {
				const why = parser(at.body);
				if (why !== at.body) return parser(at.location) + '：' + why;
			}
		}
		if (!known.has(text)) {
			// Most have a number in them that changes, so this must not grow for ever.
			if (known.size > 500) {
				known.clear();
			}
			known.set(text, read(text));
		}
		return known.get(text);
	};

	/** Only a slot marked + can contain another program notice. File names,
	 * ticket IDs and raw diagnostics must never be interpreted a second time. */
	function read(text, depth = 0) {
		if (depth >= 5) return text;
		for (const { pattern, said } of patterns) {
			const found = text.match(pattern);
			if (found) {
				return said.replace(/\{(\+?)(\d)\}/g, (_, nested, i) => {
					const value = found[Number(i) + 1];
					return nested ? read(value, depth + 1) : value;
				});
			}
		}
		return text;
	}
}
