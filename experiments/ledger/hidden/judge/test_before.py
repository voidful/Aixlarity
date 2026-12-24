from judge.program import TRAVEL, Program


HOME = "# Home\n2026-01-05 Lunch\n  food:lunch    12.50\n  cash         -12.50\n\n2026-02-01 Cash\n  cash  100\n  bank\n"


class AsBefore(Program):
    """Files that say nothing about currencies."""

    def test_every_command(self):
        for command, expected in [
            ("balance", "bank        -100.00\ncash          87.50\nfood:lunch    12.50\n"),
            ("balance --until 2026-01-31", "cash        -12.50\nfood:lunch   12.50\n"),
            ("register cash", "2026-01-05  Lunch  -12.50  -12.50\n2026-02-01  Cash   100.00   87.50\n"),
            ("monthly", "2026-01  cash   -12.50\n2026-01  food    12.50\n2026-02  bank  -100.00\n2026-02  cash   100.00\n"),
            ("export --as csv", "date,text,account,amount\n2026-01-05,Lunch,food:lunch,12.50\n2026-01-05,Lunch,cash,-12.50\n2026-02-01,Cash,cash,100.00\n2026-02-01,Cash,bank,-100.00\n"),
            ("format", "2026-01-05 Lunch\n  food:lunch   12.50\n  cash        -12.50\n\n2026-02-01 Cash\n  cash   100.00\n  bank  -100.00\n"),
        ]:
            self.prints(HOME, command, expected)

    def test_mistakes(self):
        self.refuses("2026-01-05 A\n  a  1\n  b  2\n", 1)
        self.refuses("2026-01-05 A\n  a  1.234\n  b\n", 2)
        self.assertEqual(self.run_on(HOME, "check")[:2], (1, "account bank is used only once\naccount food:lunch is used only once\n"))

    def test_the_travels_do_work(self):
        # Otherwise this part would be right before anybody did anything.
        self.assertEqual(self.run_on(TRAVEL, "check")[0], 1)
        self.assertTrue(self.run_on(TRAVEL, "balance")[1])
