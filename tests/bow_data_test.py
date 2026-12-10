import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
NAMES = ('short_bow', 'recurve_bow', 'greatbow')

def read(path):
    return json.loads((ROOT / path).read_text(encoding='utf-8'))

class BowDataTests(unittest.TestCase):
    def test_recipes_identify_native_bows_and_have_distinct_inputs(self):
        signatures = set()
        for name in NAMES:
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

if __name__ == '__main__':
    unittest.main()
