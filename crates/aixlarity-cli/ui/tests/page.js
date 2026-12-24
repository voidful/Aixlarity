// As much of a browser's page as dom.js needs, so that its tests run offline and
// without packages. It counts what a real page would punish: elements that are
// made anew lose what was typed into them, and elements that move lose the focus.

export const seen = { made: 0, moved: 0 };

class Node {
	namespaceURI = 'http://www.w3.org/1999/xhtml';
	parent = undefined;

	remove() {
		const all = this.parent.childNodes;
		all.splice(all.indexOf(this), 1);
		this.parent = undefined;
	}
}

class Text extends Node {
	constructor(data) {
		super();
		this.data = data;
	}

	get text() {
		return this.data;
	}
}

class Element extends Node {
	childNodes = [];
	attributes = new Map();
	style = { setProperty: () => { }, removeProperty: () => { } };
	value = '';

	constructor(tag) {
		super();
		this.tag = tag;
	}

	setAttribute(name, value) {
		this.attributes.set(name, String(value));
	}

	removeAttribute(name) {
		this.attributes.delete(name);
	}

	insertBefore(node, before) {
		if (node.parent) {
			seen.moved++;
			node.remove();
		}
		const place = before ? this.childNodes.indexOf(before) : this.childNodes.length;
		this.childNodes.splice(place, 0, node);
		node.parent = this;
	}

	get text() {
		return this.childNodes.map(node => node.text).join('');
	}

	find(tag) {
		for (const node of this.childNodes) {
			const found = node.tag === tag ? node : node.find?.(tag);
			if (found) {
				return found;
			}
		}
		return undefined;
	}
}

const make = tag => {
	seen.made++;
	return new Element(tag);
};

globalThis.document = {
	createElement: make,
	createElementNS: (_, tag) => make(tag),
	createTextNode: data => new Text(data),
};

export const page = () => new Element('main');
