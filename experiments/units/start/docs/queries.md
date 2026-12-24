# queries

The part of a web address after the `?`.

- `parse(text) -> list` returns pairs of name and value in their order. `&` stands between
  pairs. The first `=` ends the name; without one the value is `""`. Empty parts are ignored.
- `+` stands for a space and `%C3%A9` for bytes in UTF-8. `ValueError` for a `%` without two hexadecimal
  digits after it and for bytes that are no UTF-8.
- `format(pairs) -> str` writes them. Letters, digits (both ASCII), `-`, `_`, `.` and `~` stay,
  a space becomes `+`, all other bytes become `%` with two capital hexadecimal digits. There is
  always a `=`.
- `with_value(text, name, value) -> str` replaces the first pair of that name, removes its
  others, and adds one at the end if there was none. With `None` as value all are removed.
