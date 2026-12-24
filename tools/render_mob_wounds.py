"""Contact sheets of the wounds on every mob, adult and young, at 8x: docs/art/injury-mobs-*.png.

python tools/render_mob_wounds.py <dir>    <dir> as for render_injuries.py

A row a body: bare, then mild cuts, wounds, dressings and frost, each from its left and from its right. All eight marks
a mob can show lie on the parts that are hard to place: eyes, ears, nose, a leg and its foot. Safe to run again: same bytes."""
import numpy as np

import render_injuries as R
from mob_marks import BARE, plan, unit
from render_injuries import Beast, Canvas, Sheet, models, wound

SHEETS = {
    'farm': ('cow', 'mooshroom', 'pig', 'sheep', 'goat', 'chicken', 'rabbit'),
    'wild': ('wolf', 'fox', 'cat', 'ocelot', 'polar_bear', 'panda', 'turtle', 'armadillo', 'parrot'),
    'large': ('hoglin', 'zoglin', 'ravager', 'sniffer', 'strider', 'creeper', 'spider', 'cave_spider'),
    'mounts': ('horse', 'donkey', 'mule', 'zombie_horse', 'skeleton_horse', 'llama', 'trader_llama', 'camel'),
    'undead': ('zombie', 'husk', 'drowned', 'giant', 'skeleton', 'stray', 'bogged', 'parched', 'wither_skeleton', 'zombie_villager', 'zombified_piglin'),
    'folk': ('piglin', 'piglin_brute', 'enderman', 'iron_golem', 'villager', 'wandering_trader', 'witch', 'pillager', 'vindicator', 'evoker', 'illusioner'),
}
# In this order, as many as the kind has and a mob can show; the left leg or arm in front shows them best.
WANTED = ('left_eye', 'right_eye', 'left_sensor', 'right_sensor', 'left_ear', 'right_ear', 'nose', 'beak', 'front_left_leg', 'left_leg', 'leg_1',
          'front_left_foot', 'left_foot', 'torso', 'front_right_foot', 'left_arm', 'right_foot', 'leg_2', 'right_hand', 'jaw')
LOOKS = (('mild cuts', 'cut', False, False), ('wounds', 'cut', True, False), ('dressings', 'cut', True, True), ('frost', 'frost', True, False))
TURNS = (('its left', (38, 16)), ('its right', (-38, 16)))
SIDES = (('its left', (85, 0)), ('its right', (-85, 0)))
# Only the back of a chicken's legs is painted; folded arms and pockets leave a torso mark no room but on the back.
BEHIND = {kind: (('behind', (150, 16)),) for kind in ('chicken', 'wandering_trader', 'witch')}


def seed(body, part, nth):
    """Of the sixteen places of a part one that faces the camera, else the one of `nth`."""
    places = [body.place(part, n) for n in range(16)]
    normals = [found[1].turn() @ unit(found[4].grid.axis, found[4].grid.sign) for found in places if found]
    # The side of a trunk where the arms leave some of it free, else the front.
    ways = ([n for n, v in enumerate(normals) if v[0] > 0.5] if part == 'torso' else []) + [n for n, v in enumerate(normals) if v[2] < -0.5]
    return ways[0] if ways else 3 * nth & 15


def middle(part, up=(np.eye(3), np.zeros(3))):
    """How high the model's middle is, and how often it is as large as its texels."""
    ys, scale = [], 1.0

    def walk(part, up):
        nonlocal scale
        m, t = here = part.move(up)
        scale = max(scale, np.linalg.norm(m[:, 0]))
        ys.extend((m @ np.array(p) + t)[1] for quad in part.quads for p in quad[0])
        for child in part.children:
            walk(child, here)

    walk(part, up)
    return (min(ys) + max(ys)) / 2, scale


def picture(beast, turn):
    for _, model, _ in beast.layers:
        for name in beast.body.hidden():
            if model.find(name):
                model.find(name).shown = False
    # A giant is a zombie six times as large.
    high, scale = middle(beast.model)
    canvas = Canvas((900, 760), 8 / scale, np.array((0.0, high)), turn, R.LIGHT)
    beast.draw(canvas)
    return canvas


def row(sheet, kind, young, bare):
    shots = [('', Beast(kind, (), True, young, bare), TURNS[0][1])]
    parts = [p for p in WANTED if p in plan(kind)][:int(R.MAX_MARKS)]
    body, turns = R.mob(kind, young, bare), TURNS + BEHIND.get(kind, ())
    for word, what, severe, tended in LOOKS:
        marks = [wound(p, what, severe, tended, seed(body, p, i)) for i, p in enumerate(parts)]
        shots += [(f'{word}, {side}', Beast(kind, marks, True, young, bare), turn) for side, turn in turns]
    name = f'{"young " if young else ""}{kind.replace("_", " ")}'
    if kind == 'sheep':
        name += ', shorn' if bare else ', in wool'
    if kind == 'cat' and bare:
        name += ', Persian'
    lay(sheet, name, shots)


