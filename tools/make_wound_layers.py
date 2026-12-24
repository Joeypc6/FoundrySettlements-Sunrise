"""Wound overlays (#220-#224): every sprite the wound layers draw, one sprite pixel to one model texel.

Decals sit on whole texels of a body part. A decal's canvas is 2x2 (tiny: fingers, nose, eyes), 3x4 (small: limbs)
or 6x6 (large: torso); a bleeding one has rows for the run of blood under it, a halo two texels more all round.
Frost and bandage are 16x16 tiles wrapped round a part: their first and last rows are the ragged or hemmed ends.
Colours come from limbs.png, limbs_gore.png and ice_box_frost.png. Safe to run again: same bytes.
It also writes src/engine/wound_runs.rs, the texels of every run of blood, so a drop leaves one that shows.
The contact sheets are drawn by tools/render_injuries.py."""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'assets/foundry_settlements/textures/entity/citizen/wounds'
RUNS = ROOT / 'src/engine/wound_runs.rs'

GASH, BLOOD, RAW, FLESH = (90, 16, 16), (110, 20, 20), (150, 40, 40), (180, 68, 60)
BLISTER = (214, 120, 98)
CHAR, SOOT, SCORCH, SINGE = (46, 42, 40), (66, 60, 56), (86, 58, 34), (122, 82, 48)
LINEN, WEAVE, HEM = (232, 222, 196), (212, 200, 170), (190, 176, 140)
FRAY = (164, 140, 104)
SCAR_LIT, SCAR_DIM = (222, 170, 150), (158, 104, 90)

CUT = {'1': GASH, '2': FLESH, '3': RAW}
BLEED = {'1': GASH, '2': FLESH, '3': RAW, '4': BLOOD}
TEAR = {'1': CHAR, '2': FRAY, '3': SOOT}
STAIN = {'1': (74, 12, 12), '2': BLOOD, '3': RAW}
BURN = {'1': FLESH, '2': BLISTER, '3': RAW}
DEEP_BURN = {'1': RAW, '2': SOOT, '3': CHAR, '4': BLOOD}
SINGED = {'1': SINGE, '2': SCORCH, '3': CHAR}
CHARRED = {'1': SCORCH, '2': CHAR, '3': RAW}
SCAR = {'1': SCAR_LIT, '2': SCAR_DIM}
# Without gore a burn only tints the skin, which shows through.
FAINT_BURN = {'1': (*SCAR_DIM, 88), '2': (*SCAR_LIT, 70), '3': (*SCAR_DIM, 120)}

