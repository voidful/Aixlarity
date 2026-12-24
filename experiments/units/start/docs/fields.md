# fields

Several small numbers in one: `pack(values, widths) -> int` and `unpack(number, widths) -> list`.

- `widths` says how many bits each value has, the first in the highest bits:
  `pack([1, 2], [4, 4])` is `0x12`.
- A width below 0 stands for a number with a sign (two's complement) in as many bits:
  `pack([-1], [-4])` is 15, and `unpack(15, [-4])` is `[-1]`.
- `ValueError` if a value does not fit its width, if there are not as many values as widths, if
  a width is 0, or if `number` is negative or has more bits than all widths together.
