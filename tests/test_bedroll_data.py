import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NS = 'foundry_settlements'


def read(path):
    return json.loads((ROOT / path).read_text(encoding='utf-8'))


class BedrollDataTests(unittest.TestCase):
    def test_single_bedroll_has_consistent_states_shapes_and_recovery(self):
        block = read(f'data/{NS}/sunrise/block/bedroll.json')
        states = read(f'assets/{NS}/blockstates/bedroll.json')['variants']
        self.assertEqual(block['template'], 'minecraft:white_bed')
        for facing, angle in [('north', 0), ('east', 90), ('south', 180), ('west', 270)]:
            for part in ['head', 'foot']:
                model = read(f'assets/{NS}/models/block/bedroll_{part}.json')
                self.assertEqual(states[f'facing={facing},part={part}']['model'], f'{NS}:block/bedroll_{part}')
                self.assertEqual(states[f'facing={facing},part={part}'].get('y', 0), angle)
                boxes = []
                for element in model['elements']:
                    x, y, z = element['from']
                    xx, yy, zz = element['to']
                    for _ in range(angle // 90):
                        x, z, xx, zz = 16 - zz, x, 16 - z, xx
                    boxes.append([v / 16 for v in (x, y, z, xx, yy, zz)])
                self.assertEqual(block['shapes']['values'][f'{facing},{part}'], boxes)
        loot = read(f'data/{NS}/loot_table/blocks/bedroll.json')['pools'][0]['entries'][0]
        self.assertEqual(loot['name'], f'{NS}:bedroll')
        self.assertEqual(loot['conditions'][0]['properties'], {'part': 'head'})
        self.assertEqual(read(f'data/{NS}/recipe/bedroll.json')['result']['id'], f'{NS}:bedroll')


if __name__ == '__main__':
    unittest.main()