DECALS = {
    'cut_skin': (CUT, {
        'tiny': ['1. 21'],
        'small': ['..1 .12 12. ...', '1.. 21. .21 ...', '... 11. .21 ...'],
        'large': ['...... ....1. ...12. ..12.. .12... ......', '1..... 21.... .21... ..21.. ...21. ......', '...... ...... 111... .2111. ...22. ......'],
    }),
    'cut_deep': (CUT, {
        'tiny': ['13 31'],
        'small': ['..1 .13 132 12.', '1.. 31. 231 .21', '11. 331 133 .22'],
        'large': ['....11 ...132 ..1332 .1332. 1332.. 22....', '11.... 231... 2331.. .2331. ..2331 ....22', '...... 11.... 13311. .23331 ..2222 ......'],
    }),
    'cut_cloth': (TEAR, {
        'tiny': ['1. 21'],
        'small': ['..1 .12 12. ...', '1.. 21. .21 ...', '... 11. .21 ...'],
        'large': ['...... ....1. ...12. ..12.. .12... ......', '1..... 21.... .21... ..21.. ...21. ......', '...... ...... 111... .2111. ...22. ......'],
    }),
    'cut_cloth_deep': (TEAR, {
        'tiny': ['12 11'],
        'small': ['..1 .13 132 12.', '1.. 31. 231 .21', '11. 331 133 .22'],
        'large': ['....11 ...132 ..1132 .1132. 1132.. 22....', '11.... 231... 2311.. .2311. ..2311 ....22', '...... 11.... 13111. .21131 ..2222 ......'],
    }),
    'burn_skin': (BURN, {
        'tiny': ['21 13'],
        'small': ['.2. 211 113 .3.', '21. 113 .13 ...', '... .21 211 13.'],
        'large': ['...... ..211. .21113 .11133 ..133. ......', '.21... 21113. 11133. .133.. ...... ......', '...... ...... ..2211 .21113 211133 .333..'],
    }),
    'burn_deep': (DEEP_BURN, {
        'tiny': ['12 23'],
        'small': ['.1. 122 233 .4.', '12. 233 124 .4.', '.12 123 232 14.'],
        'large': ['..11.. .1221. 122332 123324 .2332. ..44..', '.111.. 122231 123332 .23324 ..244. ......', '...11. .11221 123321 122334 .2324. ..44..'],
    }),
    'burn_cloth': (SINGED, {
        'tiny': ['12 21'],
        'small': ['.1. 122 121 .1.', '12. 221 .1. ...', '... .12 122 11.'],
        'large': ['...... ..112. .12221 .12321 ..122. ......', '.112.. 12221. 12322. .122.. ...... ......', '...... ...... ..1122 .12232 112221 .122..'],
    }),
    'burn_cloth_deep': (CHARRED, {
        'tiny': ['12 22'],
        'small': ['.1. 122 232 .1.', '12. 232 122 .1.', '.12 122 232 12.'],
        'large': ['..11.. .1221. 122322 123321 .2222. ..11..', '.111.. 122221 123322 .22321 ..121. ......', '...11. .11221 122322 122321 .2221. ..11..'],
    }),
    'scar_cut': (SCAR, {
        'tiny': ['1. 21'],
        'small': ['..1 .12 12. ...', '1.. 21. .21 ...', '... 11. .21 ...'],
        'large': ['...... ....1. ...12. ..12.. .12... ......', '1..... 21.... .21... ..21.. ...21. ......', '...... ...... 111... .2111. ...22. ......'],
    }),
    'scar_burn': (SCAR, {
        'tiny': ['11 12'],
        'small': ['.1. 112 122 .2.', '11. 112 .22 ...', '... .11 112 22.'],
        'large': ['...... ..111. .11112 .11222 ..222. ......', '.111.. 11112. 11222. .222.. ...... ......', '...... ...... ..1111 .11112 111222 .222..'],
    }),
    'stain': (STAIN, {
        'tiny': ['32 .3'],
        'small': ['... 33. 322 .23', '.33 322 .23 ...', '... .33 223 33.'],
        'large': ['...... .33... 3223.. .32223 ..33.. ......', '...... ..333. .32223 3223.. .33... ......', '...... .333.. 32223. .3223. ...33. ......'],
    }),
    # The run of blood starts at the low end of the cut and reaches past the canvas.
    'bleed_skin': (BLEED, {
        'tiny': ['1. 21 .4 .4'],
        'small': ['..1 .12 12. 4.. 4.. 4.. ...', '1.. 21. .21 ..4 ..4 ..4 ...', '... 11. .21 .4. .4. ... ...'],
        'large': ['...... ....1. ...12. ..12.. .12.4. .4..4. .4.... .4.... .4.... ......',
                  '1..... 21.... .21... ..21.. .4.21. .4..4. ....4. ....4. ....4. ......',
                  '...... ...... 111... .2111. .4.22. .4.4.. .4.4.. ...4.. ...4.. ......'],
    }),
    'bleed_deep': (BLEED, {
        'tiny': ['13 31 44 4.'],
        'small': ['..1 .13 132 124 4.4 4.. 4..', '1.. 31. 231 421 4.4 ..4 ..4', '11. 331 133 422 4.4 4.. ...'],
        'large': ['....11 ...132 ..1332 .13324 13324. 44.44. 4..4.. 4..4.. 4..... 4.....',
                  '11.... 231... 2331.. 42331. 4.2331 4..444 ...4.4 .....4 .....4 ......',
                  '...... 11.... 13311. .23331 .42222 .4.4.4 .4.4.. .4.4.. .4.... ......'],
    }),
    'bleed_cloth': (STAIN, {
        'tiny': ['21 32 .3 ..'],
        'small': ['.32 321 212 323 .2. .3. ...', '23. 123 212 323 .2. .3. ...', '... 332 211 323 .2. .3. ...'],
        'large': ['...... ...332 ..3212 .32123 32123. .3223. ..32.. ..3... ...... ......',
                  '2..... 1233.. 32123. .32123 ..3223 ...23. ...3.. ...... ...... ......',
                  '...... .333.. 222233 321112 .32223 ..323. ..32.. ...3.. ...... ......'],
    }),
    'bleed_cloth_deep': (STAIN, {
        'tiny': ['21 12 23 3.'],
        'small': ['321 212 122 223 323 .2. .3.', '123 212 221 322 323 .2. .3.', '.23 212 112 223 32. .2. .3.'],
        'large': ['..3321 .32112 321122 211223 122233 222322 32.32. 3..3.. ...3.. ......',
                  '1233.. 21123. 221123 322112 332221 .22322 .3..23 ...... ...... ......',
                  '.3333. 322223 211112 221122 322223 .32323 .3.23. ...3.. ...... ......'],
    }),
}

CANVAS = {'tiny': (2, 2), 'small': (3, 4), 'large': (6, 6)}
RUN = {'tiny': 2, 'small': 3, 'large': 4}
HALO = 2


