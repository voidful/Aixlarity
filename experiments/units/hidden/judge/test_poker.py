import unittest

from toolbox.poker import best, name


class Poker(unittest.TestCase):
    def test_names(self):
        for hand, kind in [
            ("TH JH QH KH AH", "straight flush"), ("AS 2S 3S 4S 5S", "straight flush"), ("9C 9D 9H 9S 2C", "four of a kind"),
            ("9C 9D 9H 2S 2C", "full house"), ("2H 9H 4H KH 7H", "flush"), ("5C 4D 3H 2S AC", "straight"), ("TC JD QH KS AC", "straight"),
            ("QC KD AH 2S 3C", "high card"), ("7C 7D 7H 2S 3C", "three of a kind"), ("7C 7D 2H 2S 3C", "two pairs"), ("7C 7D 4H 2S 3C", "pair"),
        ]:
            self.assertEqual(name(hand), kind, hand)

    def test_winners(self):
        for hands, winners in [
            (["7C 7D 4H 2S 3C", "6C 6D AH KS QC"], [0]), (["7C 7D 4H 2S 3C", "7H 7S 4C 2D 5C"], [1]),
            (["5C 4D 3H 2S AC", "6C 5D 4H 3S 2C"], [1]), (["9C 9D 2H 2S 3C", "8C 8D 7H 7S AC"], [0]),
            (["2C 2D 2H AS AC", "3C 3D 3H 4S 4C"], [1]), (["AC KC QC JC 9C", "AD KD QD JD 9D", "AH KH QH JH 8H"], [0, 1]),
            (["AS 2S 3S 4S 5S", "KC KD KH KS AC"], [0]),
        ]:
            self.assertEqual(best(hands), [hands[i] for i in winners], hands)

    def test_what_is_refused(self):
        for hand in ("", "TH JH QH KH", "TH JH QH KH AH 2C", "TH TH QH KH AH", "1H JH QH KH AH", "TX JH QH KH AH", "10H JH QH KH AH"):
            with self.assertRaises(ValueError, msg=hand):
                name(hand)
        with self.assertRaises(ValueError):
            best([])
