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

    def test_axes_and_blunt_weapons_have_items_recipes_unique_patterns_and_locales(self):
        def shapes(recipe):
            pattern = tuple(recipe['pattern'])
            key = tuple(sorted(recipe['key'].items()))
            return (pattern, key), (tuple(row[::-1] for row in pattern), key)

        kinds = ('axe', 'breach_axe', 'club', 'mace', 'warhammer')
        names = {f'{material}_{kind}' for material in ('steel', 'plasteel', 'uranium', 'jade', 'gold') for kind in kinds}
        others = {}
        for path in (DATA / 'recipe').glob('*.json'):
            recipe = json.loads(path.read_text(encoding='utf-8'))
            if path.stem not in names and 'pattern' in recipe:
                for shape in shapes(recipe):
                    others[repr(shape)] = path.stem
        # Every 26.3 data/minecraft/recipe shape craftable from only gold ingots (M) and sticks (S).
        vanilla_gold = (
            ['MMM', 'MMM', 'MMM'], ['MM', 'MS', ' S'], ['M M', 'M M'], ['M M', 'MMM', 'MMM'], ['MMM', 'M M'],
            ['MM', ' S', ' S'], ['MMM', 'M M', 'M M'], ['MMM', ' S ', ' S '], ['M', 'S', 'S'],
            ['  M', ' S ', 'S  '], ['M', 'M', 'S'], ['S S', 'SSS', 'S S'], ['MM'],
        )
        for pattern in vanilla_gold:
            for shape in shapes({'pattern': pattern, 'key': {'M': 'minecraft:gold_ingot', 'S': 'minecraft:stick'}}):
                others[repr(shape)] = 'vanilla'
        locales = [json.loads((ROOT / 'assets/foundry_settlements/lang' / f'{locale}.json').read_text(encoding='utf-8')) for locale in ('en_us', 'de_de')]
        for name in sorted(names):
            self.assertTrue((DATA / 'sunrise/item' / f'{name}.json').is_file(), name)
            recipe = json.loads((DATA / 'recipe' / f'{name}.json').read_text())
            self.assertEqual(recipe['result']['id'], f'foundry_settlements:{name}')
            for shape in shapes(recipe):
                self.assertNotIn(repr(shape), others, f'{name} collides with {others.get(repr(shape))}')
            others[repr(shapes(recipe)[0])] = name
            for lang in locales:
                self.assertIn(f'item.foundry_settlements.{name}', lang)

    def test_blunt_weapon_uses_the_blunt_material_factor(self):
        for name, damage in (('gold_breach_axe', 7.5), ('gold_axe', 15 * 0.75)):
            item = json.loads((DATA / 'sunrise/item' / f'{name}.json').read_text())
            amount = item['components']['minecraft:attribute_modifiers'][0]['amount']
            self.assertAlmostEqual(amount + 1, 6 * damage / 23, places=5)

    def test_blunt_weapon_stats_follow_the_formula(self):
        for material in ('steel', 'plasteel', 'uranium', 'jade', 'gold'):
            factor = json.loads((DATA / 'foundry_materials' / f'{material}.json').read_text())
            for weapon, damage, penetration, cooldown in (('club', 12, 0.188, 40), ('mace', 15.7, 0.21, 40), ('warhammer', 20, 0.258, 52)):
                profile = json.loads((DATA / 'foundry_weapons' / f'{weapon}.json').read_text())
                self.assertEqual((profile['damage_type'], profile['damage'], profile['penetration'], profile['cooldown_ticks']), ('foundry_settlements:blunt', damage, penetration, cooldown))
                components = json.loads((DATA / 'sunrise/item' / f'{material}_{weapon}.json').read_text())['components']
                attack, speed = (modifier['amount'] for modifier in components['minecraft:attribute_modifiers'])
                self.assertAlmostEqual(attack + 1, 6 * damage / 23 * factor['melee_blunt_damage'], places=5)
                self.assertAlmostEqual(speed + 4, 1.6 * 49 / (cooldown * factor['melee_cooldown']), places=5)
                self.assertEqual(components['minecraft:max_damage'], int(250 * factor['max_hp_factor'] + 0.5))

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
