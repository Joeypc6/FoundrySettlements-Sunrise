"""Draw the original 16x16 colony bow sprites and their three pull stages, and write their models."""

import json
from pathlib import Path

from PIL import Image, ImageDraw

ASSETS = Path(__file__).resolve().parents[1] / 'assets/foundry_settlements'
OUTPUT = ASSETS / 'textures/item'
MODELS = ASSETS / 'models/item'

# Each limb outline is a path from the upper tip, through the grip, to the lower tip.
BOWS = {
    'short_bow': {
        'limb': [(12, 3), (9, 3), (6, 4), (4, 6), (3, 9), (3, 12)],
        'highlight': [(11, 2), (9, 2), (6, 3), (3, 6), (2, 9), (2, 11)],
        'grip': [(4, 5), (5, 6), (6, 7)],
        'wood': '#986437',
        'light': '#d49b54',
        'wrap': '#6c4940',
        'width': 3,
    },
    'recurve_bow': {
        'limb': [(14, 2), (12, 3), (10, 3), (8, 2), (6, 3), (3, 6),
                 (2, 8), (3, 10), (3, 12), (2, 14)],
        'highlight': [(13, 2), (11, 2), (9, 1), (7, 1), (5, 2), (2, 5),
                      (1, 7), (1, 9), (2, 11), (2, 12)],
        'grip': [(3, 4), (4, 5), (5, 6), (6, 7)],
        'wood': '#ba7f49',
        'light': '#efbf7b',
        'wrap': '#365d53',
        'width': 3,
    },
    'greatbow': {
        'limb': [(14, 1), (11, 2), (8, 2), (5, 3), (3, 5), (2, 8),
                 (2, 11), (1, 14)],
        'highlight': [(13, 1), (10, 1), (7, 1), (4, 2), (2, 4), (1, 7),
                      (1, 10), (1, 12)],
        'grip': [(2, 4), (3, 5), (4, 6), (5, 7)],
        'wood': '#77422d',
        'light': '#bd7951',
        'wrap': '#725331',
        'width': 4,
    },
}


def draw_bow(shape, pull):
    sprite = Image.new('RGBA', (16, 16))
    pen = ImageDraw.Draw(sprite)
    limb = list(shape['limb'])
    if pull >= 2:
        limb[0] = (limb[0][0], limb[0][1] + 1)
        limb[-1] = (limb[-1][0] + 1, limb[-1][1])
    upper, lower = limb[0], limb[-1]
    if pull:
        nock = (8 + pull, 8 + pull)
        pen.line([upper, nock, lower], fill='#d6c8ad')
    else:
        pen.line([upper, lower], fill='#d6c8ad')

    pen.line(limb, fill='#3a231c', width=shape['width'])
    pen.line(limb, fill=shape['wood'])
    pen.line(shape['highlight'], fill=shape['light'])
    pen.line(shape['grip'], fill=shape['wrap'], width=2)
    pen.point([upper, lower], fill='#f1d090')

    if pull:
        # The arrow slides back with its nock, while the shaft stays on the aim line.
        tip = (pull, pull)
        pen.line([tip, nock], fill='#6e5f55')
        pen.polygon([tip, (pull + 2, pull + 1), (pull + 1, pull + 2)], fill='#a2b4b2')
        pen.line([(nock[0] - 1, nock[1] - 2), (nock[0] - 1, nock[1] - 1),
                  (nock[0] - 2, nock[1] - 1)], fill='#ede2c8')
    return sprite


def write_model(name, suffix):
    # The base takes vanilla's bow pose in the hand; the pull frames take the base's.
    parent = f'foundry_settlements:item/{name}' if suffix else 'minecraft:item/bow'
    model = {'parent': parent, 'textures': {'layer0': f'foundry_settlements:item/{name}{suffix}'}}
    (MODELS / f'{name}{suffix}.json').write_text(json.dumps(model, indent=2) + '\n', encoding='utf-8', newline='\n')


if __name__ == '__main__':
    for name, shape in BOWS.items():
        for pull in range(4):
            suffix = f'_pulling_{pull - 1}' if pull else ''
            draw_bow(shape, pull).save(OUTPUT / f'{name}{suffix}.png')
            write_model(name, suffix)
