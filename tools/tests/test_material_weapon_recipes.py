import json
import unittest
import tempfile
import shutil
from pathlib import Path
from tools.generate_material_weapons import generate

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / 'data/foundry_settlements'


class MaterialWeaponRecipes(unittest.TestCase):
    def test_jade_weapon_hit_points_follow_material_factor(self):
        material = json.loads((DATA / 'foundry_materials/jade.json').read_text())
        weapon = json.loads((DATA / 'sunrise/item/jade_longsword.json').read_text())
        self.assertEqual(material['max_hp_factor'], 0.5)
        self.assertEqual(weapon['components']['minecraft:max_damage'], 125)
        self.assertEqual(weapon['components']['minecraft:max_damage'], round(250 * material['max_hp_factor']))

    def test_generated_recipes_are_unique_and_match_profiles(self):
        seen = {}
        for material in ('steel', 'plasteel', 'uranium', 'jade', 'gold'):
            for weapon in ('knife', 'gladius', 'longsword', 'ikwa', 'spear'):
                name = f'{material}_{weapon}'
                recipe = json.loads((DATA / 'recipe' / f'{name}.json').read_text())
                profile = json.loads((DATA / 'foundry_weapons' / f'{weapon}.json').read_text())
                self.assertEqual(recipe['pattern'], profile['recipe_pattern'])
                self.assertEqual(recipe['result']['id'], f'foundry_settlements:{name}')
                shape = (tuple(recipe['pattern']), tuple(sorted(recipe['key'].items())))
                self.assertNotIn(shape, seen, f'{name} collides with {seen.get(shape)}')
                seen[shape] = name

    def test_spear_reference_profiles_and_locales(self):
        for weapon, penetration, cooldown in (('ikwa', 0.196, 40), ('spear', 0.415, 52)):
            profile = json.loads((DATA / 'foundry_weapons' / f'{weapon}.json').read_text())
            self.assertEqual((profile['penetration'], profile['cooldown_ticks']), (penetration, cooldown))
            for locale in ('en_us', 'de_de'):
                lang = json.loads((ROOT / 'assets/foundry_settlements/lang' / f'{locale}.json').read_text(encoding='utf-8'))
                for material in ('steel', 'plasteel', 'uranium', 'jade', 'gold'):
                    self.assertIn(f'item.foundry_settlements.{material}_{weapon}', lang)

    def test_test_only_weapon_uses_its_data_pattern(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            shutil.copytree(DATA, root / 'data/foundry_settlements')
            shutil.copytree(ROOT / 'assets/foundry_settlements/items', root / 'assets/foundry_settlements/items')
            data = root / 'data/foundry_settlements'
            profile = json.loads((data / 'foundry_weapons/knife.json').read_text())
            profile['recipe_pattern'] = ['MSM']
            (data / 'foundry_weapons/fixture.json').write_text(json.dumps(profile))
            bindings_path = data / 'foundry_weapon_bindings/art.json'
            bindings = json.loads(bindings_path.read_text())
            bindings.append({'item': 'foundry_settlements:steel_fixture', 'profile': 'foundry_settlements:fixture'})
            bindings_path.write_text(json.dumps(bindings))
            (root / 'assets/foundry_settlements/items/steel_fixture.json').write_text(json.dumps({'model': {'model': 'foundry_settlements:item/steel_fixture'}}))
            generate(root, ['fixture'], ['steel'])
            recipe = json.loads((data / 'recipe/steel_fixture.json').read_text())
            self.assertEqual(recipe['pattern'], ['MSM'])
            self.assertEqual(recipe['result']['id'], 'foundry_settlements:steel_fixture')


if __name__ == '__main__':
    unittest.main()
