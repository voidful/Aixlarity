# outline

Nested lists as text with two spaces for each level.

- `parse(text) -> list` returns pairs of a title and the list of what is below it:
  `"a\n  b\nc"` is `[("a", [("b", [])]), ("c", [])]`.
- `format(items) -> str` writes the same text again, without a line break at the end.
- Empty lines are ignored; spaces at the end of a line are removed.
- `ValueError` if a line has an odd number of spaces, a tab before its title, or is more than one level
  deeper than the line before, also if the first line is not at the left. `format` raises
  `ValueError` for a title that is empty, has a line break, or begins or ends with a space.
