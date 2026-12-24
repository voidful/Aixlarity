# fixtures

Who plays whom: `fixtures(teams) -> list` of rounds, each a list of pairs `(home, away)`.

- Everybody plays everybody else exactly once, and nobody twice in one round.
- There are as few rounds as possible: one fewer than teams, or as many as teams if their number is
  odd; then one team pauses in each round and stands in no pair.
- Nobody plays at home more than one time more or less often than away.
- The same teams always give the same rounds.
- `twice(teams) -> list` has the same rounds, and then all of them again with home and
  away exchanged.
- `ValueError` for fewer than two teams or the same team twice.
