"""Redraw the wound shape reference as small, flat, transparent pixel decals."""
from pathlib import Path
from PIL import Image, ImageDraw
import sys

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'assets/foundry_settlements/textures/entity/citizen/wounds'
PATTERNS = {
    'frost_mild': (['..11....', '.1221...', '122221..', '.1221...', '..11....'], [(126, 132, 145), (190, 205, 205)]),
    'frost_severe': (['..11....', '.1221...', '122221..', '.1221...', '..11....'], [(157, 177, 181), (83, 76, 91)]),
    'cut': (['...12...', '..12....', '.12.....', '12......'], [(83, 45, 48), (164, 111, 104)]),
    'burn_mild': (['.111....', '12221...', '1221....', '.11.....'], [(158, 105, 91), (121, 73, 66)]),
    'burn_severe': (['..111...', '.12221..', '123321..', '.12221..', '..111...'], [(146, 96, 81), (99, 70, 61), (63, 57, 55)]),
    'infection_mild': (['.111....', '12221...', '12221...', '.111....'], [(171, 120, 111), (151, 91, 87)]),
    'infection_severe': (['..111...', '.12221..', '123321..', '.12221..', '..111...'], [(171, 120, 111), (151, 91, 87), (113, 69, 70)]),
    'bleeding': (['..1.....', '.121....', '..1.....', '...1....', '...1....'], [(93, 47, 47), (139, 65, 59)]),
    'bandage': (['11111...', '12221...', '12221...', '11111...'], [(147, 134, 113), (211, 202, 183)]),
}


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, (rows, colors) in PATTERNS.items():
        im = Image.new('RGBA', (8, 8))
        for y, row in enumerate(rows):
            for x, value in enumerate(row):
                if value != '.':
                    im.putpixel((x, y), (*colors[int(value) - 1], 255))
        im.save(OUT / f'{name}.png')

    if len(sys.argv) > 1:
        sheet = Image.new('RGB', (850, 500), (211, 205, 193))
        draw = ImageDraw.Draw(sheet)
        for i, name in enumerate(PATTERNS):
            x, y = 20 + (i % 5) * 165, 25 + (i // 5) * 145
            im = Image.open(OUT / f'{name}.png')
            sheet.paste(im, (x, y), im)
            large = im.resize((96, 96), Image.Resampling.NEAREST)
            sheet.paste(large, (x + 15, y), large)
            draw.text((x, y + 100), name, fill=(40, 35, 32))
        for i, name in enumerate(('shirt', 'trousers', 'jacket')):
            box = (4, 20, 8, 32) if name == 'trousers' else (20, 20, 28, 32)
            im = Image.open(OUT.parent / f'garment_{name}.png').crop(box)
            x = 30 + i * 160
            sheet.paste(im, (x, 325), im)
            large = im.resize((64, 96), Image.Resampling.NEAREST)
            sheet.paste(large, (x + 20, 325), large)
            draw.text((x, 425), name, fill=(40, 35, 32))
        sheet.save(sys.argv[1])


if __name__ == '__main__':
    main()