def lay(sheet, name, shots):
    drawn = [(word, picture(beast, turn)) for word, beast, turn in shots]
    # Cut to the largest of the row.
    ys = np.concatenate([np.nonzero(np.isfinite(c.depth).any(1))[0] for _, c in drawn])
    assert ys.min() > 0 and ys.max() < 759, name
    sheet.title(name)
    for word, canvas in drawn:
        xs = np.nonzero(np.isfinite(canvas.depth).any(0))[0]
        assert xs.min() > 0 and xs.max() < 899, name
        sheet.add(canvas.picture().crop((int(xs.min()) - 6, int(ys.min()) - 6, int(xs.max()) + 7, int(ys.max()) + 7)), word or 'before')
    sheet.newline()


def folded(sheet, kind):
    """The crossed arms, their hands and the trunk behind them."""
    body = R.mob(kind, False, False)
    body.crossed = True
    marks = lambda what, severe, tended: [wound(p, what, severe, tended, seed(body, p, i)) for i, p in enumerate(('left_arm', 'right_arm', 'left_hand', 'right_hand', 'torso', 'neck'))]
    lay(sheet, f'{kind}, arms folded', [('', Beast(kind), TURNS[0][1])] + [(f'{word}, {side}', Beast(kind, marks(*look)), turn) for word, *look in LOOKS for side, turn in TURNS])
    body.crossed = False


def beside(sheet, kind):
    """A coat seen from the side: nothing stands out before its opening."""
    shots = [('', Beast(kind), SIDES[0][1])]
    for word, what, severe, tended in LOOKS:
        marks = [wound('torso', what, severe, tended, n) for n in ((0, 5, 10) if what == 'cut' else (0,))]
        shots += [(f'{word}, {side}', Beast(kind, marks), turn) for side, turn in SIDES]
    lay(sheet, f'{kind}, from the side', shots)


def soaked(sheet, kind, seeds):
    """Blood through the band round an open coat, over a wound on the shirt and on the coat, and the clean band without gore."""
    shots = []
    for nth in seeds:
        side = 25 if R.mob(kind, False, False).place('torso', nth)[4].grid.sign < 0 else 155
        for word, what, gore in (('bleed', 'bleed', True), ('severe cut', 'cut', True), ('gore off', 'bleed', False)):
            shots.append((f'seed {nth}, {word}', Beast(kind, [wound('torso', what, True, True, nth)], gore), (side, 8)))
    lay(sheet, f'{kind}, tended trunk', shots)


def facing(body, part, nth):
    """The turn that shows a mark from the side it lies on, a little from behind it."""
    _, cube, _, _, at = body.place(part, nth)
    x, y, z = cube.turn() @ unit(at.grid.axis, at.grid.sign)
    if abs(x) > 0.5:
        return 80 * np.sign(x), 12
    return (60, 40) if y < -0.5 else (110, -30) if y > 0.5 else (150, 16) if z > 0 else (30, 12)


def shared(sheet, kind, young, bare):
    """The parts that have no box of their own, one mark a picture: the neck from two of its sides, a head that is also a neck or a trunk."""
    body = R.mob(kind, young, bare)
    parts = sorted({key[0] for skin in body.skins for key in skin.zones} & set(plan(kind)), key=('head', 'neck', 'torso').index)
    shots = []
    for part in parts:
        turns = [facing(body, part, n) for n in range(16)]
        for nth in sorted({turns.index(t) for t in turns})[:2 if part == 'neck' else 1]:
            for word, *look in (('wound', 'bleed', True, False), ('tended', 'bleed', True, True), ('frost', 'frost', True, False), ('burn', 'burn', True, False)):
                if part == 'neck' or word != 'burn':
                    shots.append((f'{part} {nth}, {word}', Beast(kind, [wound(part, *look, nth)], True, young, bare), turns[nth]))
    if shots:
        lay(sheet, f'{"young " if young else ""}{kind.replace("_", " ")}{" bare" if bare else ""}', shots)


def main():
    assert R.VANILLA and (R.VANILLA / 'entity-models.json').exists(), __doc__
    bodies = models().bodies()
    assert sorted(k for kinds in SHEETS.values() for k in kinds) == sorted({k for k, _, _ in bodies})
    for name, kinds in SHEETS.items():
        sheet = Sheet(2160)
        for kind in kinds:
            for young in [y for k, _, y in bodies if k == kind]:
                for bare in sorted(BARE.get(kind, (False,))):
                    row(sheet, kind, young, bare)
        if name == 'folk':
            folded(sheet, 'evoker')
            beside(sheet, 'pillager')
            soaked(sheet, 'pillager', (1, 3, 15))
            soaked(sheet, 'wandering_trader', (1, 3))
        sheet.save(f'injury-mobs-{name}.png')
    sheet = Sheet(2160)
    for kind, _, young in bodies:
        for bare in sorted(BARE.get(kind, (False,)))[:2 if kind == 'sheep' else 1]:
            shared(sheet, kind, young, bare)
    sheet.save('injury-mobs-necks.png')


if __name__ == '__main__':
    main()
