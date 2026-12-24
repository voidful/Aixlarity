"""Amounts as text and as whole numbers of the smallest unit. Nothing here ever becomes a float."""

import re


def parse_amount(text, digits=2):
    """Cents of an amount such as `-12.50` or `7`."""
    found = re.fullmatch(r"(-?)([0-9]+)(?:\.([0-9]+))?", text)
    if not found or len(found.group(3) or "") > digits:
        raise ValueError(f"{text!r} is no amount")
    sign, whole, cents = found.groups()
    amount = int(whole + (cents or "").ljust(digits, "0"))
    return -amount if sign else amount


def format_amount(amount, digits=2):
    whole, cents = divmod(abs(amount), 10**digits)
    return f"{'-' if amount < 0 else ''}{whole}" + (f".{cents:0{digits}}" if digits else "")


def rounded(value):
    """The nearest whole number; half goes away from zero."""
    whole = (2 * abs(value.numerator) + value.denominator) // (2 * value.denominator)
    return -whole if value < 0 else whole
