import json
import unittest
import tempfile
import shutil
from pathlib import Path
from tools.generate_material_weapons import generate

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / 'data/foundry_settlements'
VANILLA_TAGS = Path('Z:/AE2Converter-build/sunrise-resources/26.3/data/minecraft/tags/item')
# Every 26.3 item tag holding a gold ingot or stick, for runs without the vanilla folder.
PINNED_TAGS = {f'minecraft:{name}': frozenset({'minecraft:gold_ingot'}) for name in (
    'beacon_payment_items', 'gold_tool_materials', 'piglin_loved', 'repairs_gold_armor', 'trim_materials')}


def expand(entry, seen=()):
    if isinstance(entry, list):
        return frozenset().union(*(expand(value, seen) for value in entry))
    if isinstance(entry, dict):
        entry = entry.get('id') or entry.get('item') or '#' + entry['tag']
    if not entry.startswith('#'):
        return frozenset({entry})
    tag = entry[1:]
    if tag in seen:
        return frozenset()
    namespace, name = tag.split(':', 1)
    files = [ROOT / 'data' / namespace / 'tags/item' / f'{name}.json']
    if namespace == 'minecraft':
        files.append(VANILLA_TAGS / f'{name}.json')
    values = [value for path in files if path.is_file() for value in json.loads(path.read_text(encoding='utf-8'))['values']]
    items = expand(values, (*seen, tag))
    if namespace == 'minecraft' and not VANILLA_TAGS.is_dir():
        items |= PINNED_TAGS.get(tag, frozenset({entry}))
    return items


def grid(recipe):
    rows = [[expand(recipe['key'][symbol]) if symbol != ' ' else frozenset() for symbol in row] for row in recipe['pattern']]
    while not any(rows[0]):
        rows.pop(0)
    while not any(rows[-1]):
        rows.pop()
    used = [column for column in range(len(rows[0])) if any(row[column] for row in rows)]
    return [row[used[0]:used[-1] + 1] for row in rows]


def fits(cells, ingredients):
    if len(cells) != len(ingredients):
        return False
    if not cells:
        return True
    return any(cells[0] & ingredient and fits(cells[1:], ingredients[:index] + ingredients[index + 1:])
               for index, ingredient in enumerate(ingredients))


def collides(shaped, other):
    cells = grid(shaped)
    if other['type'] == 'minecraft:crafting_shapeless':
        return fits([cell for row in cells for cell in row if cell], [expand(value) for value in other['ingredients']])
    theirs = grid(other)
    if len(cells) != len(theirs) or len(cells[0]) != len(theirs[0]):
        return False
    return any(all(a & b if a or b else True for row, against in zip(cells, candidate) for a, b in zip(row, against))
               for candidate in (theirs, [row[::-1] for row in theirs]))


