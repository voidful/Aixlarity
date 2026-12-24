import unittest

from toolbox.mazes import shortest


class Mazes(unittest.TestCase):
    def test_ways(self):
        for maze, way in [
            ("SE", "R"), ("S.\n.E", "DR"), ("S#E", None), ("S#E\n. .", "DRRU"), ("E  S", "LLL"), ("S\n\nE", None),
            ("S..\n.\n..E", "DDRR"), ("S..\n\n..E", None), ("...\nS.E", "RR"), ("S1E", None), ("aS1E", "LRRR"), ("aS2E", None), ("bS2E", "LRRR"),
        ]:
            self.assertEqual(shortest(maze), way, maze)

    def test_keys_open_every_door(self):
        self.assertEqual(shortest("a S 1 1E"), "LL" + "R" * 7)
        self.assertEqual(shortest("bS1E\n#a##\n#2##\n"), "DURR")
        self.assertEqual(shortest("S1#E\na###\n"), None)
        self.assertEqual(shortest("S.1E\n#a##"), "RDURR")

    def test_first_in_the_alphabet(self):
        self.assertEqual(shortest("S..\n...\n..E"), "DDRR")
        self.assertEqual(shortest("E..\n...\n..S"), "LLUU")
        self.assertEqual(shortest("..E\n...\nS.."), "RRUU")

    def test_what_is_refused(self):
        for maze in ("", "S", "E", "SSE", "SEE", "S?E", "S0E", "SjE"):
            with self.assertRaises(ValueError, msg=maze):
                shortest(maze)
