from judge.program import TRAVEL, Program


class Check(Program):
    def test_rates_that_are_missing_or_not_needed(self):
        text = "currency EUR\nrate 2026-01-01 GBP 1.1\nrate 2026-01-01 CHF 1\nrate 2026-01-01 JPY 0.01\n2026-01-02 A\n  a  1 USD\n  b\n2026-01-01 B\n  a  1 JPY\n  b\n2026-01-03 C\n  a  1 AUD\n  c\n"
        found = (
            "line 8: 2026-01-01 comes after 2026-01-02\naccount c is used only once\n"
            "currency AUD has no rate\nrate for CHF is never used\nrate for GBP is never used\ncurrency USD has no rate\n"
        )
        self.assertEqual(self.run_on(text, "check"), (1, found, ""))

    def test_nothing_found(self):
        text = "currency EUR\nrate 2026-01-01 USD 1\n2026-01-02 A\n  a  1 USD\n  b\n2026-01-03 B\n  a  1\n  b\n"
        self.assertEqual(self.run_on(text, "check"), (0, "", ""))
