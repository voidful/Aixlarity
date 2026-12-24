# ordering

`order(needs) -> list` puts names in an order in which each comes after everything that
it needs. `needs` maps a name to a list of the names that it needs.

- If several names could come next, the first in the alphabet does.
- A name that is only needed by others belongs to the result as well.
- A name that is listed twice among the needs counts once.
- If names need each other in a circle, raise `Circle`, a kind of `ValueError`. Its
  attribute `names` lists the names on one such circle: each needs the next one, the last
  needs the first, and it begins with the first in the alphabet. A name that needs itself
  is a circle of one.
- Names may need each other in chains that are thousands of names long.
