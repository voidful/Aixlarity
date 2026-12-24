# isbn

Numbers of books.

- `is_valid(text) -> bool` for ten digits (the last may be `X` for 10) or thirteen. Spaces and
  `-` are ignored. Everything else is not valid.
- Ten digits: the sum of the digits times 10, 9, …, 1 is a multiple of 11. Thirteen digits:
  they begin with 978 or 979, and the sum of the digits times 1, 3, 1, 3, … is a multiple of 10.
- `to_13(text) -> str` turns either kind into thirteen digits without `-`: `978` before the
  first nine digits, and a new last one.
- `to_10(text) -> str` does the opposite. `ValueError` if the number begins with 979.
- Both raise `ValueError` if the number is not valid. A small `x` counts as `X`; results have `X`.

`to_13("0-306-40615-2")` is `"9780306406157"`.
