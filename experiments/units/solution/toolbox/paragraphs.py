"""Texts in lines; see docs/paragraphs.md."""


def _lines(text, width):
    if width < 1:
        raise ValueError("a line needs a width")
    lines = []
    for word in text.split():
        if lines and len(" ".join(lines[-1])) + 1 + len(word) <= width:
            lines[-1].append(word)
        else:
            lines.append([word])
    return lines


def fill(text, width):
    return [" ".join(words) for words in _lines(text, width)]


def _stretched(words, width):
    gaps = len(words) - 1
    if gaps == 0:
        return words[0]
    spaces = width - sum(map(len, words))
    each, more = divmod(spaces, gaps)
    line = words[0]
    for index, word in enumerate(words[1:]):
        line += " " * (each + (index < more)) + word
    return line


def justify(text, width):
    lines = _lines(text, width)
    stretched = [_stretched(words, width) for words in lines[:-1]]
    return stretched + [" ".join(words) for words in lines[-1:]]
