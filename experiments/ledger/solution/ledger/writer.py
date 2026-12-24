"""From entries to neat text."""

from ledger.money import format_amount


def _rate(value):
    """A rate has six digits after the point at most."""
    whole, rest = divmod(int(value * 10**6), 10**6)
    return f"{whole}.{rest:06}".rstrip("0").rstrip(".")


def _head(currencies):
    if not currencies.main:
        return []
    lines = [f"currency {currencies.main}"]
    lines += [f"decimals {code} {n}" for code, n in sorted(currencies.decimals.items())]
    rates = sorted(currencies.rates.items())
    lines += [f"rate {day} {code} {_rate(value)}" for (day, code), value in rates]
    return ["\n".join(lines) + "\n"]


def write(ledger):
    currencies, blocks = ledger.currencies, _head(ledger.currencies)
    for entry in ledger.entries:
        names = [posting.account for posting in entry.postings]
        amounts = [format_amount(p.amount, currencies.digits(p.currency)) for p in entry.postings]
        codes = ["" if p.currency == currencies.main else f" {p.currency}" for p in entry.postings]
        wide, long = max(map(len, names)), max(map(len, amounts))
        lines = [f"{entry.date} {entry.text}"]
        for name, amount, code in zip(names, amounts, codes):
            lines.append(f"  {name:<{wide}}  {amount:>{long}}{code}")
        blocks.append("\n".join(lines) + "\n")
    return "\n".join(blocks)
