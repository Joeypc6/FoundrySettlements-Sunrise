"""What the game's own skins show of each mob src/engine/mob_wounds.rs marks, adult and young.

python tools/make_mob_faces.py <dir>            writes src/engine/mob_skins.rs and tests/fixtures/mob_boxes.json
python tools/make_mob_faces.py <dir> --check    writes nothing: both must be up to date and every place must be right

<dir> holds the game's own extracted entity-models.json and assets/. Every wound place of every kind is checked against
the skin on all sixteen seeds, each look of a wound by the pixels of its own sprite as it is laid and cut and as a player
sees them from all round (mob_look.py), and the check itself against the places it must refuse. Safe to run again: same bytes."""
import json
import re
import sys
from concurrent.futures import ProcessPoolExecutor

import numpy as np

from mob_look import Look
from mob_marks import BARE, HIDDEN, OFFSET, OUTER, SIZES, SPOTS, STEP, Body, Placement, limb_of, on_head, plan, rows, share
from mob_models import EYED, ROOT, WHOLE, WORN, Cube, Models, raw_boxes, seen, side_of, texels
from render_injuries import frame, layers, sprite
from wound_grid import Grid

TABLE = ROOT / 'src/engine/mob_skins.rs'
BOXES = ROOT / 'tests/fixtures/mob_boxes.json'
# Clothes no mark takes for a part.
CLOTHES = ('jacket', 'left_sleeve', 'right_sleeve', 'left_pants', 'right_pants')
ON = {'front': 'Front', 'right': 'Side', 'left': 'Side', 'top': 'Top'}


def bodies(models):
    """{name: what `Body` needs} of all there are: a sheep also under its wool, a cat also without a muzzle."""
    looks = {('sheep', False): ' in wool', ('cat', True): ' persian'}
    return {f'{kind}{"_baby" if young else ""}{looks.get((kind, bare), "")}': (kind, shape, young, bare)
            for kind, shape, young in models.bodies() for bare in BARE.get(kind, (False,))}


class Found(dict):
    """The bodies by name, each made when it is asked for."""

    def __init__(self, folder):
        self.models = Models(folder)
        self.of = bodies(self.models)

    def __missing__(self, name):
        self[name] = Body(self.models, *self.of[name])
        return self[name]


# ---- the table -----------------------------------------------------------------------------------


def plain(value):
    """The shortest text that reads as the same 32-bit number."""
    return float(str(np.float32(value))) + 0.0


def entry(skin):
    quad = lambda at: '[' + ', '.join(str(int(v)) for v in at) + ']'
    pair = lambda marks: f'({ON[marks[0][0]]}, [' + ', '.join(quad(at) for _, at in marks) + '])'
    flat = lambda name: f'Some({quad(skin.flat[name])})' if name in skin.flat else 'None'
    vector = lambda v: '[' + ', '.join(str(plain(x)) for x in v) + ']'
    blank = sorted(b for b in skin.paint.blank if b[0] not in CLOTHES)
    cubes = list({id(c): c for c in skin.shape.parts.values()}.values())
    used = {(c.part, box.nth) for c in cubes for box in (c, *c.planes)} | {(skin.head.part, nth) for nth in EYED}
    lines = lambda name, items: f' {name}: &[\n' + ''.join(items) + '    ]' if items else f' {name}: &[]'
    planes = [f'        Plane {{ part: "{p.part}", nth: {p.nth}, min: {vector(p.box[0])}, max: {vector(p.box[1])} }},\n' for p in {(p.part, p.nth): p for c in cubes for p in c.planes}.values()]
    opened = []
    for (part, nth, axis, sign, down), mask in sorted(skin.open.items()):
        face = skin.paint.faces.get((part, nth, axis, sign))
        # Without an entry all that is painted is seen.
        if (part, nth) in used and not np.array_equal(mask, np.ones_like(mask) if face is None else seen(Grid(np.zeros(3), np.ones(3), axis, sign, down), face)):
            rows_of = ', '.join(str(sum(1 << i for i, on in enumerate(row) if on)) for row in mask)
            opened.append(f'        Open {{ part: "{part}", nth: {nth}, axis: {axis}, sign: {sign}, down: ({down[0]}, {down[1]}), rows: &[{rows_of}] }},\n')
    faces = []
    for (part, nth, axis, sign), face in sorted(skin.paint.faces.items()):
        if (part, nth) in used and not face.all():
            rows_of = ', '.join(str(sum(1 << i for i, on in enumerate(row) if on)) for row in face)
            faces.append(f'        Face {{ part: "{part}", nth: {nth}, axis: {axis}, sign: {sign}, across: {face.shape[1]}, rows: &[{rows_of}] }},\n')
    zones = [f'        Zone {{ of: "{of}", nth: {nth}, axis: {axis}, sign: {sign}, at: {quad(at)} }},\n' for (of, nth, axis, sign), at in sorted(skin.zones.items())]
    out = f'    Skin {{ layer: "{skin.layer}", eyes: {pair(skin.eyes)}, ears: {pair(skin.ears)}, ear_box: {skin.ear_box}, nose: {flat("nose")}, jaw: {flat("jaw")}, horned: {str(skin.horns).lower()},\n'
    if skin.paint.robe:
        part, nth, top = skin.paint.robe
        out += f'        robe: Some(Robe {{ part: "{part}", nth: {nth}, top: {plain(top)} }}),\n'
    else:
        out += '        robe: None,\n'
    out += '        blank: &[' + ', '.join(f'("{part}", {nth})' for part, nth in blank) + '],'
    return out + ','.join(lines(*of) for of in (('planes', planes), ('faces', faces), ('open', opened), ('zones', zones))) + ' },\n'


