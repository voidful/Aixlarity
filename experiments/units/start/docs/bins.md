# bins

Round borders for the axis of a chart.

- `step(low, high, most) -> Fraction`: the smallest of 1, 2 or 5 times a power of ten (also
  0.1, 0.2, 0.5, …) with which `borders` has at most `most` + 1 entries.
- `borders(low, high, most) -> list` of `Fraction`: multiples of the step, from the largest one not
  above `low` to the smallest one not below `high`.
- `count(values, borders) -> list`: how many values lie in each bin. A value on a border belongs
  to the bin on its right; the last border belongs to the last bin.
- Arguments are `int` or `Fraction`. `ValueError` if `low` is not below `high`, if `most` is
  less than 2, and in `count` for a value outside or fewer than two borders.

`borders(3, 97, 5)` is 0, 20, 40, 60, 80, 100.
