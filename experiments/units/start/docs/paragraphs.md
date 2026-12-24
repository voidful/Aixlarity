# paragraphs

`fill(text, width) -> list` breaks a text into lines, `justify(text, width) -> list` also
stretches them.

- Words are what stands between white space. A line takes as many words as fit, with one
  space between them.
- A word that is longer than `width` gets a line of its own and is not broken.
- `justify` stretches every line but the last to exactly `width` by making the spaces
  between words wider. They differ by one at most, and wider ones come first (left).
- A line with a single word stays as it is.
- No line ends with a space. A text without words gives `[]`.
- `ValueError` if `width` is less than 1.
