"""Generate material equipment references and original transparent accent layers."""
import json
from pathlib import Path

from PIL import Image
from make_material_armour import MATERIAL_TINTS

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / 'assets/foundry_settlements'
ACCENTS = {
    'steel': ((172, 186, 198), {'humanoid': [(9, 10), (14, 10)], 'humanoid_leggings': []}),
    'plasteel': ((239, 246, 246), {'humanoid': [(10, 9), (11, 10), (12, 11), (22, 21), (23, 22), (24, 23)], 'humanoid_leggings': [(5, 21), (6, 22), (7, 23)]}),
    'uranium': ((184, 211, 165), {'humanoid': [(8, 10), (15, 11), (20, 22), (27, 23)], 'humanoid_leggings': [(4, 22), (7, 24)]}),
    'jade': ((170, 232, 192), {'humanoid': [(9, 9), (10, 10), (11, 9), (22, 22), (23, 23), (22, 24)], 'humanoid_leggings': [(5, 22), (6, 23), (5, 24)]}),
}
KINDS = ('helmet', 'chestplate', 'leggings', 'boots')


def main():
    for material, tint in MATERIAL_TINTS.items():
        accent = ACCENTS.get(material)
        layers = {}
        for slot in ('humanoid', 'humanoid_leggings'):
            entries = [{'texture': 'minecraft:iron', 'dyeable': {'color_when_undyed': tint}}]
            if accent and accent[1][slot]:
                image = Image.new('RGBA', (64, 32))
                for point in accent[1][slot]:
                    image.putpixel(point, (*accent[0], 255))
                path = ASSETS / 'textures/entity/equipment' / slot / f'{material}_accent.png'
                path.parent.mkdir(parents=True, exist_ok=True)
                image.save(path)
                entries.append({'texture': f'foundry_settlements:{material}_accent'})
            layers[slot] = entries
        document = json.dumps({'layers': layers}, indent=2) + '\n'
        for name in (material, *(f'{material}_{kind}' for kind in KINDS)):
            path = ASSETS / 'equipment' / f'{name}.json'
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(document, encoding='utf-8', newline='\n')


if __name__ == '__main__':
    main()
