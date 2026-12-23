import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


class BedLootTests(unittest.TestCase):
    def test_bed_tables_filter_head_and_preserve_explosion_condition(self):
        for name in ('sleeping_spot', 'single_bed', 'bedroll', 'hospital_bed'):
            with self.subTest(bed=name):
                block = f'foundry_settlements:{name}'
                table = json.loads((ROOT / f'data/foundry_settlements/loot_table/blocks/{name}.json').read_text(encoding='utf-8'))
                self.assertEqual(table['type'], 'minecraft:block')
                self.assertEqual(table['random_sequence'], f'foundry_settlements:blocks/{name}')
                self.assertEqual(len(table['pools']), 1)
                pool = table['pools'][0]
                self.assertNotIn('conditions', pool)
                self.assertEqual(pool['rolls'], 1)
                self.assertEqual(pool['condition'], {'type': 'minecraft:survives_explosion'})
                self.assertEqual(len(pool['entries']), 1)
                entry = pool['entries'][0]
                self.assertNotIn('conditions', entry)
                self.assertEqual(entry['type'], 'minecraft:item')
                self.assertEqual(entry['name'], block)
                self.assertEqual(entry['condition'], {'type': 'minecraft:match_block', 'blocks': block, 'state': {'part': 'head'}})


if __name__ == '__main__':
    unittest.main()
