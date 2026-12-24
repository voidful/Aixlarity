# globs

`matches(pattern, path) -> bool` says whether the whole path fits the pattern.

- `*` stands for any number of characters except `/`, also none.
- `?` stands for one character except `/`.
- `[abc]`, `[a-z]` and `[!abc]` stand for one character that is, or is not, in the set.
  None of them ever stands for `/`. A `[` without a `]` after it stands for itself.
- `**` as a whole part between `/` stands for any number of parts, also none:
  `src/**/x.py` fits `src/x.py` and `src/a/b/x.py`. `**` alone fits every path.
  Within a part, as in `a**b`, it means the same as `*`.
- Upper and lower case differ. All other characters stand for themselves, also `.`.
