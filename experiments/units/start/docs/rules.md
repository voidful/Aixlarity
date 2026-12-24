# rules

`check(expression, facts) -> bool` decides whether an expression is true for the facts, a
dictionary.

- `age >= 18 and (country = "TW" or not blocked)`
- Comparisons: `=`, `!=`, `<`, `<=`, `>`, `>=`, between names, whole numbers (also
  negative), texts in `"` (without quotes inside) and `true` or `false`.
- `not` binds more tightly than `and`, and `and` more than `or`. Comparisons bind more
  tightly than `not`. Brackets as usual. Several `not` in a row are allowed.
- A name or a value alone counts as Python would take it: 0 and `""` are false.
- What does not matter any more is not looked up: `false and unknown` is false.
- Names consist of letters, digits and `_`, and do not begin with a digit. Spaces do not
  matter.
- `KeyError` for a name that is looked up and not among the facts. `ValueError` for an
  expression that is not written like this, also in a part that would not matter, and also
  for a chain such as `1 < 2 < 3`.
