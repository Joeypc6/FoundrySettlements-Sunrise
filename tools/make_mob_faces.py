"""What the game's own skins show of each mob src/engine/mob_wounds.rs marks, adult and young.

python tools/make_mob_faces.py <dir>            writes src/engine/mob_skins.rs and tests/fixtures/mob_boxes.json
python tools/make_mob_faces.py <dir> --check    writes nothing: both must be up to date and every place must be right

<dir> holds the game's own extracted entity-models.json and assets/. Every wound place of every kind is checked against
the skin on all sixteen seeds, each look of a wound by the pixels of its own sprite as it is laid and cut, and the check
itself against the places it must refuse. Safe to run again: same bytes."""
import json
import sys

import numpy as np

from mob_marks import BARE, OFFSET, SIZES, STEP, Body, Placement, plan, rows, share
from mob_models import OVERLAYS, ROOT, Cube, Models, raw_boxes, seen, texels, walk
from render_injuries import frame, layers, sprite
from wound_grid import Grid

TABLE = ROOT / 'src/engine/mob_skins.rs'
BOXES = ROOT / 'tests/fixtures/mob_boxes.json'
ON = {'front': 'Front', 'right': 'Side', 'left': 'Side', 'top': 'Top'}


def bodies(models):
    """(name, body) of all there are: a sheep also under its wool, a cat also without a muzzle."""
    for kind, shape, young in models.bodies():
        for bare in BARE.get(kind, (False,)):
            look = {('sheep', False): ' in wool', ('cat', True): ' persian'}.get((kind, bare), '')
            yield f'{kind}{"_baby" if young else ""}{look}', Body(models, kind, shape, young, bare)


# ---- the table -----------------------------------------------------------------------------------


def plain(value):
    """The shortest text that reads as the same 32-bit number."""
    return float(str(np.float32(value))) + 0.0


def entry(skin):
    quad = lambda at: '[' + ', '.join(str(int(v)) for v in at) + ']'
    pair = lambda marks: '[' + ', '.join(quad(at) for _, at in marks) + ']'
    blank = sorted(b for b in skin.paint.blank if b[0] not in OVERLAYS)
    used = {(c.part, c.nth) for c in skin.shape.parts.values()}
    faces = []
    for (part, nth, axis, sign), face in sorted(skin.paint.faces.items()):
        if (part, nth) in used and not face.all():
            lines = ', '.join(str(sum(1 << i for i, on in enumerate(row) if on)) for row in face)
            faces.append(f'        Face {{ part: "{part}", nth: {nth}, axis: {axis}, sign: {sign}, across: {face.shape[1]}, rows: &[{lines}] }},\n')
    out = f'    Skin {{ layer: "{skin.layer}", eyes: ({ON[skin.eyes[0][0]]}, {pair(skin.eyes)}), ears: {pair(skin.ears)}, horned: {str(skin.horns).lower()},\n'
    if skin.paint.robe:
        part, nth, top = skin.paint.robe
        out += f'        robe: Some(Robe {{ part: "{part}", nth: {nth}, top: {plain(top)} }}),\n'
    else:
        out += '        robe: None,\n'
    out += '        blank: &[' + ', '.join(f'("{part}", {nth})' for part, nth in blank) + '],'
    return out + (' faces: &[\n' + ''.join(faces) + '    ] },\n' if faces else ' faces: &[] },\n')


def table(found):
    skins = {skin.layer: skin for _, body in found for skin in body.skins}
    return ('//! Made by `tools/make_mob_faces.py` from the game\'s models and skins: the eyes, ears and painted texels of each model layer.\n\n'
            'use super::mob_face::{\n    Face,\n    On::{Front, Side, Top},\n    Robe, Skin,\n};\n\n'
            '#[rustfmt::skip]\npub(super) static SKINS: &[Skin] = &[\n' + ''.join(entry(s) for s in skins.values()) + '];\n')


