import unittest
from collections import Counter

from toolbox.fixtures import fixtures, twice


class Fixtures(unittest.TestCase):
    def test_everybody_meets_once(self):
        for size in range(2, 16):
            teams = [f"t{n}" for n in range(size)]
            rounds = fixtures(teams)
            self.assertEqual(len(rounds), size - 1 if size % 2 == 0 else size)
            pairs = [pair for games in rounds for pair in games]
            self.assertEqual(len({frozenset(pair) for pair in pairs}), size * (size - 1) // 2)
            self.assertEqual(len(pairs), size * (size - 1) // 2)
            for games in rounds:
                playing = [team for pair in games for team in pair]
                self.assertEqual(len(playing), len(set(playing)))
                self.assertEqual(len(playing), size // 2 * 2)
            home, away = (Counter(pair[side] for pair in pairs) for side in (0, 1))
            for team in teams:
                self.assertLessEqual(abs(home[team] - away[team]), 1, (size, team))
            self.assertEqual([[tuple(p) for p in g] for g in rounds], [[tuple(p) for p in g] for g in fixtures(teams)])

    def test_twice(self):
        teams = ["a", "b", "c", "d"]
        first = [[tuple(pair) for pair in games] for games in fixtures(teams)]
        whole = [[tuple(pair) for pair in games] for games in twice(teams)]
        self.assertEqual(whole[:3], first)
        self.assertEqual(whole[3:], [[(b, a) for a, b in games] for games in first])

    def test_what_is_refused(self):
        for teams in ([], ["a"], ["a", "b", "a"]):
            with self.assertRaises(ValueError):
                fixtures(teams)
            with self.assertRaises(ValueError):
                twice(teams)
