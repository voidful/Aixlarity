# colors

- `parse(text) -> tuple` reads `"#1e90ff"`, `"#fff"` (each digit stands for two equal ones) or
  `"rgb(30, 144, 255)"` as three numbers from 0 to 255. Case and spaces around or inside the
  brackets do not matter. `ValueError` for everything else.
- `format(color) -> str` writes `"#1e90ff"`, in small letters. `ValueError` for a number
  outside of 0 to 255.
- `contrast(a, b) -> float` is the ratio of the Web Content Accessibility Guidelines between two
  such tuples: `(L1 + 0.05) / (L2 + 0.05)`, L1 being the lighter one. L is
  `0.2126 R + 0.7152 G + 0.0722 B`, where each channel `c / 255` becomes itself divided by 12.92
  if it is at most 0.04045, and `((x + 0.055) / 1.055) ** 2.4` otherwise.
- `readable(background) -> tuple` returns black or white, whichever has more contrast; black
  if both have the same.
