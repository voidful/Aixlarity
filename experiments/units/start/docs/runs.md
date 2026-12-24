# runs

Short texts for characters that repeat: `pack(text) -> str` and `unpack(text) -> str`.

- Three or more equal characters in a row become their number and the character:
  `pack("aaabcc")` is `"3abcc"`.
- A digit or a `\` in the text always gets a `\` before it: `pack("7")` is `"\\7"` in Python,
  and `pack("7777")` is `"4\\7"`.
- `unpack` turns every result of `pack` back. `ValueError` for a number or a `\` at the end, a
  number below 3, a number with a zero before it, and a `\` before any other character.
