"""Several small numbers in one; see docs/fields.md."""


def _check(widths):
    if any(width == 0 for width in widths):
        raise ValueError("a width is not 0")


def pack(values, widths):
    _check(widths)
    if len(values) != len(widths):
        raise ValueError("every value needs a width")
    number = 0
    for value, width in zip(values, widths):
        bits = abs(width)
        low, high = (0, 1 << bits) if width > 0 else (-(1 << (bits - 1)), 1 << (bits - 1))
        if not low <= value < high:
            raise ValueError(f"{value} does not fit {width} bits")
        number = number << bits | value & (1 << bits) - 1
    return number


def unpack(number, widths):
    _check(widths)
    if number < 0 or number >> sum(map(abs, widths)):
        raise ValueError(f"{number} does not fit the widths")
    values = []
    for width in reversed(widths):
        bits = abs(width)
        value = number & (1 << bits) - 1
        number >>= bits
        values.append(value - (1 << bits) if width < 0 and value >> (bits - 1) else value)
    return values[::-1]
