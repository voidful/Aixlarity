// A very small version of what React does: describe the page, and only the
// differences reach the browser. Elements stay in place while numbers around them
// change, so focus, typed text and scrolling survive several updates a second.
//
// There is no way to put HTML in as text. Ticket titles, commands and diffs are
// written by agents and must never become part of the page's code.

const SVG = new Set(['svg', 'path', 'line', 'g', 'rect', 'circle']);

/** `h('button.big', { onclick }, 'Text', child)` */
export function h(tag, props, ...children) {
	const [name, ...classes] = tag.split('.');
	const all = { ...props };
	const names = [...classes, all.class].filter(Boolean).join(' ');
	if (names) {
		all.class = names;
	}
	return { tag: name, key: all.key, props: all, children: flat(children) };
}

/**
 * A child without a key is known by its place, and one that is not there keeps its
 * place empty. So what comes and goes does not disturb its neighbours: a message
 * above a text box must not cost the user what is in the box.
 */
function flat(children, place = '#', nodes = []) {
	children.forEach((child, i) => {
		if (Array.isArray(child)) {
			flat(child, `${place}${i}.`, nodes);
		} else if (child !== null && child !== undefined && typeof child !== 'boolean') {
			const node = typeof child === 'object' ? child : { text: String(child) };
			node.key ??= place + i;
			nodes.push(node);
		}
	});
	return nodes;
}

/** Make the content of `parent` look like `nodes`. */
export function render(parent, ...nodes) {
	const wanted = flat(nodes);
	update(parent, parent.shown ?? [], wanted);
	parent.shown = wanted;
}

function update(parent, old, wanted) {
	// Nearly always it is the same elements in the same order.
	if (old.length === wanted.length && wanted.every((node, i) => node.key === old[i].key && node.tag === old[i].tag)) {
		wanted.forEach((node, i) => patch(old[i], node));
		return;
	}
	const known = new Map(old.map(node => [node.key, node]));
	const gone = new Set(old);
	for (const node of wanted) {
		const before = known.get(node.key);
		if (before?.tag === node.tag && gone.delete(before)) {
			patch(before, node);
		} else {
			create(node, parent.namespaceURI);
		}
	}
	// Before the rest is put in order, so that nothing has to move up: what moves
	// loses the focus.
	gone.forEach(node => node.element.remove());
	wanted.forEach(({ element }, position) => {
		const here = parent.childNodes[position];
		if (here !== element) {
			parent.insertBefore(element, here ?? null);
		}
	});
}

function create(node, namespace) {
	if (node.tag === undefined) {
		node.element = document.createTextNode(node.text);
		return;
	}
	node.element = SVG.has(node.tag)
		? document.createElementNS('http://www.w3.org/2000/svg', node.tag)
		: document.createElement(node.tag);
	set(node.element, {}, node.props);
	update(node.element, [], node.children, namespace);
	choose(node);
	node.props.ref?.(node.element);
}

/** Whoever hands in the same description again says that nothing in it changed. */
function patch(before, node) {
	if (before === node) {
		return;
	}
	node.element = before.element;
	if (node.tag === undefined) {
		if (before.text !== node.text) {
			node.element.data = node.text;
		}
		return;
	}
	set(node.element, before.props, node.props);
	update(node.element, before.children, node.children);
	choose(node);
}

/** A list can only show a value once it has it as an option. */
function choose(node) {
	if (node.tag === 'select' && node.element.value !== node.props.value) {
		node.element.value = node.props.value;
	}
}

function set(element, before, props) {
	for (const name in props) {
		if (name === 'value' && props.oninput) {
			// The user types into it between two drawings, so what was drawn last
			// says nothing about what it shows now.
			if (!element.editingLimit && element.value !== props.value) {
				element.value = props.value;
				// Replacing a suggested amount moves the caret to the end. If
				// a team change redraws $5 after focus but before "8", preserve
				// the selection or the next input silently becomes $58.
				if (props.class === 'auto-limit' && element.ownerDocument?.activeElement === element) {
					element.select();
				}
			}
		} else if (name === 'checked') {
			// A check and a change of provider may happen before the next
			// frame. The browser has already ticked the box in that case.
			if (element.checked !== Boolean(props.checked)) element.checked = Boolean(props.checked);
		} else if (before[name] !== props[name]) {
			setOne(element, name, props[name], before[name]);
		}
	}
	for (const name in before) {
		if (!(name in props)) {
			setOne(element, name, undefined, before[name]);
		}
	}
}

function setOne(element, name, value, before) {
	if (name === 'key' || name === 'ref') {
		return;
	}
	if (name === 'style') {
		setStyle(element.style, before ?? {}, value ?? {});
	} else if (name.startsWith('on')) {
		element[name] = value ?? null;
	} else if (name === 'value') {
		element.value = value ?? '';
	} else if (name === 'checked') {
		element.checked = Boolean(value);
	} else if (value === undefined || value === null || value === false) {
		element.removeAttribute(name);
	} else {
		element.setAttribute(name, value === true ? '' : value);
	}
}

function setStyle(style, before, wanted) {
	for (const name in wanted) {
		if (before[name] !== wanted[name]) {
			style.setProperty(name, wanted[name]);
		}
	}
	for (const name in before) {
		if (!(name in wanted)) {
			style.removeProperty(name);
		}
	}
}
