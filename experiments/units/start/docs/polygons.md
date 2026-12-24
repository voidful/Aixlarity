# polygons

A polygon is a list of corners `(x, y)` with whole numbers, in either direction, without the
first one repeated at the end.

- `area(corners) -> Fraction`, never negative.
- `contains(corners, point) -> bool`; a point on an edge or a corner counts as inside.
- `is_convex(corners) -> bool`; corners on a straight line between their neighbours do not
  matter. Corners never cross themselves.
- `ValueError` for fewer than three corners, and for `is_convex` if all lie on one line.
- All results are exact, also for large numbers.