def table(entries):
    return ('//! Made by `tools/make_mob_faces.py` from the game\'s models and skins: the eyes, ears, cloth, painted and seen texels of each model layer,\n//! and which of them are of a part without a box of its own.\n\n'
            'use super::mob_face::{\n    Face,\n    On::{Front, Side, Top},\n    Open, Plane, Robe, Skin, Zone,\n};\n\n'
            '#[rustfmt::skip]\npub(super) static SKINS: &[Skin] = &[\n' + ''.join(entries) + '];\n')


def digest(body, part):
    """One number for the places of a part's sixteen seeds, as the tests of mob_wounds.rs work it out."""
    out = 0x811C9DC5
    for seed in range(16):
        at = body.place(part, seed)[4]
        for v in (at.nth, at.grid.axis, at.grid.sign > 0, at.grid.down[0], at.grid.down[1] > 0, *at.at, list(SIZES).index(at.size), at.mirror, at.only):
            out = (out ^ int(v)) * 0x01000193 & 0xFFFFFFFF
    return out


def boxes(name, body):
    """The boxes the marks of a body lie on, the texels of its eyes and its places, for the tests of mob_wounds.rs."""
    row = lambda values: [plain(v) for v in values]
    cubes, names = [], {}
    for on, cube in body.parts.items():
        box = [cube.skin.layer, cube.part, cube.nth, row(cube.box[0]), row(cube.box[1]), [row(turn) for turn in cube.rest]]
        if box not in cubes:
            cubes.append(box)
        names[on] = cubes.index(box)
    eyes = [[list(t) for t in at] for _, at in body.skin.eye_texels]
    placed = {part: digest(body, part) for part in SPOTS if body.find(part)[1]}
    out = {'kind': body.kind, 'woolly': body.woolly, 'eyes': eyes, 'names': names, 'boxes': cubes, 'placed': placed}
    return f'{json.dumps(name)}: {json.dumps(out, separators=(",", ":"))}'


# ---- the check -----------------------------------------------------------------------------------


def misses_eye(texels, area, at):
    """Frost lies on `area`, a wound on two texels each way from `at`: both must lie on the eye."""
    in_area = [t for t in texels if area[0] <= t[0] < area[0] + area[2] and area[1] <= t[1] < area[1] + area[3]]
    in_wound = [t for t in texels if 0 <= t[0] - at[0] < 2 and 0 <= t[1] - at[1] < 2]
    wide, high = (min(len({t[i] for t in texels}), 2) for i in (0, 1))
    return len(in_area) < len(texels) or len(in_wound) < min(wide * high, len(texels))


def bare(cube, at, canvas):
    """Less than half of a wound would lie on painted skin."""
    return share(cube, at.grid, canvas, at.nth) < 0.5 * canvas[2] * canvas[3] - 0.01


