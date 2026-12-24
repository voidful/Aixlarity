"""Commands and options."""

import argparse
import sys
from pathlib import Path

from ledger import export, reports
from ledger.checks import check
from ledger.model import LedgerError, NoRate
from ledger.reader import parse_code, parse_date, read
from ledger.writer import write


def _parser():
    parser = argparse.ArgumentParser(prog="ledger")
    commands = parser.add_subparsers(dest="command", required=True)

    def command(name):
        new = commands.add_parser(name)
        new.add_argument("file", type=Path)
        return new

    balance, register, monthly = map(command, ("balance", "register", "monthly"))
    balance.add_argument("--until", type=parse_date)
    register.add_argument("account")
    for one in (balance, register, monthly):
        one.add_argument("--in", dest="wanted", type=parse_code)
    command("export").add_argument("--as", dest="kind", choices=["csv", "json"], required=True)
    command("format")
    command("check")
    return parser


def _run(options, ledger):
    wanted = getattr(options, "wanted", None)
    if wanted and not ledger.currencies.main:
        raise LedgerError(None, "the file has no main currency")
    if wanted and not ledger.currencies.knows(wanted):
        raise LedgerError(None, f"no rate for {wanted}")
    if options.command == "balance":
        chosen = ledger.until(options.until) if options.until else ledger
        return reports.balance(chosen, wanted, options.until)
    if options.command == "register":
        return reports.register(ledger, options.account, wanted)
    if options.command == "monthly":
        return reports.monthly(ledger, wanted)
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
    except (LedgerError, NoRate, OSError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0
