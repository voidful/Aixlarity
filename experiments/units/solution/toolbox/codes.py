"""Numbers as short codes; see docs/codes.md."""

DIGITS = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"
CHECKS = DIGITS + "*~$=U"


def encode(number):
    if number < 0:
        raise ValueError("negative numbers have no code")
    text, rest = "", number
    while rest or not text:
        text = DIGITS[rest % 32] + text
        rest //= 32
    return text + CHECKS[number % 37]


def decode(text):
    plain = text.upper().replace("-", "")
    plain = plain.replace("O", "0").replace("I", "1").replace("L", "1")
    digits, check = plain[:-1], plain[-1:]
    if not digits or any(c not in DIGITS for c in digits) or check not in CHECKS:
        raise ValueError(f"{text!r} is no code")
    number = 0
    for digit in digits:
        number = number * 32 + DIGITS.index(digit)
    if CHECKS[number % 37] != check:
        raise ValueError(f"the check character of {text!r} does not fit")
    return number
