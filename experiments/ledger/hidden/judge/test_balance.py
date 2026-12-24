from judge.program import TRAVEL, Program


class Balance(Program):
    def test_by_account_and_code(self):
        self.prints(TRAVEL, "balance", (
            "bank         -100.00 USD\nbooks           5.25 USD\ncash          -12.35 EUR\ncash           -3000 JPY\n"
            "cash           94.75 USD\nfood           12.35 EUR\ntravel:taxi     3000 JPY\n"
        ))

    def test_until_a_day(self):
        self.prints(TRAVEL, "balance --until 2026-01-05", "cash         -3000 JPY\ntravel:taxi   3000 JPY\n")

    def test_in_the_main_currency(self):
        self.prints(TRAVEL, "balance --in EUR", (
            "bank         -50.00 EUR\nbooks          2.63 EUR\ncash          18.53 EUR\nfood          12.35 EUR\n"
            "travel:taxi   16.50 EUR\n"
        ))

    def test_the_rate_of_the_day(self):
        self.prints(TRAVEL, "balance --until 2026-01-31 --in EUR", "bank         -90.00 EUR\ncash          73.50 EUR\ntravel:taxi   16.50 EUR\n")

    def test_in_another_currency(self):
        self.prints(TRAVEL, "balance --until 2026-01-31 --in JPY", "bank         -16364 JPY\ncash          13364 JPY\ntravel:taxi    3000 JPY\n")

    def test_what_cannot_be_shown(self):
        self.refuses(TRAVEL, None, "balance --in GBP")
        self.refuses("2026-01-01 A\n  a  1\n  b\n", None, "balance --in EUR")
        early = "currency EUR\nrate 2026-01-05 USD 0.9\n2026-01-04 A\n  a  10 USD\n  b\n"
        self.refuses(early, None, "balance --in EUR")
