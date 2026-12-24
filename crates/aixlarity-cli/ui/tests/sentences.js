// Finds every t`…` in a module, also those inside of others. Enough of JavaScript
// for this page, so that the test needs no packages.

/** The sentences of a module as a dictionary has them, with `{}` for each value. */
export function sentencesOf(text) {
	const found = [];
	let i = 0;
	code();
	return found;

	/** Reads code up to `end`, or up to the end of the module. */
	function code(end) {
		while (i < text.length && text[i] !== end) {
			const two = text.slice(i, i + 2);
			if (two === '//') {
				i = text.indexOf('\n', i);
			} else if (two === '/*') {
				i = text.indexOf('*/', i) + 2;
			} else if (text[i] === '/' && /[(,=:[!&|?{};]\s*$/.test(text.slice(Math.max(0, i - 20), i))) {
				expression();
			} else if (text[i] === '\'' || text[i] === '"') {
				const quote = text[i++];
				while (text[i] !== quote) {
					i += text[i] === '\\' ? 2 : 1;
				}
				i++;
			} else if (text[i] === '`') {
				template(/(^|[^\w$])t$/.test(text.slice(Math.max(0, i - 2), i)));
			} else if (text[i++] === '{') {
				code('}');
				i++;
			}
		}
	}

	function expression() {
		let inSet = false;
		for (i++; text[i] !== '/' || inSet; i++) {
			if (text[i] === '\\') {
				i++;
			} else if (text[i] === '[' || text[i] === ']') {
				inSet = text[i] === '[';
			}
		}
		i++;
	}

	function template(isSentence) {
		let sentence = '';
		i++;
		while (text[i] !== '`') {
			if (text.startsWith('${', i)) {
				i += 2;
				code('}');
				i++;
				sentence += '{}';
			} else {
				i += text[i] === '\\' ? 1 : 0;
				sentence += text[i++];
			}
		}
		i++;
		if (isSentence) {
			found.push(sentence);
		}
	}
}
