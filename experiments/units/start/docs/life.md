# life

Conway's Game of Life without borders. A generation is a set of cells `(column, row)`.

- `parse(text) -> set` reads lines with `#` for a living cell and `.` for an empty one, the first
  character of the first line being `(0, 0)`. `ValueError` for other characters.
- `step(cells) -> set`: a living cell with two or three living neighbours (of eight) stays, an empty one
  with exactly three comes to life, all others are empty. The argument is not changed.
- `format(cells) -> str` draws the smallest rectangle that holds all cells, without a line break at the
  end. No cells give `""`.
- `period(cells, most) -> int or None`: after how many steps, `most` at most, the same cells return
  for the first time.
- A million steps from the origin things work as they do beside it.
