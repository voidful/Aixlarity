# cron

`next_after(expression, moment) -> datetime` finds the next time that fits a cron
expression, strictly after `moment` (a `datetime` without time zone), with 0 seconds.

- Five fields with spaces between them: minute (0–59), hour (0–23), day of the month
  (1–31), month (1–12), day of the week (0–7; 0 and 7 are Sunday).
- A field is `*`, a number, a range `1-5`, or a list of these with commas. After `*` or a
  range, `/n` takes every n-th value, beginning with the first: `*/15`, `10-20/5`.
- If neither the day of the month nor the day of the week begins with `*`, a day fits if
  one of the two fits. Otherwise both must fit.
- `ValueError` for everything else, such as a number out of range, a range that runs
  backwards, or `/0`, and if nothing fits within eight years (`0 0 30 2 *`).
