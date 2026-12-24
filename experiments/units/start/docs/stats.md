# stats

Numbers about numbers. All results are exact: `Fraction`, or values from the list.

- `mean(values)`, `median(values)`: of an even number of values, the median is the mean of the two
  in the middle.
- `quantile(values, q)` for `q` from 0 to 1 (a `Fraction`, an `int`, or a text such as `"0.25"`):
  in the sorted list, position `q * (n - 1)`, counted from 0; between two values, take the
  share of the way from one to the next.
- `modes(values) -> list`: the most frequent values, sorted.
- `spread(values)`: the variance of the whole group (divide by n).
- Values are `int` or `Fraction`. `ValueError` for no values and for `q` outside of 0 to 1.
