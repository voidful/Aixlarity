# sizes

Sizes of files.

- `parse(text) -> int` reads `"1.5 MiB"` as bytes. Units: `B`, `kB`, `MB`, `GB`, `TB` (steps
  of 1000) and `KiB`, `MiB`, `GiB`, `TiB` (steps of 1024). Upper and lower case do not matter,
  a space before the unit may be missing, and no unit means bytes. Digits after the point are
  allowed if the result is a whole number of bytes, otherwise `ValueError`.
- `format(size) -> str` uses steps of 1024 and the largest unit of which there is at least
  one. Bytes are written without a point (`"1023 B"`), everything else with one digit after
  the point, always rounded down: `format(1536)` is `"1.5 KiB"`, `format(2047)` is `"1.9 KiB"`.
  From 1024 TiB on the unit stays `TiB`.
- `ValueError` for negative sizes and for everything else that is no size.
