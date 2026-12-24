"""All lines for other programs."""

import csv
import io
import json

from ledger.model import NoRate
from ledger.money import format_amount


def _value(currencies, entry, posting):
    try:
        value = currencies.value(posting.amount, posting.currency, entry.date)
    except NoRate:
        return None
    return format_amount(value, currencies.digits(currencies.main))


def _rows(ledger):
    currencies = ledger.currencies
    for entry in ledger.entries:
        for posting in entry.postings:
            row = {
                "date": str(entry.date),
                "text": entry.text,
                "account": posting.account,
                "amount": format_amount(posting.amount, currencies.digits(posting.currency)),
            }
            if currencies.main:
                row["currency"] = posting.currency
                row["value"] = _value(currencies, entry, posting)
            yield row


def to_csv(ledger):
    file = io.StringIO()
    columns = ["date", "text", "account", "amount"]
    if ledger.currencies.main:
        columns += ["currency", "value"]
    writer = csv.DictWriter(file, columns, lineterminator="\n")
    writer.writeheader()
    writer.writerows(_rows(ledger))
    return file.getvalue()


def to_json(ledger):
    return json.dumps(list(_rows(ledger)), ensure_ascii=False, indent=2) + "\n"
