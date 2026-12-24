"""Expressions about facts; see docs/rules.md."""

import operator
import re

TOKEN = re.compile(r'\s*(?:(-?[0-9]+)(?![0-9A-Za-z_])|"([^"]*)"|([^\W\d]\w*)|(<=|>=|!=|[=<>()]))')
COMPARE = {
    "=": operator.eq, "!=": operator.ne, "<": operator.lt,
    "<=": operator.le, ">": operator.gt, ">=": operator.ge,
}


def _tokens(text):
    at, tokens, text = 0, [], text.rstrip()
    while at < len(text):
        found = TOKEN.match(text, at)
        if not found:
            raise ValueError(f"cannot read {text[at:]!r}")
        number, quoted, name, sign = found.groups()
        if number is not None:
            tokens.append(("value", int(number)))
        elif quoted is not None:
            tokens.append(("value", quoted))
        elif name in ("true", "false"):
            tokens.append(("value", name == "true"))
        elif name in ("and", "or", "not"):
            tokens.append(("sign", name))
        elif name is not None:
            tokens.append(("name", name))
        else:
            tokens.append(("sign", sign))
        at = found.end()
    return tokens


class _Reader:
    """Turns tokens into functions of the facts, so that nothing is looked up yet."""

    def __init__(self, tokens):
        self.tokens = tokens

    def takes(self, *signs):
        if self.tokens and self.tokens[0][0] == "sign" and self.tokens[0][1] in signs:
            return self.tokens.pop(0)[1]
        return None

    def either(self):
        left = self.both()
        while self.takes("or"):
            left = (lambda a, b: lambda facts: a(facts) or b(facts))(left, self.both())
        return left

    def both(self):
        left = self.negated()
        while self.takes("and"):
            left = (lambda a, b: lambda facts: a(facts) and b(facts))(left, self.negated())
        return left

    def negated(self):
        if self.takes("not"):
            inner = self.negated()
            return lambda facts: not inner(facts)
        if self.takes("("):
            inner = self.either()
            if not self.takes(")"):
                raise ValueError("a bracket is not closed")
            return inner
        left = self.value()
        sign = self.takes(*COMPARE)
        if not sign:
            return left
        right = self.value()
        return lambda facts: COMPARE[sign](left(facts), right(facts))

    def value(self):
        if not self.tokens or self.tokens[0][0] == "sign":
            raise ValueError("a value is missing")
        kind, value = self.tokens.pop(0)
        return (lambda facts: facts[value]) if kind == "name" else (lambda facts: value)


def check(expression, facts):
    reader = _Reader(_tokens(expression))
    result = reader.either()
    if reader.tokens:
        raise ValueError(f"{reader.tokens[0][1]!r} does not belong here")
    return bool(result(facts))
