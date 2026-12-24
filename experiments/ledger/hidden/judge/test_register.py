from judge.program import TRAVEL, Program


class Register(Program):
    def test_each_currency_has_its_own_sum(self):
        self.prints(TRAVEL, "register cash", (
            "2026-01-05  Taxi in Tokyo           -3000 JPY   -3000 JPY\n"
            "2026-01-08  Dollars from the bank  100.00 USD  100.00 USD\n"
            "2026-02-03  Lunch                  -12.35 EUR  -12.35 EUR\n"
            "2026-02-10  Book                    -5.25 USD   94.75 USD\n"
        ))

    def test_in_one_currency_with_the_rate_of_each_day(self):
        self.prints(TRAVEL, "register cash --in EUR", (
            "2026-01-05  Taxi in Tokyo          -16.50 EUR  -16.50 EUR\n"
            "2026-01-08  Dollars from the bank   90.00 EUR   73.50 EUR\n"
            "2026-02-03  Lunch                  -12.35 EUR   61.15 EUR\n"
            "2026-02-10  Book                    -2.63 EUR   58.52 EUR\n"
        ))

    def test_parts_of_an_account(self):
        self.prints(TRAVEL, "register travel --in USD", "2026-01-05  Taxi in Tokyo  18.33 USD  18.33 USD\n")

    def test_a_missing_rate_names_the_entry(self):
        text = "currency EUR\nrate 2026-01-05 USD 0.9\n\n2026-01-04 A\n  a  10 USD\n  b\n"
        self.refuses(text, 4, "register a --in EUR")
        self.refuses(text, None, "register a --in CHF")
