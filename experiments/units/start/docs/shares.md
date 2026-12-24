# shares

`share(amount, weights) -> list` divides a whole number of cents by weights, so that the
parts add up to exactly the amount.

- Every part is first rounded down. The cents that are left go one by one to the parts
  that lost the most by rounding; if several lost the same, to the one that comes first.
- A part with weight 0 gets 0.
- A negative amount gives the same as the positive one with all signs changed.
- Weights are whole numbers. Results are exact also for very large ones.
- `ValueError` if a weight is negative, or if there is none above 0.

`share(100, [1, 1, 1])` is `[34, 33, 33]`.
