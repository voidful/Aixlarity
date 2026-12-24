# tables

`table(rows, align="") -> str` draws a table as text. The first row holds the headings.

- Two spaces between columns; a second line with `-` as long as each column is wide.
- `align` has one letter per column: `l` left, `r` right, `c` in the middle, where an odd
  space goes to the right. Columns without a letter are `l`. Headings are aligned like
  their column.
- Cells are turned into text with `str`. Rows that are too short get empty cells.
- A character that is wide in East Asian fonts (`unicodedata.east_asian_width` is `W` or
  `F`) counts as two.
- No line ends with a space, and there is no line break at the end.
- `ValueError` if there are no rows, a row is longer than the first one, or `align` has an
  unknown letter or more letters than there are columns.

`table([["Name", "Cents"], ["tea", 5]], "lr")` is

```
Name  Cents
----  -----
tea       5
```
