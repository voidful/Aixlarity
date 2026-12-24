// A link as a picture that the camera of a phone reads: QR Code, ISO/IEC 18004.
//
// Only what a link needs: bytes, the lowest level of error correction, and versions up
// to 20. A link that opens the screen must not pass through somebody else's service
// just to become a picture. The arithmetic follows Project Nayuki's
// description, "Creating a QR Code step by step".

const EC_PER_BLOCK = [7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28];
const BLOCKS = [1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8];

/** Rows of true for dark. Undefined: the text is too long. */
export function qr(text) {
	const bytes = [...new TextEncoder().encode(text)];
	const version = BLOCKS.findIndex((_, i) => bytes.length * 8 + 4 + (i < 9 ? 8 : 16) <= dataBytes(i + 1) * 8) + 1;
	if (version === 0) {
		return undefined;
	}
	const codewords = interleave(packed(bytes, version), version);
	const drawn = [0, 1, 2, 3, 4, 5, 6, 7].map(mask => draw(codewords, version, mask));
	return drawn.reduce((best, other) => penalty(other) < penalty(best) ? other : best);
}

/** Codewords that fit beside the patterns that every code has. */
function allBytes(version) {
	const aligned = version < 2 ? 0 : Math.floor(version / 7) + 2;
	const bits = (16 * version + 128) * version + 64
		- (version < 2 ? 0 : (25 * aligned - 10) * aligned - 55) - (version < 7 ? 0 : 36);
	return Math.floor(bits / 8);
}

const dataBytes = version => allBytes(version) - EC_PER_BLOCK[version - 1] * BLOCKS[version - 1];

function packed(bytes, version) {
	const bits = [];
	const put = (value, length) => {
		for (let i = length - 1; i >= 0; i--) {
			bits.push(value >> i & 1);
		}
	};
	put(4, 4);
	put(bytes.length, version < 10 ? 8 : 16);
	bytes.forEach(byte => put(byte, 8));
	const room = dataBytes(version) * 8;
	put(0, Math.min(4, room - bits.length));
	put(0, -bits.length & 7);
	for (let fill = 0xEC; bits.length < room; fill ^= 0xEC ^ 0x11) {
		put(fill, 8);
	}
	return Array.from({ length: room / 8 }, (_, i) => bits.slice(i * 8, i * 8 + 8).reduce((sum, bit) => sum * 2 + bit, 0));
}

// ---- error correction ----

function times(a, b) {
	let product = 0;
	for (let i = 7; i >= 0; i--) {
		product = product << 1 ^ (product >> 7) * 0x11D;
		product ^= (b >> i & 1) * a;
	}
	return product;
}

function divisor(degree) {
	const result = [...Array(degree - 1).fill(0), 1];
	for (let i = 0, root = 1; i < degree; i++, root = times(root, 2)) {
		for (let j = 0; j < degree; j++) {
			result[j] = times(result[j], root) ^ (result[j + 1] ?? 0);
		}
	}
	return result;
}

function remainder(data, by) {
	const result = by.map(() => 0);
	for (const byte of data) {
		const factor = byte ^ result.shift();
		result.push(0);
		by.forEach((coefficient, i) => { result[i] ^= times(coefficient, factor); });
	}
	return result;
}

/** Spread over the picture, so that a stain takes a little of many blocks. */
function interleave(data, version) {
	const [count, extra] = [BLOCKS[version - 1], EC_PER_BLOCK[version - 1]];
	const short = Math.floor(data.length / count);
	const longFrom = count - data.length % count;
	const by = divisor(extra);
	let at = 0;
	const blocks = Array.from({ length: count }, (_, i) => {
		const block = data.slice(at, at += short + (i >= longFrom ? 1 : 0));
		return { block, check: remainder(block, by) };
	});
	const mixed = [];
	for (let i = 0; i <= short; i++) {
		blocks.forEach(({ block }) => i < block.length && mixed.push(block[i]));
	}
	for (let i = 0; i < extra; i++) {
		blocks.forEach(({ check }) => mixed.push(check[i]));
	}
	return mixed;
}

// ---- the picture ----

