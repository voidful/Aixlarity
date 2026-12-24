# codes

Numbers as short codes that people can read aloud: Crockford's Base32 with a check
character.

- `encode(number) -> str`: digits `0123456789ABCDEFGHJKMNPQRSTVWXYZ` (32 of them, without
  I, L, O and U), without zeros at the front (0 is `0`), and then one check character:
  the rest of the number divided by 37, written with the 32 digits and `*`, `~`, `$`,
  `=`, `U` for 32 to 36.
- `decode(text) -> int` accepts lower case, takes `O` for `0` and `I` and `L` for `1`, and
  ignores `-`.
- `ValueError` if the check character does not fit, for any other character, for a text
  without a digit before the check character, and for negative numbers.

`encode(1234)` is `"16JD"`.
