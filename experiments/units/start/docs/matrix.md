# matrix

Matrices as lists of rows, with whole numbers or `Fraction`.

- `multiply(a, b) -> list`, `transpose(a) -> list`.
- `determinant(a) -> Fraction` and `inverse(a) -> list` of `Fraction`, both exact.
- `ValueError` if the shapes do not fit, if rows differ in length, if there are no rows or no
  columns, and for `inverse` if there is none.
- The arguments are not changed.
