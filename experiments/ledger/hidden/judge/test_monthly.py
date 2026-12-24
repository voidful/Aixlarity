from judge.program import TRAVEL, Program


class Monthly(Program):
    def test_by_month_account_and_code(self):
        self.prints(TRAVEL, "monthly", (
            "2026-01  bank    -100.00 USD\n2026-01  cash      -3000 JPY\n2026-01  cash     100.00 USD\n"
            "2026-01  travel     3000 JPY\n2026-02  books      5.25 USD\n2026-02  cash     -12.35 EUR\n"
            "2026-02  cash      -5.25 USD\n2026-02  food      12.35 EUR\n"
        ))

    def test_in_one_currency(self):
        self.prints(TRAVEL, "monthly --in EUR", (
            "2026-01  bank    -90.00 EUR\n2026-01  cash     73.50 EUR\n2026-01  travel   16.50 EUR\n"
            "2026-02  books     2.63 EUR\n2026-02  cash    -14.98 EUR\n2026-02  food     12.35 EUR\n"
        ))

    def test_what_cannot_be_shown(self):
        self.refuses("2026-01-01 A\n  a  1\n  b\n", None, "monthly --in EUR")
        text = "currency EUR\nrate 2026-01-05 USD 0.9\n\n2026-01-04 A\n  a  10 USD\n  b\n"
        self.refuses(text, 4, "monthly --in EUR")
