# settings

Files with settings: `parse(text) -> dict` returns a dictionary for each section.

- `[name]` begins a section, `key = value` is a setting in it. Settings before the first
  section belong to `""`, which exists only if there are any.
- Spaces around names, keys and values are removed. Lines that begin with `#` or `;` (after
  spaces) and empty lines are ignored; a `#` later in a line belongs to the value.
- A value in `"` keeps its spaces; inside, `\"`, `\\` and `\n` stand for a quote, a `\` and a
  line break.
- A line that begins with a space or tab continues the value of the setting before, joined with one
  space. After a value in `"` that is a mistake.
- A section that comes again goes on. A key that comes again in a section is a mistake.
- `ValueError` that begins with `line N: ` for every mistake: a line without `=`, an empty key
  or section name, a quote that is not closed or is followed by more, an unknown `\`,
  a line to continue nothing.