def overlap(leg, foot):
    return min(leg[1], foot[1]) - max(leg[0], foot[0]) > 1e-3


# Each wound as it is drawn: (kind, severe).
LOOKS = [(kind, severe) for kind in ('cut', 'burn', 'bleed', 'infection') for severe in (False, True)] + [('scar', False), ('burn_scar', True)]


def on_face(grid, points):
    """Points of the part's space as (column, row) of a face."""
    flat = np.array(points, float) - grid.corner
    return np.stack([flat[:, grid.right[0]] * grid.right[1], flat[:, grid.down[0]] * grid.down[1]], 1)


def ink(grid, quads, alpha):
    """The texels of a face at least half under opaque pixels of a sprite, read off the finished quads."""
    out = {}
    for points, uv in quads:
        p, uv = on_face(grid, points), np.array(uv, float)
        lo, size = p[1], np.array([p[0][0] - p[1][0], p[2][1] - p[1][1]])
        for y in range(int(np.floor(lo[1])), int(np.ceil(lo[1] + size[1]))):
            for x in range(int(np.floor(lo[0])), int(np.ceil(lo[0] + size[0]))):
                for a, b in (((x + i - lo[0]) / size[0], (y + j - lo[1]) / size[1]) for i in (0.25, 0.75) for j in (0.25, 0.75)):
                    if 0 <= a < 1 and 0 <= b < 1:
                        u, v = uv[1] + a * (uv[0] - uv[1]) + b * (uv[2] - uv[1])
                        if alpha[int(v * alpha.shape[0]), int(u * alpha.shape[1])] > 0:
                            out[x, y] = out.get((x, y), 0) + 1
    return {texel for texel, n in out.items() if n > 1}


def inked(grid, quads, alpha):
    """The points of a face in the middle of the quarters of its texels that are under ink."""
    out = []
    for points, uv in quads:
        p, uv = on_face(grid, points), np.array(uv, float)
        lo, size = p[1], np.array([p[0][0] - p[1][0], p[2][1] - p[1][1]])
        for x, y in np.ndindex(*(np.ceil(size * 2 - 1e-3).astype(int))):
            a, b = (x + 0.5) / 2 / size[0], (y + 0.5) / 2 / size[1]
            if a < 1 and b < 1:
                u, v = uv[1] + a * (uv[0] - uv[1]) + b * (uv[2] - uv[1])
                if alpha[int(v * alpha.shape[0]), int(u * alpha.shape[1])] > 0:
                    out.append(grid.point(lo + (a * size[0], b * size[1]), 0))
    return np.array(out)


def looks(body):
    """The body in each of its skins that differ in what they leave out, in the pose it is in."""
    if not hasattr(body, 'pictures'):
        body.pictures = {}
    if body.crossed not in body.pictures:
        images, plain = {}, len(body.skin.skins)
        for i, image in enumerate(body.skin.models.looks(body.skin.layer)):
            images.setdefault((image[..., 3] > 25).tobytes(), (image, i < plain))
        others = [skin.skins[0] for skin in body.skins[1:]]
        body.pictures[body.crossed] = [Look(body.skins, [image, *others], body.hidden(), first) for image, first in images.values()]
    return body.pictures[body.crossed]


def spread(quads, alpha):
    """Points all over the ink of finished quads, each with the way its side faces."""
    out = []
    for points, uv in quads:
        p, uv = np.array(points, float), np.array(uv, float)
        way = -np.cross(p[0] - p[1], p[2] - p[1])
        for a, b in ((i, j) for i in (0.1, 0.3, 0.5, 0.7, 0.9) for j in (0.1, 0.3, 0.5, 0.7, 0.9)):
            u, v = uv[1] + a * (uv[0] - uv[1]) + b * (uv[2] - uv[1])
            if alpha is None or alpha[int(v * alpha.shape[0]), int(u * alpha.shape[1])] > 0:
                out.append((p[1] + a * (p[0] - p[1]) + b * (p[2] - p[1]), way / np.linalg.norm(way)))
    return out


def on_top(point, way, points):
    """Whether a point lies right before a finished quad that faces the same way."""
    p = np.array(points, float)
    k = int(np.abs(way).argmax())
    off = (point - p.min(0)) * way[k]
    return np.ptp(p, 0)[k] < 1e-3 and 0 < off[k] < STEP and all(p[:, i].min() - 1e-3 < point[i] < p[:, i].max() + 1e-3 for i in range(3) if i != k)