def gold_recipe(pattern):
    return {'type': 'minecraft:crafting_shaped', 'pattern': list(pattern),
            'key': {'M': 'minecraft:gold_ingot', 'S': 'minecraft:stick'}}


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
        kinds = ('axe', 'breach_axe', 'club', 'mace', 'warhammer')
        names = {f'{material}_{kind}' for material in ('steel', 'plasteel', 'uranium', 'jade', 'gold') for kind in kinds}
        others = {}
        for path in (DATA / 'recipe').glob('**/*.json'):
            recipe = json.loads(path.read_text(encoding='utf-8'))
            if recipe['type'] in ('minecraft:crafting_shaped', 'minecraft:crafting_shapeless'):
                others[path.stem] = recipe
        # Every 26.3 data/minecraft/recipe shape craftable from only gold ingots (M) and sticks (S).
        vanilla_gold = (
            ['MMM', 'MMM', 'MMM'], ['MM', 'MS', ' S'], ['M M', 'M M'], ['M M', 'MMM', 'MMM'], ['MMM', 'M M'],
            ['MM', ' S', ' S'], ['MMM', 'M M', 'M M'], ['MMM', ' S ', ' S '], ['M', 'S', 'S'],
            ['  M', ' S ', 'S  '], ['M', 'M', 'S'], ['S S', 'SSS', 'S S'], ['MM'],
        )
        for index, pattern in enumerate(vanilla_gold):
            others[f'vanilla {index} {pattern}'] = gold_recipe(pattern)
        locales = [json.loads((ROOT / 'assets/foundry_settlements/lang' / f'{locale}.json').read_text(encoding='utf-8')) for locale in ('en_us', 'de_de')]
        for name in sorted(names):
            self.assertTrue((DATA / 'sunrise/item' / f'{name}.json').is_file(), name)
            recipe = json.loads((DATA / 'recipe' / f'{name}.json').read_text())
            self.assertEqual(recipe['result']['id'], f'foundry_settlements:{name}')
            clashes = [other for other, against in others.items() if other != name and collides(recipe, against)]
            self.assertEqual(clashes, [], name)
            for lang in locales:
                self.assertIn(f'item.foundry_settlements.{name}', lang)

    def test_collision_compares_ingredients_not_symbols(self):
        other = {'type': 'minecraft:crafting_shaped', 'pattern': ['XX ', 'YY '],
                 'key': {'X': '#minecraft:gold_tool_materials', 'Y': 'minecraft:stick'}}
        self.assertTrue(collides(gold_recipe(['MM', 'SS']), other))
        other['key']['X'] = 'minecraft:iron_ingot'
        self.assertFalse(collides(gold_recipe(['MM', 'SS']), other))

    def test_shapeless_recipe_with_the_same_items_collides(self):
        other = {'type': 'minecraft:crafting_shapeless',
                 'ingredients': ['minecraft:stick', 'minecraft:gold_ingot', ['minecraft:stick', 'minecraft:bone'], 'minecraft:gold_ingot']}
        self.assertTrue(collides(gold_recipe(['MM', 'SS']), other))
        self.assertFalse(collides(gold_recipe(['MM', 'MS']), other))

    @unittest.skipUnless(VANILLA_TAGS.is_dir(), 'vanilla 26.3 data not present')
    def test_pinned_tags_match_the_vanilla_folder(self):
        wanted = frozenset({'minecraft:gold_ingot', 'minecraft:stick'})
        found = {}
        for path in VANILLA_TAGS.glob('**/*.json'):
            tag = 'minecraft:' + path.relative_to(VANILLA_TAGS).with_suffix('').as_posix()
            if expand('#' + tag) & wanted:
                found[tag] = expand('#' + tag) & wanted
        self.assertEqual(found, PINNED_TAGS)

    def test_weapon_uses_the_material_factor_of_its_first_damage_type(self):
        for name, damage in (('gold_breach_axe', 7.5 * 0.75), ('gold_axe', 15 * 0.75), ('gold_club', 12)):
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

    def test_test_only_material_makes_a_weapon_from_its_factors(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            shutil.copytree(DATA, root / 'data/foundry_settlements')
            shutil.copytree(ROOT / 'assets/foundry_settlements/items', root / 'assets/foundry_settlements/items')
            data = root / 'data/foundry_settlements'
            factor = json.loads((ROOT / 'src/core/tests/fixtures/test_mythril.json').read_text())
            (data / 'foundry_materials/fixturite.json').write_text(json.dumps(factor))
            (data / 'sunrise/item/fixturite.json').write_text('{}')
            bindings_path = data / 'foundry_weapon_bindings/art.json'
            bindings = json.loads(bindings_path.read_text())
            bindings.append({'item': 'foundry_settlements:fixturite_club', 'profile': 'foundry_settlements:club'})
            bindings_path.write_text(json.dumps(bindings))
            (root / 'assets/foundry_settlements/items/fixturite_club.json').write_text(json.dumps({'model': {'model': 'foundry_settlements:item/fixturite_club'}}))
            generate(root, ['club'], ['fixturite'])
            recipe = json.loads((data / 'recipe/fixturite_club.json').read_text())
            self.assertEqual(recipe['key']['M'], 'foundry_settlements:fixturite')
            item = json.loads((data / 'sunrise/item/fixturite_club.json').read_text())
            attack = item['components']['minecraft:attribute_modifiers'][0]['amount']
            self.assertAlmostEqual(attack + 1, 6 * 12 / 23 * factor['melee_blunt_damage'], places=5)
            self.assertEqual(item['components']['minecraft:max_damage'], int(250 * factor['max_hp_factor'] + 0.5))


if __name__ == '__main__':
    unittest.main()
