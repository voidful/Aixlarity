"""Files with settings; see docs/settings.md."""

SIGNS = {'"': '"', "\\": "\\", "n": "\n"}


def _quoted(value):
    result, at = "", 1
    while at < len(value):
        c = value[at]
        if c == '"':
            if value[at + 1:]:
                raise ValueError("more after the quote")
            return result
        if c == "\\":
            at += 1
            c = SIGNS.get(value[at:at + 1])
            if c is None:
                raise ValueError("an unknown \\")
        result += c
        at += 1
    raise ValueError("a quote is not closed")


def _read(line, sections, state):
    text = line.strip()
    if not text or text[0] in "#;":
        return
    if line[0] in " \t":
        if not state["open"]:
            raise ValueError("nothing to continue")
        section, key = state["open"]
        section[key] = f"{section[key]} {text}".strip()
        return
    state["open"] = None
    if text.startswith("["):
        name = text[1:-1].strip()
        if not text.endswith("]") or not name:
            raise ValueError("a section has no name")
        state["section"] = name
        sections.setdefault(name, {})
        return
    key, sign, value = (part.strip() for part in text.partition("="))
    if not sign or not key:
        raise ValueError("a setting is 'key = value'")
    section = sections.setdefault(state["section"], {})
    if key in section:
        raise ValueError(f"{key!r} is there already")
    if value.startswith('"'):
        section[key] = _quoted(value)
    else:
        section[key] = value
        state["open"] = section, key


def parse(text):
    sections, state = {}, {"section": "", "open": None}
    for number, line in enumerate(text.split("\n"), start=1):
        try:
            _read(line, sections, state)
        except ValueError as error:
            raise ValueError(f"line {number}: {error}") from None
    return sections