def boxes(found):
    """The boxes the marks of each body lie on and the texels of its eyes, for the tests of mob_wounds.rs."""
    row = lambda values: [plain(v) for v in values]
    out = {}
    for name, body in found:
        cubes, names = [], {}
        for on, cube in body.parts.items():
            box = [cube.skin.layer, cube.part, cube.nth, row(cube.box[0]), row(cube.box[1]), [row(turn) for turn in cube.rest]]
            if box not in cubes:
                cubes.append(box)
            names[on] = cubes.index(box)
        out[name] = {'kind': body.kind, 'woolly': body.woolly, 'eyes': [[list(t) for t in at] for _, at in body.skin.eye_texels], 'names': names, 'boxes': cubes}
    lines = ',\n'.join(f'{json.dumps(name)}: {json.dumps(body, separators=(",", ":"))}' for name, body in out.items())
    return '{\n' + lines + '\n}\n'


# ---- the check -----------------------------------------------------------------------------------


def misses_eye(texels, area, at):
    """Frost lies on `area`, a wound on two texels each way from `at`: both must lie on the eye."""
    in_area = [t for t in texels if area[0] <= t[0] < area[0] + area[2] and area[1] <= t[1] < area[1] + area[3]]
    in_wound = [t for t in texels if 0 <= t[0] - at[0] < 2 and 0 <= t[1] - at[1] < 2]
    wide, high = (min(len({t[i] for t in texels}), 2) for i in (0, 1))
    return len(in_area) < len(texels) or len(in_wound) < min(wide * high, len(texels))


def bare(cube, grid, canvas):
    """Less than half of a wound would lie on painted skin."""
    return share(cube, grid, canvas) < 0.5 * canvas[2] * canvas[3] - 0.01


def overlap(leg, foot):
    return min(leg[1], foot[1]) - max(leg[0], foot[0]) > 1e-3


# Each wound as it is drawn: (kind, severe).
LOOKS = [(kind, severe) for kind in ('cut', 'burn', 'bleed', 'infection') for severe in (False, True)] + [('scar', False), ('burn_scar', True)]


def on_face(grid, points):
    """Points of the part's space as (column, row) of a face."""
    flat = np.array(points, float) - grid.corner
    return np.stack([flat[:, grid.right[0]] * grid.right[1], flat[:, grid.down[0]] * grid.down[1]], 1)


def ink(grid, quads, alpha):
    """The texels of a face with an opaque pixel of a sprite on them, read off the finished quads."""
    out = set()
    for points, uv in quads:
        p, uv = on_face(grid, points), np.array(uv, float)
        lo, size = p[1], np.array([p[0][0] - p[1][0], p[2][1] - p[1][1]])
        for y in range(int(np.floor(lo[1])), int(np.ceil(lo[1] + size[1]))):
            for x in range(int(np.floor(lo[0])), int(np.ceil(lo[0] + size[0]))):
                a, b = (x + 0.5 - lo[0]) / size[0], (y + 0.5 - lo[1]) / size[1]
                if 0 < a < 1 and 0 < b < 1:
                    u, v = uv[1] + a * (uv[0] - uv[1]) + b * (uv[2] - uv[1])
                    if alpha[int(v * alpha.shape[0]), int(u * alpha.shape[1])] > 0:
                        out.add((x, y))
    return out


def buried(body, cube, grid, cells):
    """Those of the texels of a face that lie inside a painted box of another part at rest, a leg's upper end in the body."""
    if not cells:
        return set()
    if not hasattr(body, 'solid'):
        # Boxes with sides painted all over in every skin; a mob's limbs, ears and horns move.
        body.solid, body.where = [], {}
        for skin in body.skins:
            for name, part, move in walk('root', skin.shape.root):
                body.where[skin.layer, name] = move
                for nth, (box, _) in enumerate(raw_boxes(part)):
                    faces = [f for (n, i, *_), f in skin.paint.ever.items() if (n, i) == (name, nth)]
                    if name in ('head', 'body', 'jacket', 'bb_main') and len(faces) == 6 and all(f.all() for f in faces[:4]):
                        body.solid.append((skin.layer, name, nth, box, move))
    turn, at = body.where[cube.skin.layer, cube.part]
    cells = sorted(cells)
    points = np.array([turn @ grid.point((x + 0.5, y + 0.5), 0.1) + at for x, y in cells])
    hidden = np.zeros(len(cells), bool)
    for layer, name, nth, box, (m, t) in body.solid:
        if (layer, name) != (cube.skin.layer, cube.part):
            q = (points - t) @ m
            hidden |= ((q > box[0]) & (q < box[1])).all(1)
    return {c for c, h in zip(cells, hidden) if h}


