# spans

A span is a pair of whole numbers `(start, end)`; `end` does not belong to it.

- `merge(spans) -> list` sorts them and joins those that overlap or touch.
- `subtract(spans, holes) -> list` returns what is left of `spans` without `holes`.
- `gaps(spans, start, end) -> list` returns what `spans` leave free between `start` and
  `end`.
- All results are sorted, and no two spans in them overlap or touch.
- Empty spans (`start == end`) count as nothing, wherever they come from.
- `ValueError` if a span ends before it starts, also for `start` and `end` of `gaps`.

`subtract([(0, 10)], [(2, 4)])` is `[(0, 2), (4, 10)]`.
