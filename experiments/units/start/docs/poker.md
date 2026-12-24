# poker

Hands of five cards such as `"TH JH QH KH AH"`: rank `2`–`9`, `T`, `J`, `Q`, `K`, `A` and suit `C`, `D`,
`H`, `S`.

- `name(hand) -> str`: `"straight flush"`, `"four of a kind"`, `"full house"`, `"flush"`, `"straight"`,
  `"three of a kind"`, `"two pairs"`, `"pair"` or `"high card"`, the best that fits, from
  strong to weak.
- `best(hands) -> list` returns the winning hands in the order given; several if they are equal.
- Equal kinds are compared by the ranks of their groups, larger groups first and higher ranks first,
  then by the other cards from high to low. Suits never decide.
- An ace also counts as 1 in `A 2 3 4 5`, which is the lowest straight.
- `ValueError` for a card that does not exist, a card twice in a hand, not exactly five cards,
  or no hands.