# The texels of eyes and a nose as a person reads them off the skins, not found by mob_models.py: the side of the
# animal's right and left mark, its texels there, the colour of the first.
SEEN = {
    ('fox_baby', 'right_eye'): ([(1, 2)], '06040e'), ('fox_baby', 'left_eye'): ([(4, 2)], '06040e'),
    ('horse_baby', 'right_eye'): ([(2, 1), (3, 1)], None), ('horse_baby', 'left_eye'): ([(5, 1), (6, 1)], None),
    ('donkey_baby', 'right_eye'): ([(3, 1)], None), ('donkey_baby', 'left_eye'): ([(5, 1)], None),
    ('mule_baby', 'right_eye'): ([(3, 1)], None), ('mule_baby', 'left_eye'): ([(5, 1)], None),
    ('hoglin_baby', 'right_eye'): ([(1, 4), (2, 4), (1, 5), (2, 5)], None), ('hoglin_baby', 'left_eye'): ([(7, 4), (8, 4), (7, 5), (8, 5)], None),
    ('zoglin_baby', 'right_eye'): ([(1, 4), (2, 4), (1, 5), (2, 5)], None), ('zoglin_baby', 'left_eye'): ([(7, 4), (8, 4), (7, 5), (8, 5)], None),
    ('turtle_baby', 'right_eye'): ([(1, 1)], None), ('turtle_baby', 'left_eye'): ([(1, 1)], None),
    ('armadillo_baby', 'right_eye'): ([(2, 0)], None), ('armadillo_baby', 'left_eye'): ([(1, 0)], None),
    ('panda_baby', 'right_eye'): ([(1, 3)], None), ('panda_baby', 'left_eye'): ([(5, 3)], None),
    ('cat', 'nose'): ([(1, 0)], 'be7373'), ('cat_baby', 'nose'): ([(1, 0)], 'be7373'),
    ('cat persian', 'nose'): ([(2, 1)], 'ec8b7a'), ('cat_baby persian', 'nose'): ([(2, 1)], 'ec8b7a'),
}
# Where the renderer starts a mark, worked out by hand in its 32-bit numbers.
STARTS = {('rabbit', 'right_ear', 0): (None, 3), ('rabbit', 'left_ear', 2): (None, 3), ('skeleton_horse_baby', 'jaw', 0): (2, 2)}
# The parts whose marks must show at rest, and what is said of the others.
FIXED, TOUCHES = ('leg', 'foot', 'toe', 'ear', 'eye', 'sensor', 'nose', 'jaw', 'beak'), 'lies against another part at rest'
# A person's trunk is twelve texels high from its neck, and a robe hangs on below it.
TRUNK = {k: 12.0 for k in ('villager', 'zombie_villager', 'wandering_trader', 'witch', 'pillager', 'vindicator', 'evoker', 'illusioner')}


