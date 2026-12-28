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
        material = json.loads((DATA / 'foundry_materials/jade.json').read_text(encoding='utf-8'))
        weapon = json.loads((DATA / 'sunrise/item/jade_longsword.json').read_text(encoding='utf-8'))
        self.assertEqual(material['max_hp_factor'], 0.5)
        self.assertEqual(weapon['components']['minecraft:max_damage'], 125)
        self.assertEqual(weapon['components']['minecraft:max_damage'], round(250 * material['max_hp_factor']))

    def test_generated_recipes_are_unique_and_match_profiles(self):
        seen = {}
        for material in ('steel', 'plasteel', 'uranium', 'jade', 'gold'):
            for weapon in ('knife', 'gladius', 'longsword', 'ikwa', 'spear'):
                name = f'{material}_{weapon}'
                recipe = json.loads((DATA / 'recipe' / f'{name}.json').read_text(encoding='utf-8'))
                profile = json.loads((DATA / 'foundry_weapons' / f'{weapon}.json').read_text(encoding='utf-8'))
                self.assertEqual(recipe['pattern'], profile['recipe_pattern'])
                self.assertEqual(recipe['result']['id'], f'foundry_settlements:{name}')
                shape = (tuple(recipe['pattern']), tuple(sorted(recipe['key'].items())))
                self.assertNotIn(shape, seen, f'{name} collides with {seen.get(shape)}')
                seen[shape] = name

    def test_spear_reference_profiles_and_locales(self):
        for weapon, penetration, cooldown in (('ikwa', 0.196, 40), ('spear', 0.415, 52)):
            profile = json.loads((DATA / 'foundry_weapons' / f'{weapon}.json').read_text(encoding='utf-8'))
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
            recipe = json.loads((DATA / 'recipe' / f'{name}.json').read_text(encoding='utf-8'))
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
        for name, damage in (('gold_breach_axe', 7.5 * 0.75), ('gold_axe', 15 * 0.75), ('gold_club', 14)):
            item = json.loads((DATA / 'sunrise/item' / f'{name}.json').read_text(encoding='utf-8'))
            amount = item['components']['minecraft:attribute_modifiers'][0]['amount']
            self.assertAlmostEqual(amount + 1, 6 * damage / 23, places=5)

    def test_blunt_weapon_stats_follow_the_formula(self):
        for material in ('steel', 'plasteel', 'uranium', 'jade', 'gold'):
            factor = json.loads((DATA / 'foundry_materials' / f'{material}.json').read_text(encoding='utf-8'))
            for weapon, damage, penetration, cooldown in (('club', 14, 0.188, 40), ('mace', 15.7, 0.21, 40), ('warhammer', 20, 0.258, 52)):
                profile = json.loads((DATA / 'foundry_weapons' / f'{weapon}.json').read_text(encoding='utf-8'))
                self.assertEqual((profile['damage_type'], profile['damage'], profile['penetration'], profile['cooldown_ticks']), ('foundry_settlements:blunt', damage, penetration, cooldown))
                components = json.loads((DATA / 'sunrise/item' / f'{material}_{weapon}.json').read_text(encoding='utf-8'))['components']
                attack, speed = (modifier['amount'] for modifier in components['minecraft:attribute_modifiers'])
                self.assertAlmostEqual(attack + 1, 6 * damage / 23 * factor['melee_blunt_damage'], places=5)
                self.assertAlmostEqual(speed + 4, 1.6 * 49 / (cooldown * factor['melee_cooldown']), places=5)
                self.assertEqual(components['minecraft:max_damage'], int(250 * factor['max_hp_factor'] + 0.5))

    def pack(self, folder, names=True):
        """A root that holds nothing but one material row and one weapon row."""
        root = Path(folder)
        data = root / 'data/foundry_settlements'
        material = json.loads((ROOT / 'src/core/tests/fixtures/test_mythril.json').read_text(encoding='utf-8'))
        weapon = json.loads((ROOT / 'src/core/tests/fixtures/test_mythril_knife.json').read_text(encoding='utf-8'))
        if names:
            material['names'] = {'en_us': 'Mythril', 'de_de': 'Mithril', 'ar_sa': 'ميثريل', 'tr_tr': 'Mitril'}
            weapon['names'] = {'en_us': '%s Dirk', 'de_de': '%sdolch', 'ar_sa': 'خنجر %s', 'tr_tr': '%s hançer'}
        for path, row in ((data / 'foundry_materials/mythril.json', material), (data / 'foundry_weapons/dirk.json', weapon)):
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps(row), encoding='utf-8')
        return root, data, root / 'assets/foundry_settlements', material, weapon

    def test_a_material_row_and_a_weapon_row_alone_make_the_whole_weapon(self):
        with tempfile.TemporaryDirectory() as tmp:
            root, data, assets, material, weapon = self.pack(tmp)
            generate(root)
            load = lambda path: json.loads(path.read_text(encoding='utf-8'))
            item_id = 'foundry_settlements:mythril_dirk'
            self.assertEqual(load(data / 'foundry_weapon_bindings/art.json'), [{'item': item_id, 'profile': 'foundry_settlements:dirk'}])
            recipe = load(data / 'recipe/mythril_dirk.json')
            self.assertEqual((recipe['pattern'], recipe['key']['M'], recipe['result']['id']), (['M', 'S'], 'test_pack:mythril_ingot', item_id))
            components = load(data / 'sunrise/item/mythril_dirk.json')['components']
            attack, speed = (modifier['amount'] for modifier in components['minecraft:attribute_modifiers'])
            self.assertAlmostEqual(attack + 1, 6 * weapon['damage'] / 23 * material['melee_sharp_damage'], places=5)
            self.assertAlmostEqual(speed + 4, 1.6 * 49 / (weapon['cooldown_ticks'] * material['melee_cooldown']), places=5)
            self.assertEqual(components['minecraft:max_damage'], 500)
            self.assertEqual(load(data / 'foundry_goods/materials.json'), {item_id: {'material': 'foundry_settlements:mythril', 'units': 1.0}})
            self.assertEqual(load(assets / 'items/mythril_dirk.json')['model']['model'], 'foundry_settlements:item/mythril_dirk')
            layer = load(assets / 'models/item/mythril_dirk.json')['textures']['layer0'].split('/')[1]
            self.assertTrue((ROOT / f'assets/foundry_settlements/textures/item/{layer}.png').is_file(), layer)
            for locale, name in (('en_us', 'Mythril Dirk'), ('de_de', 'Mithrildolch'), ('ar_sa', 'خنجر ميثريل'), ('tr_tr', 'Mitril hançer')):
                self.assertEqual(load(assets / f'lang/{locale}.json'), {'item.foundry_settlements.mythril_dirk': name})
            before = {path: path.read_bytes() for path in root.rglob('*') if path.is_file()}
            generate(root)
            self.assertEqual({path: path.read_bytes() for path in root.rglob('*') if path.is_file()}, before, 'a second run changes nothing')

    def test_rows_without_names_still_get_an_entry_in_every_language(self):
        with tempfile.TemporaryDirectory() as tmp:
            root, _, assets, _, _ = self.pack(tmp, names=False)
            generate(root)
            for locale in ('en_us', 'de_de', 'ar_sa', 'tr_tr'):
                lang = json.loads((assets / f'lang/{locale}.json').read_text(encoding='utf-8'))
                self.assertEqual(lang, {'item.foundry_settlements.mythril_dirk': 'Mythril Dirk'})

    def test_a_new_material_beside_the_shipped_rows_adds_only_its_own_files(self):
        from PIL import Image
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data, assets = root / 'data/foundry_settlements', root / 'assets/foundry_settlements'
            shutil.copytree(DATA, data)
            for folder in ('items', 'models/item', 'lang', 'textures/item'):
                shutil.copytree(ROOT / 'assets/foundry_settlements' / folder, assets / folder)
            before = {path.relative_to(root): path.read_bytes() for path in root.rglob('*') if path.is_file()}
            material = json.loads((ROOT / 'src/core/tests/fixtures/test_mythril.json').read_text(encoding='utf-8'))
            material['items'] = ['foundry_settlements:fixturite_gem']
            (data / 'foundry_materials/fixturite.json').write_text(json.dumps(material))
            gem = Image.new('RGBA', (16, 16))
            shades = [(20 * i, 10 * i, 30 * i, 255) for i in range(1, 7)]
            for i, shade in enumerate(shades):
                gem.putpixel((i, 0), shade)
            gem.save(assets / 'textures/item/fixturite_gem.png')
            generate(root)
            weapons = ('knife', 'gladius', 'longsword', 'ikwa', 'spear', 'axe', 'breach_axe', 'club', 'mace', 'warhammer')
            shared = {Path('data/foundry_settlements') / path for path in ('foundry_weapon_bindings/art.json', 'foundry_goods/materials.json', 'tags/item/guard_weapons.json')}
            shared |= {Path('assets/foundry_settlements/lang') / f'{locale}.json' for locale in ('en_us', 'de_de', 'ar_sa', 'tr_tr')}
            changed = {path for path, content in before.items() if (root / path).read_bytes() != content}
            self.assertEqual(changed, shared)
            for path in shared - {Path('data/foundry_settlements/tags/item/guard_weapons.json')}:
                old, new = json.loads(before[path]), json.loads((root / path).read_text(encoding='utf-8'))
                self.assertEqual(len(new), len(old) + len(weapons), path)
                self.assertEqual([row for row in new if row in old], list(old), 'nothing already there moved or changed')
            tag = json.loads((data / 'tags/item/guard_weapons.json').read_text(encoding='utf-8'))['values']
            self.assertEqual([item for item in tag if 'fixturite' in item], ['foundry_settlements:fixturite_longsword', 'foundry_settlements:fixturite_spear'])
            for weapon in (*weapons, 'spear_in_hand'):
                sprite = Image.open(assets / f'textures/item/fixturite_{weapon}.png')
                steel = Image.open(assets / f'textures/item/steel_{weapon}.png').convert('RGBA')
                self.assertEqual(sprite.getchannel('A').tobytes(), steel.getchannel('A').tobytes(), 'the shape stays')
                used = {colour for _, colour in sprite.getcolors()}
                self.assertTrue(len(used & set(shades)) >= 3, f'{weapon} wears the material: {used}')
                for folder in ('items', 'models/item'):
                    if (assets / folder / f'steel_{weapon}.json').is_file():
                        like_steel = (assets / folder / f'steel_{weapon}.json').read_text(encoding='utf-8').replace('steel_', 'fixturite_')
                        self.assertEqual(json.loads((assets / folder / f'fixturite_{weapon}.json').read_text(encoding='utf-8')), json.loads(like_steel), 'shown as the steel one is')

    def test_shipped_rows_name_every_shipped_weapon_as_the_locales_do(self):
        for locale in ('en_us', 'de_de', 'ar_sa', 'tr_tr'):
            lang = json.loads((ROOT / f'assets/foundry_settlements/lang/{locale}.json').read_text(encoding='utf-8'))
            for material in ('steel', 'plasteel', 'uranium', 'jade', 'gold'):
                word = json.loads((DATA / f'foundry_materials/{material}.json').read_text(encoding='utf-8'))['names'][locale]
                for weapon in ('knife', 'gladius', 'longsword', 'ikwa', 'spear', 'axe', 'breach_axe', 'club', 'mace', 'warhammer'):
                    pattern = json.loads((DATA / f'foundry_weapons/{weapon}.json').read_text(encoding='utf-8'))['names'][locale]
                    self.assertEqual(pattern.replace('%s', word), lang[f'item.foundry_settlements.{material}_{weapon}'])

    def test_a_binding_to_another_family_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root, data, _, _, _ = self.pack(tmp)
            bindings = data / 'foundry_weapon_bindings/pack.json'
            bindings.parent.mkdir()
            bindings.write_text(json.dumps([{'item': 'foundry_settlements:mythril_dirk', 'profile': 'foundry_settlements:club'}]))
            with self.assertRaises(SystemExit):
                generate(root)


if __name__ == '__main__':
    unittest.main()