def paint(rows, colours):
    im = Image.new('RGBA', (len(rows[0]), len(rows)))
    for y, row in enumerate(rows):
        assert len(row) == len(rows[0]), rows
        for x, key in enumerate(row):
            if key != '.':
                tone = colours[key]
                im.putpixel((x, y), tone if len(tone) == 4 else (*tone, 255))
    return im


def halo(size, severe, gore=True):
    """Inflamed skin: angry red round the wound, paler where it spreads, over what the skin shows; without gore one faint, smaller tone."""
    w, h = (v + 2 * HALO for v in CANVAS[size])
    near, spread = ((178, 40, 40, 185), (206, 76, 62, 150)) if severe else ((200, 80, 68, 130), (214, 118, 100, 95))
    core, reach = (0.7, 1.0) if severe else (0.42, 0.74)
    if not gore:
        near, spread = ((*SCAR_DIM, 96), (*SCAR_LIT, 64)) if severe else ((*SCAR_DIM, 64), (*SCAR_LIT, 48))
        core, reach = (0.5, 0.8) if severe else (0.3, 0.62)
    im = Image.new('RGBA', (w, h))
    for y in range(h):
        for x in range(w):
            far = (((x + 0.5 - w / 2) / (w / 2)) ** 2 + ((y + 0.5 - h / 2) / (h / 2)) ** 2) ** 0.5
            if far <= reach:
                im.putpixel((x, y), near if far <= core else spread)
    return im


FROST_ROWS = [
    '..1....1...1....',
    '1111.111.1111.11',
    '2222222222222222',
    '2222233222222222',
    '2222223222222322',
    '3222222222223322',
    '2222222222222222',
    '2223322222222222',
    '2222322222332222',
    '2222222222232222',
    '2222222322222223',
    '2322222332222222',
    '2332222222222222',
    '2222222222222222',
    '22.2222.222.2222',
    '.2...2...2...2..',
]


def frost(severe):
    tones = {'1': (214, 232, 240, 225), '2': (86, 72, 112, 235), '3': (58, 52, 74, 240)} if severe else {'1': (244, 252, 255, 215), '2': (198, 220, 232, 205), '3': (160, 194, 216, 210)}
    im = Image.new('RGBA', (16, 16))
    for y, row in enumerate(FROST_ROWS):
        for x, key in enumerate(row):
            if key != '.':
                im.putpixel((x, y), tones[key])
    return im


def bandage():
    im = Image.new('RGBA', (16, 16))
    for y in range(16):
        for x in range(16):
            step = (y + x // 4) % 4
            tone = HEM if y == 15 or step == 0 else WEAVE if step == 3 else LINEN
            im.putpixel((x, y), (*tone, 255))
    return im


def sprites():
    out = {}
    for name, (colours, sizes) in DECALS.items():
        for size, shapes in sizes.items():
            w, h = CANVAS[size]
            for i, shape in enumerate(shapes):
                im = paint(shape.split(), colours)
                assert im.size == (w, h + (RUN[size] if name.startswith('bleed') else 0)), (name, size, i, im.size)
                out[f'{name}_{size}_{i}'] = im
    for size, shapes in DECALS['burn_skin'][1].items():
        for i, shape in enumerate(shapes):
            out[f'burn_faint_{size}_{i}'] = paint(shape.split(), FAINT_BURN)
    for size in CANVAS:
        out[f'infection_mild_{size}'] = halo(size, False)
        out[f'infection_severe_{size}'] = halo(size, True)
        out[f'infection_faint_mild_{size}'] = halo(size, False, gore=False)
        out[f'infection_faint_severe_{size}'] = halo(size, True, gore=False)
    out['frost_mild'], out['frost_severe'], out['bandage'] = frost(False), frost(True), bandage()
    out['pad'] = paint(['1112', '1223'], {'1': LINEN, '2': WEAVE, '3': HEM})
    return out


def runs(made):
    """The texels of each run of blood as Rust: a byte a row, the lowest bit its first column."""
    lines = ['//! Made by `tools/make_wound_layers.py`: the texels each run of blood fills, a byte a row, the lowest bit its first column.', '',
             '#[rustfmt::skip]', 'pub(super) const RUNS: &[(&str, &[u8])] = &[']
    for name, im in sorted(made.items()):
        if name.startswith('bleed'):
            rows = [sum(1 << x for x in range(im.width) if im.getpixel((x, y))[3]) for y in range(im.height)]
            lines.append(f'    ("{name}", &{rows}),')
    return '\n'.join([*lines, '];', ''])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    made = sprites()
    for old in OUT.glob('*.png'):
        if old.stem not in made:
            old.unlink()
    for name, im in made.items():
        im.save(OUT / f'{name}.png')
    RUNS.write_bytes(runs(made).encode())
    print(f'{len(made)} sprites')


if __name__ == '__main__':
    main()