def wrong_with(name, body, part, seed, found):
    """What is wrong with one place, in words: looked up on the finished quads and the sprites' own pixels."""
    out, (_, cube, spot, limb, at) = [], found
    say = lambda text: out.append(f'{name} {part} seed {seed}: {text}, at {tuple(float(v) for v in at.at)}')
    if (cube.part, cube.nth) in cube.skin.paint.blank:
        say('on a box no skin paints')
    if bare(cube, at.grid, at.canvas(bool(limb))):
        say('on bare texels')
    eye = body.skin.eye_texels['left' in part][1] if part.endswith(('eye', 'sensor')) else None
    if eye and misses_eye(eye, at.area, at.at):
        say('off the eye')
    start = STARTS.get((name, part, seed))
    if start and any(want is not None and want != got for want, got in zip(start, at.at)):
        say(f'the renderer starts it at {start}')
    known, colour = SEEN.get((name, part), (None, None))
    if known:
        painted = {'%02x%02x%02x' % tuple(int(v) for v in seen(at.grid, texels(cube.box, cube.faces, at.grid.axis, at.grid.sign, skin))[known[0][1], known[0][0], :3])
                   for skin in body.skin.skins}
        if colour and colour not in painted:
            say(f'no skin has {colour} at {known[0]}')
    covered, ends = body.over(part) is not None, at.area[1] + at.area[3]
    core = at.at[1] + SIZES[at.size][0][1]
    for kind, tended in (('cut', True), ('frost', False)):
        for surface, shape, sprite_name in layers(kind, False, tended, seed, at.size, True):
            if surface != ('skin' if covered else 'cloth') and not body.laid(found, part, shape, frame(shape, at.size), 3):
                say(f'{"a dressing" if tended else "frost"} is cut off whole')
    for kind, severe in LOOKS:
        for surface, shape, sprite_name in layers(kind, severe, False, seed, at.size, True):
            if surface == ('skin' if covered else 'cloth'):
                continue
            alpha, look = sprite(sprite_name)[..., 3], f'{"severe" if severe else "mild"} {kind}'
            quads = body.laid(found, part, shape, frame(shape, at.size), 3)
            cells = ink(at.grid, quads, alpha)
            shown = cells - buried(body, cube, at.grid, cells)
            if 2 * len(shown) < len(cells) or not cells:
                # A head, a trunk and an arm lie against each other at rest and move apart.
                say(f'{look} is hidden' if part.endswith(FIXED) else TOUCHES)
            for texels_of_it in (eye, known):
                under = {(x, y) for x, y in texels_of_it or () if 0 <= x - at.at[0] < 2 and 0 <= y - at.at[1] < 2}
                if texels_of_it and shape != 'halo' and (not under or 2 * len(cells & under) < len(under)):
                    say(f'{look} is transparent on the eye or nose')
            if limb and shape != 'halo' and any(y >= ends and y < core for _, y in cells):
                say(f'{look} leaves its part of the limb')
            if part == 'torso' and name in TRUNK and any(p[1] > TRUNK[name] + 1e-3 for points, _ in quads for p in points):
                say(f'{look} is below the waist')
            if shape == 'run':
                drop = body.drip(found, part, alpha, 3)
                if not drop or drop[0] not in cells or drop[0][1] < max(y for _, y in cells if y + 1 < at.grid.size[1] + 1e-3):
                    say(f'{look} drips from where there is no blood')
                elif abs(drop[1][at.grid.axis] - quads[0][0][0][at.grid.axis]) > 1e-3:
                    say(f'{look} drips from behind the mark')
    return out


def problems(name, body):
    """(what is wrong with the places of the wounds of a body, how many were tried, the parts its model has none of)."""
    out, tried, absent = [], 0, []
    limbs = [p for p in plan(body.kind) if p.endswith(('arm', 'hand', 'finger'))]
    # Who can cross its arms is marked on whichever pair shows.
    for body.crossed, parts in ((True, limbs if body.two_pairs() else []), (False, plan(body.kind))):
        for part in parts:
            on, cube = body.find(part)
            if part == 'tail' and not cube:
                absent.append(f'{name} {part}')
                continue
            for seed in range(16):
                found = body.place(part, seed) if cube else None
                if not found:
                    out.append(f'{name} {part}: no place')
                    break
                tried += 1
                out += wrong_with(name, body, part, seed, found)
                foot = body.place(part[:-3] + 'foot', seed) if found[3] and part.endswith('leg') else None
                if foot and foot[1] is found[1]:
                    (_, a, _, m), (_, b, _, n), (_, y, _, h) = found[4].area, foot[4].area, found[4].canvas(True)
                    if overlap((a, a + m), (b, b + n)) or overlap((y, y + h), (b, b + n)):
                        out.append(f'{name} {part} seed {seed}: on the rows of the foot')
    return out, tried, absent


