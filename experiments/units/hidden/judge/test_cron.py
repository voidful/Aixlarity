import unittest

from datetime import datetime

from toolbox.cron import next_after


def at(text):
    return datetime.strptime(text, "%Y-%m-%d %H:%M")


class Cron(unittest.TestCase):
    def leads(self, expression, start, end):
        self.assertEqual(next_after(expression, at(start)), at(end), expression)

    def test_minutes_and_hours(self):
        self.leads("* * * * *", "2026-12-31 23:59", "2027-01-01 00:00")
        self.leads("*/15 * * * *", "2026-05-01 10:15", "2026-05-01 10:30")
        self.leads("5 4 * * *", "2026-05-01 04:05", "2026-05-02 04:05")
        self.leads("10-20/5 8,9 * * *", "2026-05-01 08:20", "2026-05-01 09:10")
        self.assertEqual(next_after("0 * * * *", datetime(2026, 5, 1, 9, 59, 30, 5)), at("2026-05-01 10:00"))
        self.assertEqual(next_after("0 * * * *", datetime(2026, 5, 1, 10, 0, 1)), at("2026-05-01 11:00"))

    def test_days(self):
        self.leads("0 0 31 * *", "2026-04-01 00:00", "2026-05-31 00:00")
        self.leads("0 0 29 2 *", "2026-01-01 00:00", "2028-02-29 00:00")
        self.leads("0 0 * * 0", "2026-12-24 00:00", "2026-12-27 00:00")
        self.leads("0 0 * * 7", "2026-12-24 00:00", "2026-12-27 00:00")
        self.leads("0 9 * * 1-5", "2026-12-25 09:00", "2026-12-28 09:00")

    def test_two_kinds_of_days(self):
        # The 13th or a Friday; with a star, both must fit.
        self.leads("0 0 13 * 5", "2026-12-05 00:00", "2026-12-11 00:00")
        self.leads("0 0 13 * 5", "2026-12-11 00:00", "2026-12-13 00:00")
        self.leads("0 0 */2 * 5", "2026-12-05 00:00", "2026-12-11 00:00")
        self.leads("0 0 */2 * 5", "2026-12-11 00:00", "2026-12-25 00:00")

    def test_what_is_refused(self):
        for expression in (
            "", "* * * *", "* * * * * *", "60 * * * *", "* 24 * * *", "* * 0 * *", "* * * 13 *",
            "* * * * 8", "5-1 * * * *", "*/0 * * * *", "a * * * *", "1, * * * *", "-1 * * * *", "0 0 30 2 *",
        ):
            with self.assertRaises(ValueError, msg=expression):
                next_after(expression, at("2026-01-01 00:00"))
