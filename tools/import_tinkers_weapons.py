"""Reproduce the approved Tinkers' Construct weapon and bow textures from its JAR."""

import argparse
import io
import json
from pathlib import Path
from zipfile import ZipFile

import numpy as np
from PIL import Image

OUTPUT = Path(__file__).resolve().parents[1] / 'assets/foundry_settlements/textures/item'
MATERIALS = {
    'steel': None,
    'plasteel': ['20343a', '3d5f68', '6b929b', '98bcc3', 'c0dde1', 'e0f3f4', 'ffffff'],
    'uranium': ['141c0e', '26351a', '3d5528', '587a38', '7a9f4c', 'a4c86a', 'd8f2a0'],
    'jade': ['06281c', '0c4a33', '14704c', '209766', '3dbb84', '74dba9', 'c2f7dc'],
    'gold': ['4a2203', '8a4b06', 'c07d10', 'e6ac1c', 'fad64a', 'fdf08a', 'fffbd8'],
}
WEAPONS = {
    'knife': 'dagger', 'gladius': 'sword', 'longsword': 'cleaver',
    'spear': 'javelin', 'axe': 'hand_axe', 'breach_axe': 'broad_axe',
    'mace': 'vein_hammer', 'warhammer': 'sledge_hammer',
}
BOWS = {
    'short_bow': ('_stick', 'grip_stick', 'wood', 'wood'),
    'recurve_bow': ('_metal', 'grip_metal', 'steel', 'wood'),
    'greatbow': ('_metal', 'grip_metal', 'wood', 'steel'),
}


class Importer:
    def __init__(self, jar):
        self.jar = jar
        self.names = set(jar.namelist())
        self.ramps = {name: dict(zip((0, 63, 102, 140, 178, 216, 255),
                       [tuple(int(c[i:i+2], 16) for i in (0, 2, 4)) for c in colors]))
                      for name, colors in MATERIALS.items() if colors is not None}
        self.ramps['steel'] = self.ramp('steel')
        self.ramps['woodr'] = self.ramp('wood')

    def has(self, path):
        return f'assets/tconstruct/textures/{path}.png' in self.names

    def image(self, path):
        return Image.open(io.BytesIO(self.jar.read(f'assets/tconstruct/textures/{path}.png'))).convert('RGBA')

    def ramp(self, material):
        result = {}
        for base in ('item/tool/sword/blade', 'item/tool/cleaver/large/head', 'item/tool/broad_axe/large/blade'):
            colored = f'{base}_tconstruct_{material}'
            if self.has(colored):
                gray = np.asarray(self.image(base))
                color = np.asarray(self.image(colored))
                for source, target in zip(gray.reshape(-1, 4), color.reshape(-1, 4)):
                    if source[3]:
                        result[int(source[0])] = tuple(int(v) for v in target[:3])
        return result

    def colour(self, image, material):
        ramp = self.ramps[material]
        keys = np.array(sorted(ramp))
        pixels = np.asarray(image).copy()
        values = np.array([ramp[k] for k in keys], float)
        gray = pixels[..., :3].mean(2)
        for channel in range(3):
            pixels[..., channel] = np.interp(gray, keys, values[:, channel]).round()
        return Image.fromarray(pixels, 'RGBA')

    def part(self, texture, material):
        if material not in ('wood', 'string') and self.has(f'{texture}_tconstruct_{material}'):
            return self.image(f'{texture}_tconstruct_{material}')
        if material == 'wood':
            for suffix in ('_tconstruct_wood', '_tconstruct_treated_wood', '_stick'):
                if self.has(texture + suffix):
                    return self.image(texture + suffix)
        if material == 'string':
            return self.image(texture)
        return self.colour(self.image(texture), material)

    def tool(self, name, material):
        model = json.loads(self.jar.read(f'assets/tconstruct/models/item/{name}.json'))
        grips = ('crossguard',) if name == 'dagger' else ('handle', 'grip', 'limb_bottom', 'limb_top', 'body')
        out = None
        for part in model['parts']:
            name = part['name']
            texture = model['textures'][name].split(':')[1]
            image = self.part(texture, 'string' if name == 'bowstring' else 'wood' if name in grips else material)
            if out is None:
                out = Image.new('RGBA', image.size)
            out.alpha_composite(image)
        return out

    def ikwa(self, material):
        out = self.image('item/tool/pickaxe/handle_tconstruct_wood').copy()
        blade = np.asarray(self.part('item/tool/sword/blade', material)).copy()
        yy, xx = np.mgrid[:16, :16]
        blade[(xx - yy) < 1] = 0
        out.alpha_composite(Image.fromarray(blade, 'RGBA'))
        return out

    def club(self, material):
        base = 'item/tool/cleaver/'
        out = self.image(base + 'handle_tconstruct_wood').copy()
        out.alpha_composite(self.image(base + 'head_tconstruct_wood'))
        for name in ('shield', 'guard'):
            out.alpha_composite(self.part(base + name, material))
        return out

    def bow(self, variant, grip, grip_material, limb_material, frame):
        base = 'item/tool/longbow/'
        out = None
        for name in ('limb_bottom', 'limb_top', 'bowstring', 'grip'):
            texture = base + name + ('' if name == 'grip' else frame)
            if name.startswith('limb'):
                image = self.colour(self.image(texture + variant), 'woodr' if limb_material == 'wood' else limb_material)
            elif name == 'grip':
                image = self.colour(self.image(base + grip), 'woodr' if grip_material == 'wood' else grip_material)
            else:
                image = self.image(texture)
            if out is None:
                out = Image.new('RGBA', image.size)
            out.alpha_composite(image)
        if frame and self.has(base + 'arrow' + frame):
            out.alpha_composite(self.image(base + 'arrow' + frame))
        return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('jar', type=Path, help='TConstruct 1.20.1-3.12.1.231 JAR')
    args = parser.parse_args()
    with ZipFile(args.jar) as jar:
        importer = Importer(jar)
        for material in MATERIALS:
            for name, source in WEAPONS.items():
                importer.tool(source, material).save(OUTPUT / f'{material}_{name}.png')
            for name in ('ikwa', 'club'):
                getattr(importer, name)(material).save(OUTPUT / f'{material}_{name}.png')
        for name, params in BOWS.items():
            for index, frame in enumerate(('', '_1', '_2', '_3')):
                suffix = '' if index == 0 else f'_pulling_{index - 1}'
                importer.bow(*params, frame).save(OUTPUT / f'{name}{suffix}.png')
    print('Wrote 50 melee textures and 12 bow frames')


if __name__ == '__main__':
    main()
