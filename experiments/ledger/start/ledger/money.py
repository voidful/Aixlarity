"""Amounts as text and as whole cents. Nothing here ever becomes a float."""

import re


def parse_amount(text):
    """Cents of an amount such as `-12.50` or `7`."""
    found = re.fullmatch(r"(-?)([0-9]+)(?:\.([0-9]{1,2}))?", text)
    if not found:
        raise ValueError(f"{text!r} is no amount")
    sign, whole, cents = found.groups()
    amount = int(whole) * 100 + int((cents or "").ljust(2, "0"))
    return -amount if sign else amount


def format_amount(amount):
    whole, cents = divmod(abs(amount), 100)
    return f"{'-' if amount < 0 else ''}{whole}.{cents:02}"
