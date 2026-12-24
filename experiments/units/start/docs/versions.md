# versions

`compare(a, b) -> int` and `satisfies(version, wanted) -> bool` for versions such as
`1.4.0` or `2.0.0-beta.2+build5`, as in Semantic Versioning 2.0.

- `compare` returns -1, 0 or 1. What stands after `+` does not count.
- `1.0.0-alpha` comes before `1.0.0`. Of two such additions, compare the parts between
  dots one by one: numbers as numbers, others as text (ASCII), numbers before text; if
  all are equal, the one with fewer parts comes first.
- `ValueError` for what is no version: a number is missing, a number has a zero before
  it (`1.02.0`), an empty part (`1.0.0-a..b`).
- `wanted` is one condition or several with spaces between them that must all hold:
  `>=1.2.0 <2.0.0`. Signs: `=`, `>`, `>=`, `<`, `<=`; no sign means `=`.
- `~1.2.3` means `>=1.2.3 <1.3.0`.
- `^1.2.3` means `>=1.2.3 <2.0.0`; `^0.2.3` means `>=0.2.3 <0.3.0`; `^0.0.3` means
  `>=0.0.3 <0.0.4`.
- Conditions follow `compare` and nothing else, so `2.0.0-beta` satisfies `^1.0.0`.
- `ValueError` if `wanted` is empty.
