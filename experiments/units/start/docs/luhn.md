# luhn

Numbers with a check digit, such as those on cards.

- `check_digit(text) -> int` returns the digit that belongs after the digits in `text`.
- `is_valid(text) -> bool` says whether the last digit is the right one for those before it.
- Counted from the right, beginning beside the check digit, every second digit is doubled,
  the first one included; if that gives more than 9, subtract 9. The sum with the check digit
  is a multiple of 10.
- Spaces and `-` between digits are ignored. `ValueError` for any other character, for
  `check_digit` without a digit, and for `is_valid` with fewer than two.

`check_digit("7992739871")` is 3.