# The row of the chin on a head that goes on down as a neck, counted from its top, read off the models.
CHINS = {'llama': 6, 'trader_llama': 6, 'llama_baby': 5, 'trader_llama_baby': 5, 'camel': 5, 'camel_baby': 4}
# Those that are one box from the face to the tail, and how much of it each part may take.
ONE_BOX = ('strider', 'strider_baby', 'chicken_baby')
SHARES = {'head': (0, 0.4), 'neck': (0.2, 0.75), 'torso': (0.45, 1)}


def misplaced(name, body, part, cube, quads, where, alpha=None):
    """What is wrong, for the body, with where a head, a neck or a trunk without a box of its own is marked, or None."""
    if part not in SHARES or name in CHINS and part == 'torso':
        return None
    turn, at = where[cube.skin.layer, cube.part]
    points = [(turn @ p + at, turn @ way) for p, way in spread(quads, alpha)]
    corners = np.array([turn @ [cube.box[i][0], cube.box[j][1], cube.box[k][2]] + at for i in (0, 1) for j in (0, 1) for k in (0, 1)])
    lo, hi = corners.min(0), corners.max(0)
    if name in ONE_BOX:
        first, last = (lo[2] + s * (hi[2] - lo[2]) for s in SHARES[part])
        # A dressing stands out a little.
        if min(p[2] for p, _ in points) < first - 0.3 or max(p[2] for p, _ in points) > last + 0.3:
            return 'is on another part of the body'
        return 'is on the face' if part != 'head' and any(way[2] < -0.5 for _, way in points) else None
    if name in CHINS:
        if cube.part != body.find('neck')[1].part or cube.nth != body.parts['head:face'].nth:
            return None if part == 'neck' else 'is on the neck'
        row = [p[1] - lo[1] - CHINS[name] - 1 for p, _ in points]
        return None if (max(row) < 0.05 if part == 'head' else min(row) > -0.05) else 'is on the neck' if part == 'head' else 'is on the face'
    head = body.find('head')[1]
    if part != 'neck' or not head or cube.part != head.part:
        return None
    if any(way[2] < -0.5 for _, way in points):
        return 'is on the face'
    # Behind the front quarter, and on who stands upright in the lower half.
    if min(p[2] for p, _ in points) < lo[2] + 0.15 * (hi[2] - lo[2]) - 0.3:
        return 'is by the face'
    upright = body.shape in ('Biped', 'Folk') or body.kind == 'creeper'
    return 'is on the crown' if upright and min(p[1] for p, _ in points) < (lo[1] + hi[1]) / 2 - 0.6 else None


