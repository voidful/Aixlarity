from judge.program import TRAVEL, Program


class AddingUpToZero(Program):
    def test_one_currency_needs_no_rate(self):
        self.prints("currency EUR\n2026-01-01 A\n  a  1 USD\n  b\n", "balance", "a   1.00 USD\nb  -1.00 USD\n")
        self.refuses("currency EUR\n2026-01-01 A\n  a  1 USD\n  b  -2 USD\n", 2)

    def test_several_currencies(self):
        head = "currency EUR\nrate 2026-01-01 USD 0.9\nrate 2026-01-05 USD 0.8\n"
        self.prints(head + "2026-01-04 A\n  a  10 USD\n  b  -9\n", "balance", "a  10.00 USD\nb  -9.00 EUR\n")
        self.prints(head + "2026-01-05 A\n  a  10 USD\n  b  -8\n", "balance", "a  10.00 USD\nb  -8.00 EUR\n")
        self.refuses(head + "2026-01-05 A\n  a  10 USD\n  b  -9\n", 4)

    def test_what_was_left_out_is_in_the_main_currency(self):
        head = "currency EUR\ndecimals JPY 0\nrate 2026-01-01 USD 0.9\nrate 2026-01-01 JPY 0.0055\n"
        self.prints(head + "2026-01-04 A\n  a  10 USD\n  b  1000 JPY\n  c\n", "balance", "a   10.00 USD\nb    1000 JPY\nc  -14.50 EUR\n")

    def test_each_value_is_rounded_away_from_zero(self):
        head = "currency EUR\nrate 2026-01-01 USD 0.5\nrate 2026-01-01 GBP 1\n"
        text = head + "2026-01-04 A\n  a  0.01 USD\n  b  0.01 USD\n  c  1 GBP\n  d\n"
        self.prints(text, "balance", "a   0.01 USD\nb   0.01 USD\nc   1.00 GBP\nd  -1.02 EUR\n")
        text = head + "2026-01-04 A\n  a  -0.01 USD\n  b  -1 GBP\n  c\n"
        self.prints(text, "balance", "a  -0.01 USD\nb  -1.00 GBP\nc   1.01 EUR\n")

    def test_a_rate_that_is_needed_and_missing(self):
        text = "currency EUR\nrate 2026-01-05 USD 0.9\n\n2026-01-04 A\n  a  10 USD\n  b  -9\n"
        self.refuses(text, 4)
        self.refuses("currency EUR\n2026-01-04 A\n  a  10 USD\n  b  -9 GBP\n  c\n", 2)