# Places a judge refused, and why: they were an adult's, scaled to the young head. (side, right area, left area)
REFUSED_EYES = {
    'fox_baby': ((0, 3, 2, 1), (4, 3, 2, 1)), 'horse_baby': ((4, 1, 3, 1), (2, 1, 3, 1)), 'donkey_baby': ((4, 1, 3, 1), (2, 1, 3, 1)),
    'mule_baby': ((4, 1, 3, 1), (2, 1, 3, 1)), 'hoglin_baby': ((0, 4, 1, 1), (9, 4, 1, 1)), 'zoglin_baby': ((0, 4, 1, 1), (9, 4, 1, 1)),
    'turtle_baby': ((2, 1, 1, 1), (0, 1, 1, 1)), 'armadillo_baby': ((2, 1, 2, 1), (0, 1, 2, 1)), 'panda_baby': ((1, 2, 1, 1), (5, 2, 1, 1)),
}
REFUSED_EARS = {'skeleton_horse': ('left_ear', 'right_ear'), 'skeleton_horse_baby': ('left_ear', 'right_ear'), 'zombified_piglin': ('right_ear',), 'zombified_piglin_baby': ('right_ear_r1',)}
# The rows of leg and foot on the three-row front leg of an armadillo.
REFUSED_ROWS = ((0, 3), (1, 3))


class WholeFace(Placement):
    """A run of blood that is cut to the face alone, its wound too."""

    def run(self, limb):
        return [(0, 0, *self.grid.size)]


def refused_places(found):
    """(what it is, body, part, seed, the place, what the check must say): the places and draws of the second round."""
    def moved(name, part, seed, kind=Placement, cube=None, **changes):
        on, own, spot, limb, at = found[name].place(part, seed)
        values = dict(grid=at.grid, at=at.at, size=at.size, area=at.area, mirror=False) | changes
        return name, part, seed, (on, cube or own, spot, limb, kind(**values))

    for name, part in (('fox_baby', 'left_eye'), ('donkey_baby', 'left_eye'), ('mule_baby', 'left_eye'), ('turtle_baby', 'left_eye'),
                       ('armadillo_baby', 'left_eye'), ('panda_baby', 'left_eye'), ('armadillo', 'right_eye'), ('parrot', 'right_eye')):
        yield *moved(name, part, 0), 'mild cut is transparent'
        yield *moved(name, part, 0), 'mild bleed is transparent'
        yield *moved(name, part, 0), 'mild scar is transparent'
    for name in ('fox_baby', 'pig_baby'):
        yield *moved(name, 'front_left_leg', 0, WholeFace), 'bleed leaves its part'
    # The muzzle of the other cats under the skin of a Persian.
    for name in ('cat', 'cat_baby'):
        for part in ('nose', 'jaw'):
            on, cube, *rest = found[name].place(part, 0)
            muzzle = Cube(cube.part, cube.nth, cube.box, cube.rest, cube.faces, cube.paint)
            muzzle.skin = found[f'{name} persian'].skin
            yield f'{name} persian', part, 0, (on, muzzle, *rest), 'on a box no skin paints'
    for name in ('evoker', 'illusioner'):
        skin = found[name].skin
        box, faces = raw_boxes(skin.shape.find('body')[0])[1]
        coat = Cube('body', 1, box, found[name].parts['body'].rest, faces, skin.paint)
        coat.skin = skin
        grid = Grid(*box, 0, 1, (1, 1))
        yield *moved(name, 'torso', 0, cube=coat, grid=grid, at=(0, 14), size='large', area=(0, 0, *grid.size)), 'is below the waist'
    for name in ('witch', 'evoker', 'illusioner'):
        leg = found[name].parts['left_leg']
        grid = Grid(*leg.box, 2, -1, (1, 1))
        yield *moved(name, 'left_leg', 2, cube=leg, grid=grid, at=(0, 2), size='small', area=(0, 0, 4, 9)), 'is hidden'
    leg = found['sniffer_baby'].parts['right_front_leg']
    yield *moved('sniffer_baby', 'front_right_leg', 0, grid=Grid(*leg.box, 0, -1, (1, 1)), at=(1, 1), size='tiny', area=(0, 0, 4, 3)), 'is hidden'
    for (name, part, seed), at in (('rabbit', 'right_ear', 0), (None, 2)), (('rabbit', 'left_ear', 2), (None, 2)), (('skeleton_horse_baby', 'jaw', 0), (2, 1)):
        own = found[name].place(part, seed)[4].at
        yield *moved(name, part, seed, at=tuple(o if a is None else a for a, o in zip(at, own))), 'the renderer starts it'


