# slugs

`slug(text) -> str` turns a title into a part of a web address.

- Letters become lower case. Everything that is not a letter or a digit becomes `-`.
- Several `-` in a row become one, and none is left at the beginning or the end.
- `ValueError` if nothing is left.

`slug("Hello, World!")` is `"hello-world"`.