def on_eyes(body, cube, quads, texels, alpha=None):
    """Whether ink of finished quads lies before one of `texels` of the side of the head the eyes are on: (side, texel)."""
    head = body.skin.head
    if cube.part != head.part:
        return False
    for points, uv in quads:
        for side, (x, y) in texels:
            grid = side_of(head, side)
            off = [(p[grid.axis] - grid.corner[grid.axis]) * grid.sign for p in points]
            if max(off) - min(off) > 1e-3 or not -0.01 < off[0] < 0.9:
                continue
            q = on_face(grid, points)
            lo, hi = np.maximum(q.min(0), (x, y)), np.minimum(q.max(0), (x + 1, y + 1))
            if (hi - lo > 0.1).all():
                if alpha is None:
                    return True
                uv = np.array(uv, float)
                for a, b in ((i, j) for i in (0.25, 0.5, 0.75) for j in (0.25, 0.5, 0.75)):
                    p = lo + (hi - lo) * (a, b)
                    s, t = ((p - q[1]) @ (q[i] - q[1]) / ((q[i] - q[1]) @ (q[i] - q[1])) for i in (0, 2))
                    u, v = uv[1] + s * (uv[0] - uv[1]) + t * (uv[2] - uv[1])
                    if alpha[int(v * alpha.shape[0]), int(u * alpha.shape[1])] > 0:
                        return True
    return False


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
# The same for the eyes beside a nose without a snout, right and left, which no mark but their own may touch.
PUPILS = {**dict.fromkeys(('cat persian', 'cat_baby persian'), ([(1, 1)], [(3, 1)])), **dict.fromkeys(('rabbit', 'rabbit_baby'), ([(1, 1), (1, 2)], [(3, 1), (3, 2)]))}
# On a face without a snout the texels all ink and frost of a nose or a jaw must stay on, read off the skins the same way.
WITHIN = {
    ('cat persian', 'nose'): {(2, 1)}, ('cat_baby persian', 'nose'): {(2, 1)}, ('rabbit', 'nose'): {(2, 1), (2, 2)}, ('rabbit_baby', 'nose'): {(2, 1), (2, 2)},
    ('cat persian', 'jaw'): {(1, 3), (2, 3), (3, 3)}, ('cat_baby persian', 'jaw'): {(1, 3), (2, 3), (3, 3)}, ('rabbit_baby', 'jaw'): {(1, 3), (2, 3), (3, 3)},
}
# Where the renderer starts a mark, worked out by hand in its 32-bit numbers.
STARTS = {('rabbit', 'right_ear', 0): (None, 3), ('rabbit', 'left_ear', 2): (None, 3), ('skeleton_horse_baby', 'jaw', 0): (2, 2)}
# A weaponsmith wears a patch over his left eye, and what is wrong with the eye is under it.
PATCH = {('villager', 'left_eye'), ('zombie_villager', 'left_eye')}
# The hoods of these hide what is below the skull and behind the face in up to three climates of seven.
HOODED = {'villager_baby', 'zombie_villager_baby'}
# What the check lets pass, by words of what it says, and why.
LET = {}
# A person's trunk is twelve texels high from its neck, and a robe hangs on below it.
TRUNK = {k: 12.0 for k in ('villager', 'zombie_villager', 'wandering_trader', 'witch', 'pillager', 'vindicator', 'evoker', 'illusioner')}


def eyes_of(name, body, part):
    """(the texels of the eyes, found and read off the skins, that no mark of a part may touch)."""
    own = {'left': 1, 'right': 0}[part.partition('_')[0]] if part.endswith(('eye', 'sensor')) else None
    return [(side, tuple(t)) for i, (side, at) in enumerate(body.skin.eye_texels) if i != own
            for t in {*map(tuple, at), *PUPILS.get(name, ((), ()))[i]}]


