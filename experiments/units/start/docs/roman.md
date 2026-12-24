# roman

`to_roman(number) -> str` and `from_roman(text) -> int`, for 1 to 3999.

- `to_roman` raises `ValueError` for any other number.
- `from_roman` accepts lower case as well.
- `from_roman` raises `ValueError` for everything that `to_roman` would not write, such
  as `""`, `"IIII"`, `"IC"` or `"VX"`.

`to_roman(1994)` is `"MCMXCIV"`.
