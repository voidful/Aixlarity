from judge.program import TRAVEL, Program


class Reading(Program):
    def test_amounts_in_all_kinds(self):
        text = "currency TWD\ndecimals TWD 0\ndecimals BTC 4\n2026-01-01 A\n  a  5\n  b\n2026-01-01 B\n  a  0.5 BTC\n  b\n2026-01-01 C\n  a 1.5 USD\n  b\n"
        self.prints(text, "balance", "a   0.5000 BTC\na        5 TWD\na     1.50 USD\nb  -0.5000 BTC\nb       -5 TWD\nb    -1.50 USD\n")

    def test_rates_may_stand_below(self):
        text = "currency EUR\n2026-01-02 A\n  a  1 USD\n  b\n\nrate 2026-01-03 USD 3\nrate 2026-01-01 USD 2\n"
        self.prints(text, "monthly --in EUR", "2026-01  a   2.00 EUR\n2026-01  b  -2.00 EUR\n")

    def test_mistakes_in_lines_about_currencies(self):
        for lines, line in [
            ("currency eur", 1), ("currency EURO", 1), ("currency", 1), ("currency EUR\ncurrency EUR", 2),
            ("decimals JPY 0", 1), ("currency EUR\ndecimals JPY 5", 2), ("currency EUR\ndecimals JPY x", 2),
            ("rate 2026-01-01 USD 2", 1), ("currency EUR\nrate 2026-01-01 USD 0", 2),
            ("currency EUR\nrate 2026-01-01 USD -1", 2), ("currency EUR\nrate 2026-01-01 USD 0.1234567", 2),
            ("currency EUR\nrate 2026-02-30 USD 1", 2), ("currency EUR\nrate 2026-01-01 EUR 1", 2),
            ("currency EUR\nrate 2026-01-01 USD 1\nrate 2026-01-01 USD 1.1", 3), ("currency EUR\nrate 2026-01-01 USD", 2),
        ]:
            self.refuses(lines + "\n", line)

    def test_lines_that_come_too_late(self):
        entry = "2026-01-01 A\n  a  1\n  b\n"
        self.refuses(entry + "currency EUR\n", 4)
        self.refuses("currency EUR\n" + entry + "decimals USD 3\n", 5)

    def test_mistakes_in_amounts(self):
        self.refuses("2026-01-01 A\n  a  1 USD\n  b\n", 2)
        head = "currency EUR\ndecimals JPY 0\n2026-01-01 A\n"
        for amount in ("1.5 JPY", "1.234", "1 usd", "1 USD x", "USD", "1.234 USD"):
            self.refuses(f"{head}  a  {amount}\n  b\n", 4)