def wrong_with(name, body, part, seed, found):
    """What is wrong with one place, in words: looked up on the finished quads and the sprites' own pixels."""
    out, (_, cube, spot, limb, at) = [], found
    say = lambda text: out.append(f'{name} {part} seed {seed}: {text}, at {tuple(float(v) for v in at.at)}')
    if (cube.part, at.nth) in cube.skin.paint.blank:
        say('on a box no skin paints')
    if bare(cube, at, at.canvas(bool(limb))):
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
    core, order = at.at[1] + SIZES[at.size][0][1], 3
    views, others = looks(body), eyes_of(name, body, part)
    if (name, part) in PATCH:
        # The looks of the climates, without the trades.
        views = [v for v in views if v.plain]
    if part == 'neck' and name in HOODED:
        views = [v for v in views if v.shows(v.where[cube.skin.layer, cube.part], [at.grid.quad(*at.at, 2, 2, (0, 0, 1, 1), STEP, False)], np.ones((1, 1))) > 0.5]
        if len(views) < 4:
            say('hidden in most climates')
            views = looks(body)
    move, within = views[0].where[cube.skin.layer, cube.part], WITHIN.get((name, part))
    solid, lift = np.ones((1, 1)), body.lift(part, order)
    for kind, tended in (('cut', True), ('frost', False)):
        what = 'a dressing' if tended else 'frost'
        for surface, shape, sprite_name in layers(kind, False, tended, seed, at.size, True):
            if surface == ('skin' if covered else 'cloth'):
                continue
            quads = body.laid(found, part, shape, frame(shape, at.size), order)
            if not quads:
                say(f'{what} is cut off whole')
                continue
            if on_eyes(body, cube, quads, others):
                say(f'{what} covers an eye')
            if where := misplaced(name, body, part, cube, quads, views[0].where):
                say(f'{what} {where}')
            # A hat may lie over the band round a head, not over the pad beside it; frost is of the skin and stays under clothes.
            sides = {}
            for quad in quads:
                axis = int(np.ptp(np.array(quad[0]), 0).argmin())
                sides.setdefault((axis, round(float(quad[0][0][axis]), 3)), []).append(quad)
            if min(max(view.shows(move, side, solid) for side in sides.values()) for view in (views if tended else views[:1])) < 0.25:
                say(f'{what} is hidden')
            if kind == 'frost' and within and not ink(at.grid, quads, solid) <= within:
                say(f'{what} leaves the {part}')
    # What seeps through, the same of a bleeding and of a severe cut, must show on the finished dressing.
    (_, _, _), (_, _, seeps) = layers('cut', True, True, seed, at.size, True)
    alpha, wrap = sprite(seeps)[..., 3], body.laid(found, part, 'wrap', None, order)
    quads = body.laid(found, part, 'stain', frame('stain', at.size), order)
    if not quads or min(view.shows(move, quads, alpha, wrap) for view in views) < (0.25 if on_head(part) or views is not looks(body) and part == 'neck' else 0.5):
        say('stain is hidden')
    elif not all(any(on_top(point, way, points) for points, _ in wrap) for point, way in spread(quads, alpha)):
        say('stain is not on the dressing')
    if on_eyes(body, cube, quads, others, alpha):
        say('stain covers an eye')
    for kind, severe in LOOKS:
        for surface, shape, sprite_name in layers(kind, severe, False, seed, at.size, True):
            if surface == ('skin' if covered else 'cloth'):
                continue
            alpha, look = sprite(sprite_name)[..., 3], f'{"severe" if severe else "mild"} {kind}'
            quads = body.laid(found, part, shape, frame(shape, at.size), order)
            cells = ink(at.grid, quads, alpha)
            for texels_of_it in (eye, known):
                under = {(x, y) for x, y in texels_of_it or () if 0 <= x - at.at[0] < 2 and 0 <= y - at.at[1] < 2}
                if texels_of_it and shape != 'halo' and (not under or 2 * len(cells & under) < len(under)):
                    say(f'{look} is transparent on the eye or nose')
            # A run may end behind a snout, its wound may not.
            wound = quads, np.where(np.arange(len(alpha))[:, None] < SIZES[at.size][0][1], alpha, 0) if shape == 'run' else alpha
            if eye and shape != 'halo':
                # Of a wound on an eye what is on the eye must show, the rest may lie behind a snout.
                wound = [at.grid.quad(*t, 1, 1, (0, 0, 1, 1), lift, False) for t in cells & set(map(tuple, eye))], solid
            if not cells:
                say(f'{look} is hidden')
                continue
            if not wound[0] or min(view.shows(move, *wound) for view in views) < (0.25 if shape == 'halo' else 0.5):
                say(f'{look} is hidden')
            if on_eyes(body, cube, quads, others, alpha):
                say(f'{look} covers an eye')
            if where := misplaced(name, body, part, cube, quads, views[0].where, alpha):
                say(f'{look} {where}')
            if within and not cells <= within:
                say(f'{look} leaves the {part}')
            points = inked(at.grid, quads, alpha)
            normal = np.eye(3)[at.grid.axis] * at.grid.sign
            own = {cube.part, *(p.source[0] for c in body.parts.values() if c.part == cube.part for p in c.planes)}
            # The second layer of a drowned one is drawn over its model.
            reach = OFFSET + STEP * order + 0.1 + (OUTER if body.kind in WORN else 0)
            for view in views:
                below = view.under(cube.skin.layer, cube.part, points + normal * lift, -normal, reach)
                if not all(below):
                    say(f'{look} floats before nothing')
                elif not all(parts & own for parts in below):
                    say(f'{look} lies on another part')
            if shape != 'halo' and any(view.sticks_out(move, quads, alpha, OUTER if body.kind in WORN else 0) for view in views):
                say(f'{look} sticks out at the side')
            side = re.match('left|right', part) or re.match('left|right', part.partition('_')[2])
            across = points @ move[0][0] + move[1][0]
            # An eye beside the nose may bleed over the middle.
            if side and shape != 'halo' and (limb or on_head(part)) and across.mean() * (1 if side[0] == 'left' else -1) < -0.5:
                say(f'{look} is on the wrong side')
            if limb and shape != 'halo' and any(y >= ends and y < core for _, y in cells):
                say(f'{look} leaves its part of the limb')
            if part == 'torso' and name in TRUNK and any(p[1] > TRUNK[name] + 1e-3 for points, _ in quads for p in points):
                say(f'{look} is below the waist')
            if shape == 'run':
                drop = body.drip(found, part, alpha, order)
                if not drop or not any(((0 <= p - drop[0]) & (p - drop[0] < 1)).all() for p in on_face(at.grid, points)):
                    say(f'{look} drips from where there is no blood')
                elif abs(drop[1][at.grid.axis] - quads[0][0][0][at.grid.axis]) > 1e-3:
                    say(f'{look} drips from behind the mark')
                if drop and min(view.shows(move, [at.grid.quad(*drop[0], 1, 1, (0, 0, 1, 1), lift, False)], solid) for view in views) < 0.3:
                    say(f'{look} drips from where nobody sees it')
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
            told = {}
            for seed in range(16):
                found = body.place(part, seed) if cube else None
                if not found:
                    out.append(f'{name} {part}: no place')
                    break
                tried += 1
                at = found[4]
                same = at.nth, at.grid.axis, at.grid.sign, *at.at, at.size, seed % 3, (name, part, seed) in STARTS
                if same not in told:
                    told[same] = wrong_with(name, body, part, seed, found)
                out += told[same]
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
    """(what it is, body, part, seed, the place, what the check must say): the places and draws earlier rounds were refused for."""
    def moved(name, part, seed, kind=Placement, cube=None, **changes):
        on, own, spot, limb, at = found[name].place(part, seed)
        # A number the table lacks counts as painted all over.
        values = dict(nth=at.nth if kind is Placement and not changes else 99, grid=at.grid, at=at.at, size=at.size, area=at.area, mirror=False) | changes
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
    # Nose and jaw where the front of a flat face has its middle, over the eyes beside it.
    for name, part, at, size in (('cat persian', 'nose', (1, 1), 5), ('cat_baby persian', 'nose', (1, 1), 5), ('rabbit', 'nose', (1, 1), 5), ('rabbit_baby', 'nose', (1, 1), 5), ('rabbit_baby', 'jaw', (1, 2), 5)):
        place = lambda: moved(name, part, 0, at=at, area=(*at, 2, 2))
        yield *place(), 'frost covers an eye'
        yield *place(), 'severe cut covers an eye'
        yield *place(), 'severe burn covers an eye'
        yield *place(), 'severe bleed covers an eye'
        yield *place(), 'frost leaves the'
    # Wounds inside the mob: an arm folded into a chest, a neck under the head or the body.
    for name, part, seed, on, axis, sign, down, at, size in (
            ('villager', 'right_arm', 0, 'arms:right', 0, 1, None, (1, 0), 'small'), ('creeper', 'torso', 7, 'body', 1, -1, (2, 1), (3, 0), 'large'),
            ('ravager', 'neck', 4, ('neck', 0), 2, 1, (1, 1), (1, 4), 'small'), ('cow', 'neck', 0, 'head', 2, 1, (1, 1), (1, 2), 'small'),
            ('spider', 'thorax', 1, 'body0', 2, -1, (1, 1), (0, 0), 'large'), ('evoker', 'left_arm', 3, ('arms', 1), 1, -1, None, (0, 0), 'small')):
        for look in ('mild cut', 'mild burn', 'mild bleed'):
            yield *buried(found[name], name, part, seed, on, axis, sign, down, at, size), f'{look} is hidden'
    yield *buried(found['evoker'], 'evoker', 'left_arm', 2, ('arms', 1), 2, -1, None, (0, 0), 'small'), 'is on the wrong side'
    # Necks on a forehead, and all that is laid where the whole skull counts as one.
    for name, seed, at in ('ravager', 4, (6, 0)), ('cow', 6, (2, 0)):
        body = found[name]
        front, zones = side_of(body.parts['head'], 'front'), dict(body.skin.zones)
        body.skin.zones.clear()
        for look in ('severe cut', 'severe burn', 'severe bleed', 'mild infection', 'mild scar', 'frost', 'a dressing'):
            yield *moved(name, 'neck', seed, nth=0, grid=front, at=at, size='small', area=(0, 0, *front.size)), f'{look} is on the face'
        body.skin.zones.update(zones)
    # What seeps through, laid on the skin or the shirt below the dressing.
    for name, seeds in ('pillager', (1, 15)), ('wandering_trader', (1, 3)):
        body = found[name]
        body.stain = lambda part, cube, spot, limb, at, size, lift: body.decal(cube, at, at.at, size, at.reach(bool(limb)), lift + STEP * 0.75)
        for seed in seeds:
            yield *moved(name, 'torso', seed), 'stain is hidden'
        del body.stain
    # A slash before the opening of a coat, as far out as its cloth.
    for name in ('pillager', 'villager', 'wandering_trader'):
        yield *buried(found[name], name, 'torso', 15, 'body', 2, -1, (1, 1), (3, 1), 'large'), 'mild cut floats before nothing'
    yield *buried(found['pillager'], 'pillager', 'torso', 15, 'body', 2, -1, (1, 1), (3, 1), 'large'), 'severe cut sticks out at the side'