def refuses(found):
    """What the check would let pass of the places it must refuse, and how many it was shown."""
    out, shown = [], 0
    for name, areas in REFUSED_EYES.items():
        for (_, at), area in zip(found[name].skin.eye_texels, areas):
            shown += 1
            if not misses_eye(at, area, area[:2]):
                out.append(f'{name}: an eye at {area}')
    for name, ears in REFUSED_EARS.items():
        shown += len(ears)
        out += [f'{name}: {ear}' for ear in ears if (ear, 0) not in found[name].skin.paint.blank]
    shown += 1
    if not overlap(*REFUSED_ROWS) or overlap(rows('Any', True, False, 3.0, 0), rows('Foot', True, False, 3.0, 0)):
        out.append('a leg of three rows')
    for name, part, seed, place, why in refused_places(found):
        shown += 1
        if not any(why in text for text in wrong_with(name, found[name], part, seed, place)):
            out.append(f'{name} {part} seed {seed}, which {why}')
    # A drop of a hooded ear that starts on the skin below the hood.
    body, mark = found['wandering_trader'], 2
    place, alpha = body.place('left_ear', 0), sprite('bleed_skin_tiny_0')[..., 3]
    drop = body.drip(place, 'left_ear', alpha, mark)[1]
    shown += 1
    if abs(abs(drop - place[4].grid.corner)[place[4].grid.axis] - (0.5 + OFFSET + STEP * mark)) > 1e-3:
        out.append('a drop of a hooded ear under the hood')
    return out, shown


def main():
    args = [a for a in sys.argv[1:] if a != '--check']
    assert len(args) == 1, __doc__
    found = list(bodies(Models(args[0])))
    made = {TABLE: table(found), BOXES: boxes(found)}
    results = [problems(name, body) for name, body in found]
    passed, shown = refuses(dict(found))
    said = [p for out, _, _ in results for p in out]
    against = {p for p in said if TOUCHES in p}
    wrong = [p for p in said if p not in against] + [f'the check passes {what}' for what in passed]
    if '--check' in sys.argv:
        wrong += [f'{path.name} is out of date' for path, text in made.items() if not path.exists() or path.read_text(encoding='utf-8') != text]
    else:
        for path, text in made.items():
            path.write_text(text, encoding='utf-8', newline='\n')
            print(path.relative_to(ROOT), len(text))
    print(*wrong, sep='\n')
    print('not tried, the model has none:', ', '.join(a for *_, absent in results for a in absent))
    print(len(against), 'places of a head, a trunk or an arm lie against another part at rest')
    print(len(found), 'bodies,', sum(tried for _, tried, _ in results), 'places tried in', len(LOOKS), 'looks,', shown, 'places to refuse,', len(wrong), 'wrong')
    sys.exit(bool(wrong))


if __name__ == '__main__':
    main()
