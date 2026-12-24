# templates

`render(template, values) -> str` fills in a text. `values` is a dictionary.

- `{{ name }}` is replaced by the value as text. `{{ user.name }}` looks into nested
  dictionaries. Spaces inside the brackets do not matter.
- `{{ name | upper }}`, `lower` and `trim` change the text; several are applied from left
  to right.
- `{% if name %}…{% else %}…{% end %}`: the first part if the value is true for Python,
  otherwise the second. `else` may be missing. A name that does not exist is false here.
- `{% for item in list %}…{% end %}` repeats its content. Within it, `item` is the current
  value and hides an outer value of the same name; afterwards that one is back.
- Blocks can be nested. All other text stays as it is, also line breaks.
- `KeyError` if a name in `{{ }}` or after `in` does not exist.
- `ValueError` for an unknown filter or word, an `end` or `else` too many, a missing `end`.