def buried(body, name, part, seed, on, axis, sign, down, at, size):
    """A place on a face of a box, by the name marks know it by or by its part and number, as though painted all over."""
    body.crossed = body.two_pairs() and part.endswith('arm')
    if isinstance(on, tuple):
        model, rest = body.skin.shape.find(on[0])
        box, faces = raw_boxes(model)[on[1]]
        cube = Cube(*on, box, rest, faces, body.skin.paint)
        cube.skin = body.skin
    else:
        cube = body.parts[on]
    limb = limb_of(part, cube)
    grid = Grid(*cube.box, axis, sign, down or limb[:2] if limb and limb[0] != axis else down or (2, 1))
    return name, part, seed, (on, cube, 'Any', limb, Placement(99, grid, at, size, (0, 0, *grid.size)))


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
        said = wrong_with(name, found[name], part, seed, place)
        found[name].crossed = False
        if not any(why in text for text in said):
            out.append(f'{name} {part} seed {seed}, which {why}')
    # A drop of a hooded ear that starts on the skin below the hood.
    body, mark = found['wandering_trader'], 2
    place, alpha = body.place('left_ear', 0), sprite('bleed_skin_tiny_0')[..., 3]
    drop = body.drip(place, 'left_ear', alpha, mark)[1]
    shown += 1
    if abs(abs(drop[0]) - (4.51 + OFFSET + STEP * mark)) > 1e-3:
        out.append('a drop of a hooded ear under the hood')
    return out, shown


