import json
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'tools'))
from check_part_icons import read_png

STATS = {
    'short_bow': (11, 0.16, 22.9, 81, 99),
    'recurve_bow': (14, 0.21, 25.9, 87, 99),
    'greatbow': (17, 0.15, 29.9, 120, 90),
}

def read(path):
    return json.loads((ROOT / path).read_text(encoding='utf-8'))

class BowDataTests(unittest.TestCase):
    def test_recipes_identify_native_bows_and_have_distinct_inputs(self):
        signatures = set()
        for name in STATS:
            with self.subTest(name=name):
                recipe = read(f'data/foundry_settlements/recipe/{name}.json')
                self.assertEqual(recipe['type'], 'minecraft:crafting_shaped')
                result = recipe['result']
                self.assertEqual(result['id'], 'minecraft:bow')
                self.assertEqual(result.get('count', 1), 1)
                components = result['components']
                self.assertEqual(components['minecraft:item_model'], f'foundry_settlements:{name}')
                self.assertEqual(components['minecraft:custom_data'], {'foundry_settlements': {'weapon_profile': f'foundry_settlements:{name}'}})
                self.assertEqual(components['minecraft:item_name'], {'translate': f'item.foundry_settlements.{name}'})
                self.assertTrue((ROOT / f'data/foundry_settlements/foundry_weapons/{name}.json').is_file())
                model = read(f'assets/foundry_settlements/items/{name}.json')
                self.assertEqual(model['model']['on_false']['model'], f'foundry_settlements:item/{name}')
                for lang in ('en_us', 'de_de'):
                    self.assertTrue(read(f'assets/foundry_settlements/lang/{lang}.json')[f'item.foundry_settlements.{name}'])
                self.assertNotIn('minecraft:bow', recipe['key'].values())
                signature = json.dumps([recipe['pattern'], recipe['key']], sort_keys=True)
                self.assertNotIn(signature, signatures)
                signatures.add(signature)

    def test_profiles_match_the_weapon_table(self):
        fields = ('damage', 'penetration', 'range', 'warmup_ticks', 'cooldown_ticks')
        for name, expected in STATS.items():
            with self.subTest(name=name):
                profile = read(f'data/foundry_settlements/foundry_weapons/{name}.json')
                self.assertEqual(tuple(profile[field] for field in fields), expected)

    def test_pull_dispatch_uses_three_distinct_16_pixel_frames(self):
        assets = 'assets/foundry_settlements'
        images = set()
        for name in STATS:
            with self.subTest(name=name):
                model = read(f'{assets}/items/{name}.json')['model']
                self.assertEqual(model['type'], 'minecraft:condition')
                self.assertEqual(model['property'], 'minecraft:using_item')
                pull = model['on_true']
                self.assertEqual(pull['type'], 'minecraft:range_dispatch')
                self.assertEqual(pull['property'], 'minecraft:use_duration')
                self.assertEqual(pull['scale'], 0.05)
                self.assertEqual([entry['threshold'] for entry in pull['entries']], [0.65, 0.9])
                states = [model['on_false'], pull['fallback']]
                states.extend(entry['model'] for entry in pull['entries'])
                frames = [name, *(f'{name}_pulling_{i}' for i in range(3))]
                for state, frame in zip(states, frames, strict=True):
                    self.assertEqual(state['model'], f'foundry_settlements:item/{frame}')
                    geometry = read(f'{assets}/models/item/{frame}.json')
                    self.assertEqual(geometry['textures']['layer0'], state['model'])
                    self.assertEqual(geometry['parent'], 'minecraft:item/bow' if frame == name else f'foundry_settlements:item/{name}')
                    rows = read_png(ROOT / assets / f'textures/item/{frame}.png')
                    visible = tuple(pixel if pixel[3] else (0, 0, 0, 0)
                                    for row in rows for pixel in row)
                    self.assertTrue(any(pixel[3] for pixel in visible))
                    images.add(visible)
        self.assertEqual(len(images), 4 * len(STATS))


if __name__ == '__main__':
    unittest.main()
