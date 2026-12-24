# casing

Names in the styles of different languages: `words`, `snake`, `kebab`, `camel`, `pascal`, each
`(text) -> list` or `-> str`.

- `words(text)` splits a name into words in lower case. A word ends at every character that
  is no letter or digit, before a capital letter that follows a small letter or a digit, and
  before the last of several capital letters if a small letter follows it.
  `words("parseHTTPResponse2Text")` is `["parse", "http", "response2", "text"]`.
- `snake` joins the words with `_`, `kebab` with `-`. `pascal` joins them with a capital letter
  first in each, `camel` the same without a capital letter in the first word.
- A text without words gives `[]` or `""`.
