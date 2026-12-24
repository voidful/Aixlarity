# pages

Page numbers as in a print dialog.

- `parse(text, last) -> list` reads `"1-3, 7, 10-"` as sorted page numbers, each once.
  `10-` means up to `last`, `-3` means from 1. Spaces do not matter.
- `format(pages) -> str` writes them as short as possible: `[1, 2, 3, 7, 8]` becomes
  `"1-3,7,8"`. Only three or more in a row become a range. The input may be unsorted and
  have doubles. No pages give `""`.
- `parse` raises `ValueError` for anything else: an empty text, an empty part, `-` alone,
  a page below 1 or above `last`, a range that runs backwards.
