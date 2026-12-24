# durations

`parse(text) -> int` reads a duration as seconds, `format(seconds) -> str` writes one.

- Units: `w`, `d`, `h`, `m`, `s`. Larger units come first, each at most once: `"1h30m"`.
- `parse` allows spaces between the parts and around them (`" 1h 30m "`), but not
  between a number and its unit. A `-` before the first part makes all of it negative.
- A number may be larger than the next unit: `parse("90m")` is 5400.
- `parse` raises `ValueError` for everything else: no unit, wrong order, the same unit
  twice, nothing at all.
- `format` uses the largest units first, leaves out those that are 0, and writes no
  spaces: `format(5400)` is `"1h30m"`, `format(0)` is `"0s"`, `format(-61)` is `"-1m1s"`.
