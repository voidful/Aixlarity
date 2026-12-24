from judge.program import TRAVEL, Program


NEAT = """\
currency EUR
decimals BTC 4
decimals JPY 0
rate 2026-01-01 JPY 0.0055
rate 2026-01-01 USD 0.9
rate 2026-01-02 BTC 2
rate 2026-01-02 USD 10

2026-01-05 Mixed
  a      10.00 USD
  bb      1000 JPY
  c:d  -105.50

2026-01-06 Plain
  a   0.5000 BTC
  b  -0.5000 BTC
"""


class Format(Program):
    def test_neat(self):
        text = """\
currency EUR
# said by the bank
decimals JPY 0
decimals BTC 4
rate 2026-01-02 USD 10.000
rate 2026-01-01 USD 0.90
2026-01-05   Mixed
 a 10 USD
 bb 1000 JPY
 c:d
rate 2026-01-01 JPY 0.005500
rate 2026-01-02 BTC 2.0
2026-01-06 Plain
 a 0.5 BTC
 b
"""
        self.prints(text, "format", NEAT)

    def test_neat_stays_neat(self):
        self.prints(NEAT, "format", NEAT)

    def test_nothing_but_a_currency(self):
        self.prints("currency EUR\n2026-01-01 A\n  a  1 EUR\n  b\n", "format", "currency EUR\n\n2026-01-01 A\n  a   1.00\n  b  -1.00\n")
