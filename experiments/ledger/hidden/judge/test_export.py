import json

from judge.program import TRAVEL, Program

NO_RATE = "currency EUR\n2026-01-01 A\n  a  1 USD\n  b\n"


class Export(Program):
    def test_csv(self):
        code, out, _ = self.run_on(TRAVEL, "export", "--as", "csv")
        lines = out.splitlines()
        self.assertEqual((code, len(lines)), (0, 9))
        self.assertEqual(lines[0], "date,text,account,amount,currency,value")
        self.assertEqual(lines[1], "2026-01-05,Taxi in Tokyo,travel:taxi,3000,JPY,16.50")
        self.assertEqual(lines[4], "2026-01-08,Dollars from the bank,bank,-100.00,USD,-90.00")
        self.assertEqual(lines[6], "2026-02-03,Lunch,cash,-12.35,EUR,-12.35")
        self.assertEqual(lines[7], "2026-02-10,Book,books,5.25,USD,2.63")

    def test_json(self):
        rows = json.loads(self.run_on(TRAVEL, "export", "--as", "json")[1])
        self.assertEqual(rows[0], {
            "date": "2026-01-05", "text": "Taxi in Tokyo", "account": "travel:taxi",
            "amount": "3000", "currency": "JPY", "value": "16.50",
        })
        self.assertEqual(list(rows[0]), ["date", "text", "account", "amount", "currency", "value"])

    def test_without_a_rate(self):
        self.prints(NO_RATE, "export --as csv", "date,text,account,amount,currency,value\n2026-01-01,A,a,1.00,USD,\n2026-01-01,A,b,-1.00,USD,\n")
        rows = json.loads(self.run_on(NO_RATE, "export", "--as", "json")[1])
        self.assertEqual([row["value"] for row in rows], [None, None])
