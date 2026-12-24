"""Short codes for frequent symbols; see docs/prefixes.md."""

import heapq


def lengths(counts):
    if any(count < 1 for count in counts.values()):
        raise ValueError("a count is at least 1")
    if len(counts) == 1:
        return dict.fromkeys(counts, 1)
    result = dict.fromkeys(counts, 0)
    heap = [(count, i, [symbol]) for i, (symbol, count) in enumerate(counts.items())]
    heapq.heapify(heap)
    number = len(heap)
    while len(heap) > 1:
        one, two = heapq.heappop(heap), heapq.heappop(heap)
        for symbol in one[2] + two[2]:
            result[symbol] += 1
        heapq.heappush(heap, (one[0] + two[0], number, one[2] + two[2]))
        number += 1
    return result


def codes(lengths):
    result, code, before = {}, -1, 0
    for symbol in sorted(lengths, key=lambda symbol: (lengths[symbol], symbol)):
        length = lengths[symbol]
        if length < 1:
            raise ValueError("a code has at least one bit")
        code = (code + 1) << (length - before)
        if code >> length:
            raise ValueError("there are too many short codes")
        result[symbol] = f"{code:0{length}b}"
        before = length
    return result


def encode(text, codes):
    missing = set(text) - set(codes)
    if missing:
        raise ValueError(f"no code for {sorted(missing)}")
    return "".join(codes[c] for c in text)


def decode(bits, codes):
    symbols = {code: symbol for symbol, code in codes.items()}
    longest = max(map(len, symbols), default=0)
    result, code = "", ""
    for bit in bits:
        code += bit
        if code in symbols:
            result += symbols[code]
            code = ""
        elif len(code) >= longest:
            raise ValueError(f"no symbol for {code}")
    if code:
        raise ValueError("the bits end in the middle of a code")
    return result
