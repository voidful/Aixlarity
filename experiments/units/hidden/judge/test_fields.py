import unittest

from toolbox.fields import pack, unpack


class Fields(unittest.TestCase):
    def test_known_ones(self):
        for values, widths, number in [
            ([1, 2], [4, 4], 0x12), ([-1], [-4], 15), ([5, -8, 7], [3, -4, 3], 0b1011000111), ([], [], 0),
            ([0, 1], [8, 1], 1), ([-1, 0], [-1, 1], 2), ([2**70 - 1, 3], [70, 2], 2**72 - 1),
        ]:
            self.assertEqual(pack(values, widths), number, values)
            self.assertEqual(unpack(number, widths), values, number)

    def test_there_and_back(self):
        widths = [3, -5, 1, -2]
        for number in range(2**11):
            self.assertEqual(pack(unpack(number, widths), widths), number)

    def test_what_is_refused(self):
        for values, widths in [([16], [4]), ([-1], [4]), ([8], [-4]), ([-9], [-4]), ([1], [1, 1]), ([1, 1], [1]), ([0], [0])]:
            with self.assertRaises(ValueError, msg=(values, widths)):
                pack(values, widths)
        for number, widths in [(-1, [4]), (16, [4]), (1, []), (0, [0]), (16, [-4])]:
            with self.assertRaises(ValueError, msg=(number, widths)):
                unpack(number, widths)
