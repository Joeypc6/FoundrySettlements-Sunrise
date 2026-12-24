import json
import shutil
import tempfile
import unittest
from pathlib import Path

from PIL import Image

from tools.make_material_blocks import generate

ROOT = Path(__file__).resolve().parents[2]
NS = 'foundry_settlements'
DATA = ROOT / 'data' / NS
ASSETS = ROOT / 'assets' / NS
MATERIALS = ('steel', 'plasteel', 'uranium', 'jade', 'gold')
PIECES = ('wall', 'floor', 'fence', 'chair', 'dining_table')


def read(path):
    return json.loads(path.read_text(encoding='utf-8'))


def content(path):
    if path.suffix == '.png':
        image = Image.open(path).convert('RGBA')
        return image.size, image.tobytes()
    return path.read_bytes()


class MaterialBlocks(unittest.TestCase):
    def test_committed_files_match_the_data(self):
        with tempfile.TemporaryDirectory() as folder:
            copy = Path(folder)
            for part in ('data', 'assets'):
                shutil.copytree(ROOT / part, copy / part)
            generate(copy)
            for part in ('data', 'assets'):
                made = {p.relative_to(copy) for p in (copy / part).rglob('*') if p.is_file()}
                self.assertEqual(made, {p.relative_to(ROOT) for p in (ROOT / part).rglob('*') if p.is_file()})
                for name in made:
                    self.assertEqual(content(copy / name), content(ROOT / name), name)

    def test_block_hit_points_follow_the_material(self):
        for material in MATERIALS:
            factor = read(DATA / 'foundry_materials' / f'{material}.json')['max_hp_factor']
            for piece, base in zip(PIECES, (3.0, 2.0, 3.0, 2.0, 2.0)):
                block = read(DATA / 'sunrise/block' / f'{material}_{piece}.json')
                self.assertEqual(block['properties']['hardness'], round(base * factor, 2), f'{material}_{piece}')
        for name in PIECES:
            self.assertFalse((DATA / 'recipe' / f'silver_{name}.json').exists(), name)

    def test_no_other_recipe_has_the_same_grid(self):
        grids = {}
        for path in (ROOT / 'data').glob('*/recipe/**/*.json'):
            recipe = read(path)
            if recipe.get('type') != 'minecraft:crafting_shaped':
                continue
            width = max(map(len, recipe['pattern']))
            grid = tuple(tuple(json.dumps(recipe['key'].get(cell)) for cell in row.ljust(width))
                         for row in recipe['pattern'])
            grids.setdefault(grid, []).append(path.stem)
        ours = {f'{material}_{piece}' for material in MATERIALS for piece in PIECES}
        for names in grids.values():
            if ours & set(names):
                self.assertEqual(len(names), 1, names)

    def test_every_armour_item_has_a_worn_look_for_its_slot(self):
        seen = 0
        for path in (DATA / 'sunrise/item').glob('*.json'):
            worn = read(path).get('components', {}).get('minecraft:equippable')
            if not worn or worn['slot'] not in ('head', 'chest', 'legs', 'feet'):
                continue
            namespace, asset = worn['asset_id'].split(':')
            layers = read(ROOT / 'assets' / namespace / 'equipment' / f'{asset}.json')['layers']
            layer = 'humanoid_leggings' if worn['slot'] == 'legs' else 'humanoid'
            self.assertTrue(layers.get(layer), path.stem)
            for entry in layers[layer]:
                space, texture = entry['texture'].split(':')
                if space != 'minecraft':
                    file = ROOT / 'assets' / space / 'textures/entity/equipment' / layer / f'{texture}.png'
                    self.assertTrue(file.is_file(), f'{path.stem}: {file}')
            seen += 1
        self.assertGreaterEqual(seen, 16)

    def test_material_armour_is_repairable_with_its_material(self):
        for material in ('steel', 'plasteel', 'uranium', 'jade'):
            for piece in ('helmet', 'chestplate', 'leggings', 'boots'):
                components = read(DATA / 'sunrise/item' / f'{material}_{piece}.json')['components']
                self.assertEqual(components['minecraft:repairable'], {'items': f'{NS}:{material}'})


if __name__ == '__main__':
    unittest.main()
