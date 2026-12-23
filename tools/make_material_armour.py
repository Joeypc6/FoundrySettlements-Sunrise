"""Generate material armour icons using runtime iron textures."""
import json
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / 'assets/foundry_settlements'
MATERIAL_TINTS: dict[str, int] = {
    path.stem: int(json.loads(path.read_text(encoding='utf-8'))['tint'], 16)
    for path in sorted((ROOT / 'data/foundry_settlements/foundry_armour_sets').glob('*.json'))
}

KINDS = ('helmet', 'chestplate', 'leggings', 'boots')
ACCENTS = {
    'plasteel': {'helmet': ((5, 4), (6, 5), (7, 6)), 'chestplate': ((6, 6), (7, 7), (8, 8)), 'leggings': ((5, 3), (6, 4), (7, 5)), 'boots': ((4, 5), (5, 6), (4, 7))},
    'uranium': {'helmet': ((4, 5), (11, 6), (4, 9)), 'chestplate': ((2, 3), (13, 4), (4, 10)), 'leggings': ((4, 4), (11, 5), (4, 10)), 'boots': ((4, 4), (10, 6), (4, 10))},
    'jade': {'helmet': ((6, 4), (7, 5), (8, 6)), 'chestplate': ((6, 7), (7, 8), (8, 9)), 'leggings': ((5, 4), (6, 5), (5, 6)), 'boots': ((4, 6), (5, 7), (4, 8))},
}
ACCENT_COLORS = {'plasteel': (239, 246, 247, 255), 'uranium': (191, 215, 170, 255), 'jade': (157, 226, 178, 255)}


def write_icons():
    for material, tint in MATERIAL_TINTS.items():
        for kind in KINDS:
            name = f'{material}_{kind}'
            item = ASSETS / 'items' / f'{name}.json'
            model = ASSETS / 'models/item' / f'{name}.json'
            old_icon = ASSETS / 'textures/item' / f'{name}.png'
            overlay = ASSETS / 'textures/item' / f'{name}_accent.png'
            textures = {'layer0': f'minecraft:item/iron_{kind}'}
            tints = [{'type': 'minecraft:constant', 'value': tint}]
            if material in ACCENTS:
                image = Image.new('RGBA', (16, 16))
                for point in ACCENTS[material][kind]:
                    image.putpixel(point, ACCENT_COLORS[material])
                overlay.parent.mkdir(parents=True, exist_ok=True)
                image.save(overlay)
                textures['layer1'] = f'foundry_settlements:item/{name}_accent'
                tints.append({'type': 'minecraft:constant', 'value': 0xFFFFFF})
            item.parent.mkdir(parents=True, exist_ok=True)
            model.parent.mkdir(parents=True, exist_ok=True)
            item.write_text(json.dumps({'model': {'type': 'minecraft:model', 'model': f'foundry_settlements:item/{name}', 'tints': tints}}, indent=2) + '\n', newline='\n')
            model.write_text(json.dumps({'parent': 'minecraft:item/generated', 'textures': textures}, indent=2) + '\n', newline='\n')
            old_icon.unlink(missing_ok=True)


if __name__ == '__main__':
    write_icons()