const MASKS = [
	(x, y) => (x + y) % 2, (x, y) => y % 2, x => x % 3, (x, y) => (x + y) % 3,
	(x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2, (x, y) => x * y % 2 + x * y % 3,
	(x, y) => (x * y % 2 + x * y % 3) % 2, (x, y) => ((x + y) % 2 + x * y % 3) % 2,
];

function draw(codewords, version, mask) {
	const size = version * 4 + 17;
	const rows = Array.from({ length: size }, () => Array(size).fill(undefined));
	const set = (x, y, dark) => { rows[y][x] = Boolean(dark); };
	const square = (x, y, reach, isDark) => {
		for (let dy = -reach; dy <= reach; dy++) {
			for (let dx = -reach; dx <= reach; dx++) {
				if (rows[y + dy] && x + dx >= 0 && x + dx < size) {
					set(x + dx, y + dy, isDark(Math.max(Math.abs(dx), Math.abs(dy))));
				}
			}
		}
	};
	for (let i = 0; i < size; i++) {
		set(6, i, i % 2 === 0);
		set(i, 6, i % 2 === 0);
	}
	for (const [x, y] of [[3, 3], [size - 4, 3], [3, size - 4]]) {
		square(x, y, 4, ring => ring !== 2 && ring !== 4);
	}
	const places = alignments(version, size);
	places.forEach((x, i) => places.forEach((y, j) => {
		const isCorner = i === 0 && (j === 0 || j === places.length - 1) || i === places.length - 1 && j === 0;
		!isCorner && square(x, y, 2, ring => ring !== 1);
	}));
	format(set, size, mask);
	version >= 7 && versions(set, size, version);

	let bit = 0;
	for (let right = size - 1; right > 0; right -= right === 8 ? 3 : 2) {
		column(right, (right + 1 & 2) === 0);
	}
	return rows;

	function column(right, isUp) {
		for (let i = 0; i < size; i++) {
			for (const x of [right, right - 1]) {
				const y = isUp ? size - 1 - i : i;
				if (rows[y][x] === undefined) {
					const dark = codewords[bit >> 3] >> 7 - (bit & 7) & 1;
					bit++;
					set(x, y, dark ^ (MASKS[mask](x, y) === 0 ? 1 : 0));
				}
			}
		}
	}
}

function alignments(version, size) {
	if (version === 1) {
		return [];
	}
	const count = Math.floor(version / 7) + 2;
	const step = Math.ceil((version * 4 + 4) / (count * 2 - 2)) * 2;
	return [6, ...Array.from({ length: count - 1 }, (_, i) => size - 7 - i * step).reverse()];
}

function format(set, size, mask) {
	const data = 1 << 3 | mask;
	let rest = data;
	for (let i = 0; i < 10; i++) {
		rest = rest << 1 ^ (rest >> 9) * 0x537;
	}
	const bits = (data << 10 | rest) ^ 0x5412;
	const bit = i => bits >> i & 1;
	for (let i = 0; i < 15; i++) {
		// Around the corner at the top left, and once more along the other two.
		i < 6 ? set(8, i, bit(i)) : i < 8 ? set(8, i + 1, bit(i)) : i === 8 ? set(7, 8, bit(i)) : set(14 - i, 8, bit(i));
		i < 8 ? set(size - 1 - i, 8, bit(i)) : set(8, size - 15 + i, bit(i));
	}
	set(8, size - 8, 1);
}

function versions(set, size, version) {
	let rest = version;
	for (let i = 0; i < 12; i++) {
		rest = rest << 1 ^ (rest >> 11) * 0x1F25;
	}
	const bits = version << 12 | rest;
	for (let i = 0; i < 18; i++) {
		const [a, b] = [size - 11 + i % 3, Math.floor(i / 3)];
		set(a, b, bits >> i & 1);
		set(b, a, bits >> i & 1);
	}
}

/** How hard a picture is to read: long runs, large areas, false corners, too dark. */
function penalty(rows) {
	const size = rows.length;
	const columns = rows.map((_, x) => rows.map(row => row[x]));
	let sum = 0;
	for (const line of [...rows, ...columns]) {
		const text = line.map(dark => dark ? '1' : '0').join('');
		for (const [run] of text.matchAll(/0{5,}|1{5,}/g)) {
			sum += run.length - 2;
		}
		sum += 40 * [...text.matchAll(/(?=00001011101|10111010000)/g)].length;
	}
	for (let y = 1; y < size; y++) {
		for (let x = 1; x < size; x++) {
			const dark = rows[y][x];
			sum += dark === rows[y - 1][x] && dark === rows[y][x - 1] && dark === rows[y - 1][x - 1] ? 3 : 0;
		}
	}
	const dark = rows.flat().filter(Boolean).length / size ** 2;
	return sum + 10 * Math.floor(Math.abs(dark - 0.5) * 20);
}
