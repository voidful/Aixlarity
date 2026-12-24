# csvline

`split(line) -> list` and `join(fields) -> str` for one line of comma-separated values.

- A field in `"` may contain commas and line breaks, and `""` for one quote.
- Spaces belong to the field: `split("a, b")` is `["a", " b"]`. `split("")` is `[""]`.
- `split` raises `ValueError` if a quoted field is not closed, if anything but a comma
  follows a closing quote, or if a quote stands inside a field that does not begin with
  one.
- `join` puts a field in quotes only if it contains a comma, a quote or a line break
  (`\n` or `\r`), or begins or ends with a space.
- `split(join(fields))` is `fields` for every list with at least one field.
- `join` raises `ValueError` for an empty list.
