"""All lines for other programs."""

import csv
import io
import json

from ledger.money import format_amount


def _rows(ledger):
    for entry in ledger.entries:
        for posting in entry.postings:
            yield {
                "date": str(entry.date),
                "text": entry.text,
                "account": posting.account,
                "amount": format_amount(posting.amount),
            }


def to_csv(ledger):
    file = io.StringIO()
    writer = csv.DictWriter(file, ["date", "text", "account", "amount"], lineterminator="\n")
    writer.writeheader()
    writer.writerows(_rows(ledger))
    return file.getvalue()


def to_json(ledger):
    return json.dumps(list(_rows(ledger)), ensure_ascii=False, indent=2) + "\n"
