"""Numbers with a check digit; see docs/luhn.md."""


def _digits(text):
    plain = text.replace(" ", "").replace("-", "")
    if any(c not in "0123456789" for c in plain):
        raise ValueError(f"{text!r} has more than digits")
    return [int(c) for c in plain]


def _digit_for(digits):
    total = 0
    for place, digit in enumerate(reversed(digits)):
        doubled = digit * 2 if place % 2 == 0 else digit
        total += doubled - 9 if doubled > 9 else doubled
    return -total % 10


def check_digit(text):
    digits = _digits(text)
    if not digits:
        raise ValueError("no digits")
    return _digit_for(digits)


def is_valid(text):
    digits = _digits(text)
    if len(digits) < 2:
        raise ValueError("too few digits")
    return _digit_for(digits[:-1]) == digits[-1]
