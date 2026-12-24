"""From entries to neat text."""

from ledger.money import format_amount


def write(ledger):
    entries = []
    for entry in ledger.entries:
        names = [posting.account for posting in entry.postings]
        amounts = [format_amount(posting.amount) for posting in entry.postings]
        wide, long = max(map(len, names)), max(map(len, amounts))
        lines = [f"{entry.date} {entry.text}"]
        lines += [f"  {name:<{wide}}  {amount:>{long}}" for name, amount in zip(names, amounts)]
        entries.append("\n".join(lines) + "\n")
    return "\n".join(entries)
