import json
import shutil
import tempfile
import unittest
from pathlib import Path

from tools.generate_material_armour import generate

ROOT = Path(__file__).resolve().parents[2]
NS = 'foundry_settlements'
DATA = ROOT / 'data' / NS
MATERIALS = ('steel', 'plasteel', 'uranium', 'jade')
PIECES = ('helmet', 'chestplate', 'leggings', 'boots')


def read(path):
    return json.loads(path.read_text(encoding='utf-8'))


def copy_inputs(root):
    data = root / 'data' / NS
    for folder in ('foundry_armour_pieces', 'foundry_armour_sets', 'foundry_materials'):
        shutil.copytree(DATA / folder, data / folder)
    shutil.copytree(ROOT / 'assets' / NS / 'items', root / 'assets' / NS / 'items')
    (data / 'foundry_armour').mkdir()
    return data


class MaterialArmour(unittest.TestCase):
    def test_sixteen_items_with_vanilla_shapes_and_durability_by_material(self):
        for material in MATERIALS:
            factor = read(DATA / 'foundry_materials' / f'{material}.json')['max_hp_factor']
            for piece, iron in zip(PIECES, (165, 240, 225, 195)):
                name = f'{material}_{piece}'
                components = read(DATA / 'sunrise/item' / f'{name}.json')['components']
                self.assertEqual(components['minecraft:max_damage'], int(iron * factor + 0.5), name)
                recipe = read(DATA / 'recipe' / f'{name}.json')
                self.assertEqual(recipe['key'], {'M': f'{NS}:{material}'}, name)
                self.assertEqual(recipe['result']['id'], f'{NS}:{name}')
                self.assertTrue((ROOT / 'assets' / NS / 'items' / f'{name}.json').is_file(), name)

    def test_points_rise_from_iron_level_to_plasteel_below_netherite(self):
        def total(material, attribute):
            amounts = []
            for piece in PIECES:
                modifiers = read(DATA / 'sunrise/item' / f'{material}_{piece}.json')['components']['minecraft:attribute_modifiers']
                amounts += [m['amount'] for m in modifiers if m['type'] == f'minecraft:{attribute}']
            return sum(amounts)

        self.assertEqual([total(m, 'armor') for m in ('jade', 'steel', 'uranium', 'plasteel')], [15, 15, 17, 20])
        # Per piece: diamond toughness is 2, netherite 3.
        self.assertEqual(total('plasteel', 'armor_toughness'), 4 * 2.5)

    def test_a_new_material_and_set_need_only_data(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            data = copy_inputs(root)
            row = read(DATA / 'foundry_materials/steel.json')
            row.update(max_hp_factor=2.0, items=['test_pack:mythril_ingot'])
            (data / 'foundry_materials/mythril.json').write_text(json.dumps(row))
            armour = read(DATA / 'foundry_armour_sets/steel.json')
            armour.update(material=f'{NS}:mythril', rank=80)
            (data / 'foundry_armour_sets/mythril.json').write_text(json.dumps(armour))
            for piece in PIECES:
                (root / 'assets' / NS / 'items' / f'mythril_{piece}.json').write_text('{}')
            generate(root)
            item = read(data / 'sunrise/item/mythril_chestplate.json')
            self.assertEqual(item['components']['minecraft:max_damage'], 480)
            recipe = read(data / 'recipe/mythril_chestplate.json')
            self.assertEqual(recipe['key'], {'M': 'test_pack:mythril_ingot'})
            rows = read(data / 'foundry_armour/materials.json')
            self.assertEqual(rows[f'{NS}:mythril_helmet'], {'material': f'{NS}:mythril', 'base': 0.92, 'rank': 80, 'coverage': ['head']})
            self.assertIn(f'{NS}:mythril_boots', read(root / 'data/minecraft/tags/item/foot_armor.json')['values'])
            self.assertIn(f'{NS}:mythril_boots', read(data / 'sunrise/creative_tab/main.json')['items'])

    def test_committed_files_match_the_data(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            data = copy_inputs(root)
            generate(root)
            for folder in ('sunrise/item', 'recipe'):
                for path in sorted((data / folder).glob('*.json')):
                    self.assertEqual(read(path), read(DATA / folder / path.name), path.name)
            self.assertEqual(read(data / 'foundry_armour/materials.json'), read(DATA / 'foundry_armour/materials.json'))


if __name__ == '__main__':
    unittest.main()
