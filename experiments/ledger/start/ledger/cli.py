"""Commands and options."""

import argparse
import sys
from pathlib import Path

from ledger import export, reports
from ledger.checks import check
from ledger.model import LedgerError
from ledger.reader import parse_date, read
from ledger.writer import write


def _parser():
    parser = argparse.ArgumentParser(prog="ledger")
    commands = parser.add_subparsers(dest="command", required=True)

    def command(name):
        new = commands.add_parser(name)
        new.add_argument("file", type=Path)
        return new

    command("balance").add_argument("--until", type=parse_date)
    command("register").add_argument("account")
    command("monthly")
    command("export").add_argument("--as", dest="kind", choices=["csv", "json"], required=True)
    command("format")
    command("check")
    return parser


def _run(options, ledger):
    if options.command == "balance":
        return reports.balance(ledger.until(options.until) if options.until else ledger)
    if options.command == "register":
        return reports.register(ledger, options.account)
    if options.command == "monthly":
        return reports.monthly(ledger)
    if options.command == "export":
        return export.to_csv(ledger) if options.kind == "csv" else export.to_json(ledger)
    return write(ledger)


def main(arguments=None):
    options = _parser().parse_args(arguments)
    try:
        ledger = read(options.file.read_text(encoding="utf-8"))
        if options.command == "check":
            found = check(ledger)
            print("".join(line + "\n" for line in found), end="")
            return 1 if found else 0
        print(_run(options, ledger), end="")
    except (LedgerError, OSError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0
