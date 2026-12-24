# mazes

`shortest(maze) -> str or None` finds the way from `S` to `E` in a text with `#` for walls and spaces or
`.` for free places.

- The result is a text of `U`, `D`, `L`, `R` with as few steps as possible, or `None` if there is no way.
- Of several shortest ways, it is the first in the alphabet.
- Lines may differ in length; what is missing is wall, and so is everything outside.
- A digit `1` to `9` is a door that opens for whoever has stood on its key, the letter `a` to `i` (`a`
  opens `1`, `b` opens `2`, and so on). Keys are kept and open every door with that digit.
- `ValueError` if there is not exactly one `S` and one `E`, and for any other character.
