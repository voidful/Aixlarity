# prefixes

Short codes for frequent symbols (Huffman).

- `lengths(counts) -> dict` maps each symbol to the length of its code, so that the sum of
  count times length is as small as possible. `counts` maps symbols (texts) to numbers above 0.
  A single symbol gets length 1. No symbols give `{}`.
- `codes(lengths) -> dict` gives every symbol its canonical code as text of `0` and `1`: sort
  by length and then by symbol; the first code is all zeros; each next one is the one before
  plus one, with zeros added at the end up to its length.
- `encode(text, codes) -> str` and `decode(bits, codes) -> str` for texts made of the symbols,
  each of which is one character.
- `ValueError` for a count below 1, for lengths that allow no such codes (too many short ones),
  for a character without a code, and for bits that end in the middle of a code or fit none.
