# ranking

Places for a list of results.

- `rank(scores, how="standard") -> dict`: `scores` maps names to numbers, more is better.
  - `"standard"`: 1, 2, 2, 4. Equal scores share the best place, and the places after it are
    left out.
  - `"dense"`: 1, 2, 2, 3.
  - `"ordinal"`: 1, 2, 3, 4; equal scores by name.
- The names in the result are in the order of their places, equal ones by name.
- `medals(scores) -> dict`: names to `"gold"`, `"silver"`, `"bronze"` for the standard places 1 to 3,
  in the same order.
- `ValueError` for another `how`.
