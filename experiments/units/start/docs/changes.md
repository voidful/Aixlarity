# changes

Differences between two lists of lines.

- `diff(old, new) -> list` returns pairs of a sign and a line: `" "` stays, `"-"` goes,
  `"+"` comes. There are as few `-` and `+` as possible. Between two lines that stay, all
  `-` come before all `+`.
- `apply(old, changes) -> list` returns the new lines. `ValueError` if `changes` do not
  fit `old`: a line that should stay or go is another one, or lines are left over.
- `undo(changes) -> list` returns the changes that lead back from new to old. They keep
  the rule about the order of `-` and `+`.
- Lists of 400 lines must take less than two seconds.