def work(job):
    """Table entries, fixture and check of one body."""
    folder, name = job
    body = Found(folder)[name]
    return {skin.layer: entry(skin) for skin in body.skins}, boxes(name, body), problems(name, body)


def main():
    args = [a for a in sys.argv[1:] if a != '--check']
    assert len(args) == 1, __doc__
    found = Found(args[0])
    with ProcessPoolExecutor() as pool:
        done = list(pool.map(work, [(args[0], name) for name in found.of]))
    entries, results = {layer: text for skins, _, _ in done for layer, text in skins.items()}, [result for *_, result in done]
    made = {TABLE: table(entries.values()), BOXES: '{\n' + ',\n'.join(text for _, text, _ in done) + '\n}\n'}
    passed, shown = refuses(found)
    said, let = [p for out, _, _ in results for p in out], set()
    for p in list(said):
        for key in LET:
            if all(word in p for word in key):
                let.add(key)
                said.remove(p)
                break
    wrong = said + [f'the check passes {what}' for what in passed] + [f'nothing to let pass for {key}' for key in LET if key not in let]
    if '--check' in sys.argv:
        wrong += [f'{path.name} is out of date' for path, text in made.items() if not path.exists() or path.read_text(encoding='utf-8') != text]
    else:
        for path, text in made.items():
            path.write_text(text, encoding='utf-8', newline='\n')
            print(path.relative_to(ROOT), len(text))
    print(*wrong, sep='\n')
    print('not tried, the model has none:', ', '.join(a for *_, absent in results for a in absent))
    print('let pass:', *(f'{" ".join(key)}: {LET[key]}' for key in LET), sep='\n  ') if LET else print('let pass: none')
    print(len(found.of), 'bodies,', sum(tried for _, tried, _ in results), 'places tried in', len(LOOKS), 'looks,', shown, 'places to refuse,', len(wrong), 'wrong')
    sys.exit(bool(wrong))


if __name__ == '__main__':
    main()
