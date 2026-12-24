# dice

Throws such as `3d6+2`.

- `chances(text) -> dict` maps every possible total to its probability as `Fraction`, sorted by
  total.
- A throw is a sum or difference of parts: `NdS` for N dice with S sides (`d6` means `1d6`), or a
  whole number: `2d4 - d6 + 1`. Spaces between the parts and signs do not matter. It may begin with `-`.
- `3d6k2` keeps only the two highest of three dice, `3d6l1` only the lowest one.
- `at_least(text, total) -> Fraction` is the probability of that total or more.
- N and S are from 1 to 100, and so many dice are kept that at least one and not more than N are.
  `ValueError` for everything else.
- `10d10` and `6d6k3` must take less than two seconds.
