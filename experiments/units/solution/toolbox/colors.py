"""Colors as text and numbers; see docs/colors.md."""

import re

BLACK, WHITE = (0, 0, 0), (255, 255, 255)


def parse(text):
    plain = text.strip().lower()
    if re.fullmatch(r"#[0-9a-f]{3}", plain):
        plain = "#" + "".join(2 * c for c in plain[1:])
    if re.fullmatch(r"#[0-9a-f]{6}", plain):
        return tuple(int(plain[i:i + 2], 16) for i in (1, 3, 5))
    found = re.fullmatch(r"rgb\s*\(\s*([0-9]+)\s*,\s*([0-9]+)\s*,\s*([0-9]+)\s*\)", plain)
    if not found or any(int(part) > 255 for part in found.groups()):
        raise ValueError(f"{text!r} is no color")
    return tuple(int(part) for part in found.groups())


def format(color):
    if len(color) != 3 or any(not 0 <= part <= 255 for part in color):
        raise ValueError(f"{color} is no color")
    return "#" + "".join(f"{part:02x}" for part in color)


def _light(color):
    shares = [part / 255 for part in color]
    r, g, b = (x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in shares)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    dark, light = sorted((_light(a), _light(b)))
    return (light + 0.05) / (dark + 0.05)


def readable(background):
    return WHITE if contrast(background, WHITE) > contrast(background, BLACK) else BLACK
