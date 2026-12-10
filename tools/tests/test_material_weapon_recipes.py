import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / 'data/foundry_settlements'


class MaterialWeaponRecipes(unittest.TestCase):
    def test_generated_recipes_are_unique_and_match_profiles(self):
        seen = {}
        for material in ('steel', 'plasteel', 'uranium', 'jade', 'gold'):
            for weapon in ('knife', 'gladius', 'longsword'):
                name = f'{material}_{weapon}'
                recipe = json.loads((DATA / 'recipe' / f'{name}.json').read_text())
                profile = json.loads((DATA / 'foundry_weapons' / f'{weapon}.json').read_text())
                self.assertEqual(recipe['pattern'], profile['recipe_pattern'])
                self.assertEqual(recipe['result']['id'], f'foundry_settlements:{name}')
                shape = (tuple(recipe['pattern']), tuple(sorted(recipe['key'].items())))
                self.assertNotIn(shape, seen, f'{name} collides with {seen.get(shape)}')
                seen[shape] = name


if __name__ == '__main__':
    unittest.main()
