# spelling

Words that are nearly right.

- `distance(a, b) -> int`: how many times one has to insert, remove or replace a character, or exchange two
  that stand side by side, to turn one text into the other. A part of the text that was exchanged is
  not changed again (`distance("ca", "abc")` is 3).
- `closest(word, known, most=2) -> list`: the known words with the smallest distance, if it is not more than
  `most`; in the order of `known`, each once. Upper and lower case do not matter for the distance, but
  if some of these words are equal to `word` with case, only they are returned.
- `ValueError` if `most` is negative.
- 5,000 known words of up to 12 letters must take less than three seconds.
