"""Texts with gaps; see docs/templates.md."""

import re

PIECES = re.compile(r"(\{\{.*?\}\}|\{%.*?%\})", re.DOTALL)
FILTERS = {"upper": str.upper, "lower": str.lower, "trim": str.strip}


def _parse(pieces, inside):
    """Nodes up to the end of the block, and what ended it."""
    nodes = []
    while pieces:
        piece = pieces.pop(0)
        if piece.startswith("{{") and piece.endswith("}}"):
            name, *filters = [part.strip() for part in piece[2:-2].split("|")]
            for one in filters:
                if one not in FILTERS:
                    raise ValueError(f"unknown filter {one!r}")
            nodes.append(("value", name, filters))
        elif piece.startswith("{%") and piece.endswith("%}"):
            words = piece[2:-2].split()
            if words == ["end"] and inside:
                return nodes, "end"
            if words == ["else"] and inside == "if":
                return nodes, "else"
            if len(words) == 2 and words[0] == "if":
                first, ended = _parse(pieces, "if")
                second = _parse(pieces, "else")[0] if ended == "else" else []
                nodes.append(("if", words[1], first, second))
            elif len(words) == 4 and words[0] == "for" and words[2] == "in":
                nodes.append(("for", words[1], words[3], _parse(pieces, "for")[0]))
            else:
                raise ValueError(f"{piece} does not belong here")
        else:
            nodes.append(("text", piece))
    if inside:
        raise ValueError("an 'end' is missing")
    return nodes, None


def _look_up(name, values):
    for part in name.split("."):
        if not isinstance(values, dict) or part not in values:
            raise KeyError(name)
        values = values[part]
    return values


def _render(nodes, values):
    text = ""
    for node in nodes:
        if node[0] == "text":
            text += node[1]
        elif node[0] == "value":
            value = str(_look_up(node[1], values))
            for one in node[2]:
                value = FILTERS[one](value)
            text += value
        elif node[0] == "if":
            try:
                chosen = _look_up(node[1], values)
            except KeyError:
                chosen = False
            text += _render(node[2] if chosen else node[3], values)
        else:
            for item in _look_up(node[2], values):
                text += _render(node[3], {**values, node[1]: item})
    return text


def render(template, values):
    nodes, _ = _parse(PIECES.split(template), None)
    return _render(nodes, values)
