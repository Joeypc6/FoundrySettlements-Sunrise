import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import dining_tables as dt  # noqa: E402

PAL = [["minecraft:oak_fence", {}, "minecraft:oak_fence"], ["minecraft:stone_pressure_plate", {}, "x"],
       ["minecraft:red_carpet", {}, "x"], ["minecraft:oak_slab", {"type": "bottom"}, "x"],
       ["minecraft:oak_slab", {"type": "top"}, "x"], ["minecraft:oak_planks", {}, "x"]]
TAVERN = ("tavern1", "kitchen")


def run(entries, names=TAVERN):
    return dt.apply(names, PAL, entries, [])


class Tables(unittest.TestCase):
    def test_fence_plate(self):
        pal, early, later, n = run([(1, 0, 1, 0), (1, 1, 1, 1)])
        self.assertEqual(n, 1)
        self.assertEqual(early, [(1, 0, 1, len(PAL))])
        self.assertEqual(pal[-1][0], dt.DINING_TABLE)

    def test_carpet_and_slab(self):
        self.assertEqual(run([(1, 0, 1, 0), (1, 1, 1, 2)])[3], 1)
        self.assertEqual(run([(1, 0, 1, 0), (1, 1, 1, 3)])[3], 1)
        self.assertEqual(run([(1, 0, 1, 0), (1, 1, 1, 4)])[3], 0)  # a top slab is a roof, not a table top

    def test_fence_row_is_not_a_table(self):
        row = [(x, 0, 1, 0) for x in range(5)] + [(x, 1, 1, 1) for x in range(5)] + [(x, 0, 0, 5) for x in range(5)] + [(x, 0, 2, 5) for x in range(5)]
        self.assertEqual(run(row)[3], 0)

    def test_two_neighbours_each_a_table(self):
        self.assertEqual(run([(1, 0, 1, 0), (2, 0, 1, 0), (1, 1, 1, 1), (2, 1, 1, 1)])[3], 2)

    def test_cap(self):
        entries = [(x * 2, 0, 1, 0) for x in range(20)] + [(x * 2, 1, 1, 1) for x in range(20)]
        pal, early, later, n = run(entries)
        self.assertEqual(n, dt.MAX_TABLES_PER_BLUEPRINT)
        self.assertEqual(sum(1 for e in early if e[3] == len(PAL)), 12)

    def test_name_outside_list_untouched(self):
        entries = [(1, 0, 1, 0), (1, 1, 1, 1)]
        pal, early, later, n = run(entries, ("guardtower1", "guard"))
        self.assertEqual((n, early, pal), (0, entries, PAL))

    def test_idempotent(self):
        pal, early, later, n = run([(1, 0, 1, 0), (1, 1, 1, 1)])
        pal2, early2, later2, n2 = dt.apply(TAVERN, pal, early, later)
        self.assertEqual((n2, early2, pal2), (0, early, pal))


if __name__ == "__main__":
    unittest.main()
