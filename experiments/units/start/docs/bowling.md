# bowling

`score(throws) -> int` counts a game of bowling with ten pins; `throws` lists the pins of
each throw.

- Ten frames of up to two throws. All ten pins with the first throw is a strike, and the frame
  ends; with two throws it is a spare.
- A strike counts 10 and the next two throws, a spare 10 and the next one, other frames their pins.
- After a strike in the tenth frame there are two more throws, after a spare one. If the first of
  the two is no strike, both together have at most ten pins.
- `ValueError` if a throw is not between 0 and 10, a frame has more than ten pins, the game is
  not complete, or there are throws too many.
