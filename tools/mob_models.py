"""The mobs `src/engine/mob_wounds.rs` draws wounds on, adult and young: each one's boxes, found the way that file
finds them, and the texels its skins paint on them. Used by make_mob_faces.py and mob_marks.py.

All of it is read from <dir>, the game's own extracted entity-models.json and assets/."""
import json
import math
import re
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image

from wound_grid import Grid, even

ROOT = Path(__file__).resolve().parent.parent
RUST, FACE_RUST = ((ROOT / f'src/engine/{name}.rs').read_text(encoding='utf-8') for name in ('mob_wounds', 'mob_face'))

# (kind, shape) in the order of KINDS.
KINDS = [(name.lower(), shape) for name, shape in re.findall(r'\n    \((?:"minecraft:)?(\w+)"?, Shape::(\w+)\),', RUST)]
assert len(KINDS) == len(re.search(r'const KINDS: .*?= &\[\n(.*?)\n\];', RUST, re.S)[1].splitlines())
# (part, spot) in the order of the wire.
PARTS = re.findall(r'\n    \("(\w+)", Spot::(.+?)\),', re.search(r'const PARTS: .*?= &\[(.*?)\n\];', RUST, re.S)[1])
CODES = {name: i for i, (name, _) in enumerate(PARTS)}

# Where the game keeps a kind's skins: every colour and climate, then those of the young.
SKINS = {
    'cow': 'cow/cow_*', 'mooshroom': 'cow/mooshroom_*', 'pig': 'pig/pig_*', 'sheep': 'sheep/sheep', 'goat': 'goat/goat',
    'wolf': 'wolf/wolf*', 'cat': 'cat/cat_*', 'ocelot': 'cat/ocelot', 'fox': 'fox/fox*', 'polar_bear': 'bear/polarbear',
    'panda': 'panda/*', 'camel': 'camel/camel', 'hoglin': 'hoglin/hoglin', 'zoglin': 'hoglin/zoglin',
    'creeper': 'creeper/creeper', 'turtle': 'turtle/turtle', 'rabbit': 'rabbit/rabbit_*', 'ravager': 'illager/ravager',
    'sniffer': 'sniffer/sniffer', 'armadillo': 'armadillo/armadillo', 'horse': 'horse/horse_*', 'donkey': 'horse/donkey',
    'mule': 'horse/mule', 'zombie_horse': 'horse/horse_zombie', 'skeleton_horse': 'horse/horse_skeleton',
    'llama': 'llama/llama_*', 'trader_llama': 'llama/llama_*', 'zombie': 'zombie/zombie', 'husk': 'zombie/husk',
    'drowned': 'zombie/drowned', 'skeleton': 'skeleton/skeleton', 'stray': 'skeleton/stray', 'bogged': 'skeleton/bogged',
    'parched': 'skeleton/parched', 'wither_skeleton': 'skeleton/wither_skeleton', 'giant': 'zombie/zombie',
    'zombie_villager': 'zombie_villager/zombie_villager', 'zombified_piglin': 'piglin/zombified_piglin',
    'piglin': 'piglin/piglin', 'piglin_brute': 'piglin/piglin_brute', 'enderman': 'enderman/enderman',
    'iron_golem': 'iron_golem/iron_golem', 'villager': 'villager/villager', 'wandering_trader': 'wandering_trader/wandering_trader',
    'witch': 'witch/witch', 'pillager': 'illager/pillager', 'vindicator': 'illager/vindicator', 'evoker': 'illager/evoker',
    'illusioner': 'illager/illusioner', 'spider': 'spider/spider', 'cave_spider': 'spider/cave_spider',
    'chicken': 'chicken/chicken_*', 'parrot': 'parrot/parrot_*', 'strider': 'strider/strider*',
}
YOUNG_SKINS = {'panda': 'panda/*_baby', 'sniffer': 'sniffer/snifflet'}
# The clothes of each climate, drawn over the skin.
CLOTHES = {'villager': 'villager/type/*', 'villager_baby': 'villager/baby/*', 'zombie_villager': 'zombie_villager/type/*', 'zombie_villager_baby': 'zombie_villager/baby/*'}
# What the trades wear over those.
TRADES = {'villager': 'villager/profession/*', 'zombie_villager': 'zombie_villager/profession/*'}
# Collars, markings, armour and the like lie over a skin; a sleeping fox has its eyes shut.
NOT_SKINS = re.compile(r'collar|armor|markings|crackiness|_spit|_sleep|skeleton$|zombie$')


# The layer some wear over the whole body, face and all, as `skin_over` has it.
WORN = {'drowned': 'zombie/drowned_outer_layer', 'stray': 'skeleton/stray_overlay', 'bogged': 'skeleton/bogged_overlay'}
assert set(re.findall(r'"(\w+)"', re.search(r'\nfn skin_over\(.*?\n}', RUST, re.S)[0])) == set(WORN)


def model_parts(shape, part):
    """`model_parts` of mob_wounds.rs."""
    body = re.search(r"\nfn model_parts\(.*?\n}\n", RUST, re.S)[0]
    for names, shapes, found in re.findall(r'\n        \((.+?), ([\w: |]+)\) => &\[(.*?)\]', body):
        if part in re.findall(r'"(\w+)"', names) and (shapes == '_' or f'Shape::{shape}' in shapes.split(' | ')):
            return re.findall(r'"([\w:]+)"', found)
    return re.findall(r'"([\w:]+)"', re.search(r'\n        _ => &\[(.*?)\]', body)[1])


class Models:
    def __init__(self, root):
        self.root = Path(root)
        self.layers = json.loads((self.root / 'entity-models.json').read_text(encoding='utf-8'))
        self.entity = self.root / 'assets/minecraft/textures/entity'

    def layer(self, name):
        # A Persian cat is a cat whose skin leaves the muzzle bare.
        return self.layers.get(f'minecraft:{name.replace("#persian", "#main")}')

    def bodies(self):
        """(kind, shape, young) of every model a wound can be drawn on."""
        return [(k, s, young) for k, s in KINDS for young in (False, True) if self.layer(f'{k}{"_baby" if young else ""}#main')]

    @lru_cache(None)
    def skins(self, layer):
        """The paths of all skins of a layer, the plainest name first."""
        name, _, wool = layer.partition('#')
        young = name.endswith('_baby')
        kind = name.removesuffix('_baby')
        if name in CLOTHES:
            return sorted(self.entity.glob(CLOTHES[name] + '.png'), key=lambda p: (p.stem != 'plains', p.stem))
        pattern = {'wool': 'sheep/sheep_wool', 'persian': 'cat/cat_persian'}.get(wool, SKINS[kind])
        if young:
            pattern = YOUNG_SKINS.get(kind, pattern + '_baby')
        found = [p for p in self.entity.glob(pattern + '.png') if young or not p.stem.endswith('_baby')]
        if '*' in pattern:
            found = [p for p in found if not NOT_SKINS.search(p.stem.removesuffix('_baby')) and 'persian' not in p.stem]
        assert found, layer
        return sorted(found, key=lambda p: ('temperate' not in p.stem, len(p.stem), p.stem))

    @lru_cache(None)
    def skin(self, layer, path):
        """The skin as an array, with what the kind wears over it."""
        skin = Image.open(path).convert('RGBA')
        name = layer.partition('#')[0]
        kind = name.removesuffix('_baby')
        if name in CLOTHES:
            under = Image.open(self.entity / f'{SKINS[kind]}{name.removeprefix(kind)}.png').convert('RGBA')
            under.alpha_composite(skin)
            return np.array(under)
        if kind in WORN:
            over = Image.open(self.entity / f'{WORN[kind]}{"_baby" if "_baby" in layer else ""}.png').convert('RGBA')
            skin.alpha_composite(over)
        return np.array(skin)


    @lru_cache(None)
    def outer(self, layer):
        """The model and the skin of the second layer some kinds wear over a layer, or None."""
        name = layer.partition('#')[0]
        if name.removesuffix('_baby') not in WORN:
            return None
        path = self.entity / f'{WORN[name.removesuffix("_baby")]}{"_baby" if name.endswith("_baby") else ""}.png'
        return self.layer(f'{name}#outer') and (self.layer(f'{name}#outer'), np.array(Image.open(path).convert('RGBA')))

    @lru_cache(None)
    def looks(self, layer):
        """All skins of a layer and, on the plainest one, the clothes of each trade."""
        skins = [self.skin(layer, p) for p in self.skins(layer)]
        for path in sorted(self.entity.glob(TRADES.get(layer.partition('#')[0], '-') + '.png')):
            under = Image.fromarray(skins[0])
            under.alpha_composite(Image.open(path).convert('RGBA'))
            skins.append(np.array(under))
        return skins


def extent(b):
    return b[1] - b[0]


def volume(b):
    """A flat box counts as a hundredth of a texel thick."""
    return float(np.prod(np.maximum(extent(b), 0.01)))


def rotation(part):
    return list(part['pose'][3:6])


def last_max(items, key):
    """Rust's max_by: the last of equals."""
    items = list(items)
    return max(reversed(items), key=key) if items else None


def rot(x, y, z):
    (sx, cx), (sy, cy), (sz, cz) = ((math.sin(a), math.cos(a)) for a in (x, y, z))
    return np.array([[cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
                     [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
                     [-sy, cy * sx, cy * cx]])


def raw_boxes(part):
    """((least, most), its six polygons) of the part's own cubes."""
    out = []
    for i in range(0, len(part['polygons']), 6):
        faces = part['polygons'][i:i + 6]
        # In the game's own precision: a height of 5 is not 4.9999999.
        points = np.array([v[:3] for f in faces for v in f], np.float32)
        out.append(((points.min(0), points.max(0)), faces))
    return out


def walk(name, part, move=(np.eye(3), np.zeros(3))):
    """(name, part, its transform at rest) of a model's parts."""
    pose = part['pose']
    here = move[0] @ rot(*pose[3:6]), move[0] @ np.array(pose[:3], float) + move[1]
    yield name, part, here
    for child, p in part['children'].items():
        yield from walk(child, p, here)


def texels(box, faces, axis, sign, skin):
    """What `skin` paints on a face, by [texel along the higher other axis][texel along the lower one] from the box's low corner."""
    across, up = [k for k in range(3) if k != axis]
    lo, hi = box
    if hi[across] - lo[across] < 1e-4 or hi[up] - lo[up] < 1e-4:
        return None
    # The two sides of a flat box lie on each other; their normals tell them apart.
    level, flat = (lo if sign < 0 else hi)[axis], hi[axis] - lo[axis] < 1e-4
    for nth, face in enumerate(faces):
        points = np.array([v[:3] for v in face], float)
        if np.ptp(points[:, axis]) > 1e-4 or abs(points[0, axis] - level) > 1e-4 or min(np.ptp(points[:, across]), np.ptp(points[:, up])) < 1e-4:
            continue
        if flat and np.cross(points[0] - points[1], points[2] - points[1])[axis] * sign > 0:
            continue
        uv = np.array([v[3:5] for v in face], float) * (skin.shape[1], skin.shape[0])
        a, b = points[:, across] - lo[across], points[:, up] - lo[up]
        m = np.linalg.lstsq(np.c_[a / np.ptp(a), b / np.ptp(b), np.ones(4)], uv, rcond=None)[0]
        n = [max(int(round(np.abs(m[i]).max())), 1) for i in (0, 1)]
        i, j = np.meshgrid((np.arange(n[0]) + 0.5) / n[0], (np.arange(n[1]) + 0.5) / n[1])
        u, v = (i * m[0, k] + j * m[1, k] + m[2, k] for k in (0, 1))
        x, y = (np.floor(c).astype(int).clip(0, s - 1) for c, s in ((u, skin.shape[1]), (v, skin.shape[0])))
        return skin[y, x]
    return None


# ---- what the skins paint ------------------------------------------------------------------------


def nested(inner, outer):
    """Whether a box is another one's second layer: it holds it with at most a texel to spare."""
    return all(inner[0] >= outer[0] - 0.06) and all(inner[1] <= outer[1] + 0.06) and all(extent(outer) - extent(inner) <= 2.01) and volume(outer) > volume(inner)


def drapes(outer, inner):
    """Whether a box is fur over another one's back, open below, as on a sniffer."""
    gaps = [*(inner[0] - outer[0]), *(outer[1] - inner[1])[[0, 2]]]
    return all(0.1 < gap < 1.01 for gap in gaps) and 0 < inner[1][1] - outer[1][1] < 0.3 * extent(inner)[1]


def coat(outer, inner):
    """Whether a box is clothing around another one that hangs on below it."""
    gaps = [*(inner[0] - outer[0]), *(outer[1] - inner[1])[[0, 2]]]
    return all(-0.01 < gap < 1.01 for gap in gaps) and outer[1][1] - inner[1][1] > 4


# The right and the left half of a robe below the waist count as these boxes of its part.
ROBE = tuple(int(v) for v in re.search(r'const ROBE: \[u8; 2\] = \[(\d+), (\d+)\];', FACE_RUST).groups())


# Numbers no box has: the box of a head as the mark of its right and its left eye sees it, all the cloth and skin of a part,
# and the first of those by itself.
EYED, WHOLE, PLANE = (tuple(int(v) for v in re.findall(r'\d+', re.search(rf'const {n}: .*? = (.*?);', FACE_RUST)[1])) for n in ('EYED', 'WHOLE', 'PLANE'))
(WHOLE,), (PLANE,) = WHOLE, PLANE


class Paint:
    """Which texels of a layer's boxes show, whatever skin the mob has."""

    def __init__(self, models, layer):
        self.root = models.layer(layer)
        skins, looks = [models.skin(layer, p) for p in models.skins(layer)], models.looks(layer)
        self.faces, self.blank = {}, set()
        # What some skin paints: a villager's clothes hide more in one climate or trade than in another.
        self.ever, self.mostly = {}, {}
        for name, part, _ in walk('root', self.root):
            own = raw_boxes(part)
            for nth, (box, faces) in enumerate(own):
                found = {(axis, sign): [None if (t := texels(box, faces, axis, sign, s)) is None else t[..., 3] > 25 for s in skins]
                         for axis in range(3) for sign in (-1, 1)}
                found = {side: masks for side, masks in found.items() if masks[0] is not None}
                # A few cats and cows have a part the others leave out: the many count.
                full = [any(masks[i].any() for masks in found.values()) for i in range(len(skins))]
                if 2 * sum(full) <= len(skins):
                    self.blank.add((name, nth))
                    continue
                for side, masks in found.items():
                    worn_too = masks + [texels(box, faces, *side, s)[..., 3] > 25 for s in looks[len(skins):]]
                    self.ever[name, nth, *side], self.mostly[name, nth, *side] = np.logical_or.reduce(worn_too), np.mean(worn_too, 0) > 0.5
                    self.faces[name, nth, *side] = np.logical_and.reduce([m for m, f in zip(masks, full) if f])
                worn = any(nested(other[0], box) or drapes(box, other[0]) for other in own if other is not own[nth])
                own_faces = [self.faces[name, nth, *side] for side in found]
                # Rags over a body and a hood with a gap for the face leave the box below to show.
                if worn and sum(f.sum() for f in own_faces) < (1 if name == 'head' else 0.6) * sum(f.size for f in own_faces):
                    self.blank.add((name, nth))
            # A coat is cloth over the trunk and no trunk.
            self.blank |= {(name, nth) for nth, (box, _) in enumerate(own) if any(coat(box, other[0]) for other in own)}
        self.robe = self.find_robe()

    def find_robe(self):
        """(part, nth, upper edge) of the robe that hangs over the legs whatever the mob wears, its halves put among the faces."""
        body = self.root['children'].get('body')
        if not body or not body['polygons']:
            return None
        inner = raw_boxes(body)[0][0]
        for name, part in (('body', body), ('jacket', body['children'].get('jacket'))):
            for nth, (box, _) in enumerate(raw_boxes(part)) if part else ():
                if not coat(box, inner) or (name, nth, 2, -1) not in self.faces:
                    continue
                tall = self.faces[name, nth, 2, -1].shape[0]
                texel = extent(box)[1] / tall
                waist = math.ceil((inner[1][1] - box[0][1]) / texel - 1e-3)
                halves = {}
                for left in (0, 1):
                    for sign in (-1, 1):
                        front, side = self.faces[name, nth, 2, sign][waist:], self.faces[name, nth, 0, sign][:, waist:]
                        half = front.shape[1] // 2
                        halves[name, ROBE[left], 2, sign] = front[:, half:] if left else front[:, :half]
                        # The two halves have no wall between them.
                        halves[name, ROBE[left], 0, sign] = side if (sign > 0) == bool(left) else np.zeros_like(side)
                # A wound of a leg must have room on it in front and at the side.
                room = lambda f: any(f[y:y + 4, x:x + 3].all() for y in range(f.shape[0] - 3) for x in range(f.shape[1] - 2))
                if all(room(halves[name, ROBE[left], 2, -1]) and room(halves[name, ROBE[left], 0, 2 * left - 1].T) for left in (0, 1)):
                    self.faces.update(halves)
                    return name, nth, float(np.float32(box[0][1] + waist * texel))
        return None


class Cube:
    """`Cube` of mob_wounds.rs."""

    def __init__(self, part, nth, box, rest, faces, paint):
        self.part, self.nth, self.box, self.rest, self.faces, self.paint = part, nth, box, rest, faces, paint
        self.skin, self.planes = None, []

    def boxes(self):
        """The boxes marks lie on: the cloth and the skin of it, or the box itself."""
        return self.planes or [self]

    @property
    def size(self):
        return extent(self.box)

    def turn(self):
        """From the cube's own space to the model's, at rest."""
        m = np.eye(3)
        for one in self.rest:
            m = rot(*one) @ m
        return m


class Shape:
    """`Geometry` of mob_wounds.rs for one layer: which box each name of `model_parts` is."""

    def __init__(self, root, shape, paint=None, horned=False):
        self.root, self.paint, self.horned, self.parts = root, paint, horned, {}
        for name in dict.fromkeys(n for part, _ in PARTS for n in model_parts(shape, part)):
            cube = self.cube_of(name)
            if cube:
                self.parts[name] = cube
        # The young armadillo's front legs are named the wrong way round.
        for left, right in re.findall(r'\("(left_\w*leg)", "(right_\w*leg)"\)', RUST):
            here, there = (self.root['children'].get(n) for n in (left, right))
            if here and there and here['pose'][0] < there['pose'][0]:
                crossed = {right: self.parts.pop(left, None), left: self.parts.pop(right, None)}
                self.parts.update({n: c for n, c in crossed.items() if c})

    def boxes(self, name, part):
        return [(nth, box, faces) for nth, (box, faces) in enumerate(raw_boxes(part)) if not self.paint or (name, nth) not in self.paint.blank]

    def find(self, name, part=None):
        part = part or self.root
        if name in part['children']:
            child = part['children'][name]
            return child, [rotation(child), rotation(part)]
        for child in part['children'].values():
            found = self.find(name, child)
            if found:
                return found[0], found[1] + [rotation(part)]
        return None

    def main_cube(self, name, part, rest):
        own = last_max(self.boxes(name, part), lambda b: volume(b[1]))
        make = lambda box: Cube(name, own[0], box, rest, own[2], self.paint)
        if own and extent(own[1]).min() >= 2:
            return make(own[1])
        # A head hangs below some bodies and is none of them.
        below = [self.main_cube(child, p, [rotation(p)] + rest) for child, p in part['children'].items() if child != 'head' or name == 'head']
        below = last_max([c for c in below if c], lambda c: volume(c.box))
        if own and below and volume(below.box) > volume(own[1]):
            return below
        return make(own[1]) if own else below

    def muzzle(self, head):
        skull = self.skull(head)
        if not skull:
            return None
        middle = lambda b: (b[0][0] + b[1][0]) / 2
        out = [b for b in self.boxes(skull.part, self.find(skull.part)[0]) if b[1][0][2] < skull.box[0][2] - 0.5
               and all(extent(b[1]) >= (1.9, 0.9, 0.9)) and abs(middle(b[1]) - middle(skull.box)) < 0.6]
        out = min(out, key=lambda b: b[1][0][2], default=None)
        return out and Cube(skull.part, out[0], out[1], skull.rest, out[2], self.paint)

    def skull(self, head):
        main = self.cube_of(head)
        if not main:
            return None
        fits = [b for b in self.boxes(main.part, self.find(main.part)[0]) if extent(b[1]).min() > 2.99]
        top = min(fits, key=lambda b: (b[1][0][1], -volume(b[1])), default=None)
        return Cube(main.part, top[0], top[1], main.rest, top[2], self.paint) if top else main

    def ear_box(self, head, left):
        if self.horned:
            return None
        name = 'left_ear' if left else 'right_ear'
        found = self.find(name)
        if found:
            return self.main_cube(name, *found)
        skull = self.skull(head)
        if not skull:
            return None
        centre = sum(skull.box)[0] / 2
        for name in (skull.part, head):
            part, rest = self.find(name)
            beside = [b for b in self.boxes(name, part) if (sum(b[1])[0] / 2 - centre) * (1 if left else -1) >= 1]
            if beside:
                ear = last_max(beside, lambda b: volume(b[1]))
                return Cube(name, ear[0], ear[1], rest, ear[2], self.paint)
        return None

    def robe(self, left):
        """Half of the robe over the legs, from the waist down."""
        if not self.paint or not self.paint.robe:
            return None
        name, nth, top = self.paint.robe
        part, rest = self.find(name)
        box, faces = raw_boxes(part)[nth]
        lo, hi = box[0].copy(), box[1].copy()
        (lo if left else hi)[0] = (lo[0] + hi[0]) / 2
        lo[1] = top
        return Cube(name, ROBE[left], (lo, hi), rest, faces, self.paint)

    def cube_of(self, name):
        if ':' not in name:
            found = self.find(name)
            return found and self.main_cube(name, *found)
        group, side = name.split(':')
        if group == 'robe':
            return self.robe(side == 'left')
        if side == 'muzzle':
            return self.muzzle(group)
        if side in ('face', 'side'):
            return self.skull(group)
        if side.endswith('_ear'):
            return self.ear_box(group, side == 'left_ear')
        found = self.find(group)
        if not found:
            return None
        part, rest = found
        if not part['polygons']:
            # The young ones hold both arms in one part below.
            below = next(((n, p) for n, p in part['children'].items() if len(raw_boxes(p)) > 1), None)
            if not below:
                return None
            group, part, rest = below[0], below[1], [rotation(below[1])] + rest
        if side == 'left' and 'left_shoulder' in part['children']:
            # The crossed left sleeve of an illager is a part of its own.
            sleeve = part['children']['left_shoulder']
            return self.main_cube('left_shoulder', sleeve, [rotation(sleeve)] + rest)
        across = lambda b: b[1][0][0] + b[1][1][0]
        own = self.boxes(group, part)
        if not own:
            return None
        box = last_max(own, across) if side == 'left' else min(own, key=across)
        return Cube(group, box[0], box[1], rest, box[2], self.paint)


# ---- eyes and ears -------------------------------------------------------------------------------

SIDES = {'front': (2, -1, (1, 1)), 'right': (0, -1, (1, 1)), 'left': (0, 1, (1, 1)), 'top': (1, -1, (2, -1))}


def side_of(cube, side):
    axis, sign, down = SIDES[side]
    return Grid(*cube.box, axis, sign, down)


def seen(grid, face):
    """A `texels` array by [row][column] of a grid."""
    turned = face if grid.down[0] > grid.right[0] else np.swapaxes(face, 0, 1)
    return turned[::grid.down[1], ::grid.right[1]]


def tone(test):
    """A tone by its lightest and darkest channel and its red, green and blue."""
    return lambda p: test(p[..., :3].max(-1).astype(int), p[..., :3].min(-1).astype(int), *(p[..., i].astype(int) for i in range(3)))


BLACK = tone(lambda hi, lo, r, g, b: hi <= 0x0b)
INK = tone(lambda hi, lo, r, g, b: hi <= 0x3b)
DARK = tone(lambda hi, lo, r, g, b: hi <= 0x35)
SHADE = tone(lambda hi, lo, r, g, b: hi <= 0x5a)
BROWN = tone(lambda hi, lo, r, g, b: hi <= 0x78)
GREY = tone(lambda hi, lo, r, g, b: (hi <= 0x7a) & (hi - lo <= 0x10))
WHITE = tone(lambda hi, lo, r, g, b: lo >= 0xe0)
CREAM = tone(lambda hi, lo, r, g, b: r >= 0xef)
RED = tone(lambda hi, lo, r, g, b: (r >= 0x90) & (np.maximum(g, b) <= 0x30))
WINE = tone(lambda hi, lo, r, g, b: g <= 4)
GREEN = tone(lambda hi, lo, r, g, b: (g >= r + 0x20) & (g >= b + 0x20) & (g >= 0x60))
GLOW = tone(lambda hi, lo, r, g, b: (r >= 0x80) & (g >= 0xe8))


def between(axis):
    """Unlike both its neighbours along an axis (0 is up and down)."""
    def test(p):
        q = np.pad(p[..., :3].astype(int), [(1, 1) if k == axis else (0, 0) for k in range(3)], mode='edge')
        gap = np.abs(np.diff(q, axis=axis)).sum(-1)
        n = p.shape[axis]
        return np.minimum(np.take(gap, range(n), axis), np.take(gap, range(1, n + 1), axis)) > 70
    return test


def alone(p):
    return between(0)(p) & between(1)(p)


def any_of(*tests):
    return lambda p: np.logical_or.reduce([t(p) for t in tests])


# The side of the head a kind's eyes are painted on and what sets them off from its fur: a tone each has, and one beside it.
EYES = {
    'cow': ('front', BLACK, WHITE), 'mooshroom': ('front', DARK), 'pig': ('front', BLACK, WHITE), 'sheep': ('front', BLACK, WHITE),
    'goat': ('right', DARK), 'wolf': ('front', any_of(DARK, RED), any_of(WHITE, RED)), 'cat': ('front', between(0)), 'ocelot': ('front', between(0)),
    'fox': ('front', INK, WHITE), 'polar_bear': ('front', DARK), 'panda': ('front', alone), 'camel': ('right', BROWN),
    'hoglin': ('top', WHITE), 'zoglin': ('top', any_of(WHITE, GREY)), 'creeper': ('front', SHADE), 'turtle': ('right', DARK, WHITE),
    'rabbit': ('front', between(1)), 'ravager': ('front', WHITE, GREEN), 'sniffer': ('right', DARK), 'armadillo': ('right', INK),
    'horse': ('right', BLACK, WHITE), 'donkey': ('right', BLACK, WHITE), 'mule': ('right', BLACK, WHITE), 'zombie_horse': ('right', BLACK),
    'skeleton_horse': ('right', GREY), 'llama': ('front', DARK), 'trader_llama': ('front', DARK), 'drowned': ('front', GLOW),
    'skeleton': ('front', GREY), 'stray': ('front', WHITE), 'bogged': ('front', CREAM), 'parched': ('front', CREAM),
    'wither_skeleton': ('front', BLACK), 'zombified_piglin': ('front', any_of(GREY, WHITE)), 'piglin': ('front', WHITE), 'piglin_brute': ('front', WHITE),
    'enderman': ('front', WHITE), 'iron_golem': ('front', WINE), 'spider': ('front', any_of(RED, WINE)), 'cave_spider': ('front', any_of(RED, WINE)),
    'chicken': ('front', BLACK), 'parrot': ('right', BLACK), 'strider': ('front', BLACK, WHITE),
    'zombie': ('front', DARK), 'husk': ('front', DARK), 'giant': ('front', DARK),
    **{k: ('front', WHITE) for k in ('villager', 'wandering_trader', 'witch', 'pillager', 'vindicator', 'evoker', 'illusioner', 'zombie_villager')},
}
# On a face without a snout the texels of nose and jaw beside the eyes, across and down on the front of the head.
FLAT = {
    'cat#persian': {'nose': (2, 1, 1, 1), 'jaw': (1, 3, 3, 1)}, 'cat_baby#persian': {'nose': (2, 1, 1, 1), 'jaw': (1, 3, 3, 1)},
    'rabbit#main': {'nose': (2, 1, 1, 2)}, 'rabbit_baby#main': {'nose': (2, 1, 1, 2), 'jaw': (1, 3, 3, 1)},
}
# A spider has eight; the two big ones count.
BIGGEST = ('spider', 'cave_spider')
# These have the white of the eye beside a pupil of any colour.
WITH_PUPIL = ('villager', 'wandering_trader', 'witch', 'pillager', 'vindicator', 'evoker', 'illusioner', 'zombie_villager')
# Ears painted on the side of the head; what stands beside such a head are horns.
PAINTED_EARS = {kind: lambda p: np.abs(p[..., :3] - np.median(p[..., :3].reshape(-1, 3), 0)).sum(-1) > 60 for kind in ('cow', 'mooshroom', 'pig')}
PAINTED_EARS['sheep'] = lambda p: np.ptp(p[..., :3].astype(int), -1) > 0x18


def patches(mask):
    """The connected texels of a mask, as sets of (column, row)."""
    left, out = {(int(x), int(y)) for y, x in np.argwhere(mask)}, []
    while left:
        grown, edge = set(), [left.pop()]
        while edge:
            x, y = edge.pop()
            grown.add((x, y))
            near = {(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)} & left
            left -= near
            edge += near
        out.append(grown)
    return out


def around(patch):
    xs, ys = zip(*patch)
    return min(xs), min(ys), max(xs) - min(xs) + 1, max(ys) - min(ys) + 1


class Skin:
    """What a layer's skins show: where the eyes and ears are, and which boxes and texels are painted."""

    def __init__(self, models, kind, shape, young, wool=None, layer='main'):
        self.kind, self.young, self.horns = kind, young, kind in PAINTED_EARS
        self.layer = f'{kind}{"_baby" if young else ""}#{"wool" if wool else layer}'
        self.models, self.paint, self.open, self.zones = models, Paint(models, self.layer), {}, {}
        # How much of the time each texel of a face is seen, for `find_zones`.
        self.free = {}
        self.shape = Shape(self.paint.root, shape, self.paint, self.horns)
        self.skins = [models.skin(self.layer, p) for p in models.skins(self.layer)]
        parts = self.shape.parts
        self.head = parts.get('head:face') or parts['body']
        self.flat = FLAT.get(self.layer, {})
        if wool:
            self.eyes, self.eye_texels = wool.eyes, wool.eye_texels
        else:
            self.eye_texels = self.find_eyes()
            self.eyes = tuple((side, around(at)) for side, at in self.eye_texels)
        self.cut_eyes()
        if wool:
            self.ears = tuple((side, self.moved(wool, side, at)) for side, at in wool.ears)
        else:
            self.ears = self.find_ears()
            self.tuck_in()
        # The box they are on.
        self.ear_box = parts['head:side'].nth if 'head:side' in parts else 0

    def cut_eyes(self):
        """No mark but its own is painted on an eye: the texels of both count as bare, for the mark of one those of the other."""
        part, nth = self.head.part, self.head.nth
        for axis in range(3):
            for sign in (-1, 1):
                face = self.paint.faces.get((part, nth, axis, sign))
                if face is None:
                    continue
                for own, ids in ((None, nth), (0, EYED[0]), (1, EYED[1])):
                    left = face.copy()
                    for i, (side, at) in enumerate(self.eye_texels):
                        grid = side_of(self.head, side)
                        if i != own and (grid.axis, grid.sign) == (axis, sign):
                            for x, y in at:
                                seen(grid, left)[y, x] = False
                    self.paint.faces[part, ids, axis, sign] = left

    def tuck_in(self):
        """What the body and the head hide of the legs and the ears at rest counts as bare."""
        head = {(c.part, c.nth) for name in ('head', 'head:face', 'body') if (c := self.shape.parts.get(name))}
        boxes, where, painted = {}, {}, dict(self.paint.faces)
        for name, part, move in walk('root', self.shape.root):
            where[name] = move
            boxes.update({(name, nth): box for nth, (box, _) in enumerate(raw_boxes(part))})
        covers = [(key, boxes[key[:2]], face, where[key[0]]) for key, face in self.paint.ever.items()
                  if key[0] == 'head' or not re.search(r'leg|arm|ear|tail|chest|cube', key[0])]
        for name, cube in self.shape.parts.items():
            leg, up = name.endswith('leg'), np.abs(cube.turn()[1])
            if not leg and not name.endswith('ear'):
                continue
            if (cube.part, cube.nth) in head:
                continue
            # Marks lie on the sides of a leg that stands and on the upper side of one that lies.
            lies = cube.size[up.argmax()] * 1.6 < cube.size.max()
            faces = {key: face & ~self.covered(key, boxes[key[:2]], face, where, covers) for key, face in painted.items() if key[:2] == (cube.part, cube.nth)}
            # One hidden row is no matter.
            lost = [(painted[key] & ~face).mean() for key, face in faces.items() if leg and (up[key[2]] > 0.5) == lies]
            if not leg or 1.5 / cube.size.max() < max(lost, default=0):
                self.paint.faces.update(faces)

    @staticmethod
    def covered(key, box, face, where, covers):
        """The texels of a face inside another box or with its painted side less than four texels before them."""
        *own, axis, sign = key
        (turn, at), out = where[key[0]], np.zeros(face.shape, bool)
        ray = turn[:, axis] * sign
        across, down = [k for k in range(3) if k != axis]
        for row, column in np.ndindex(face.shape):
            p = np.zeros(3)
            p[axis] = (box[0] if sign < 0 else box[1])[axis]
            p[across] = box[0][across] + (column + 0.5) / face.shape[1] * extent(box)[across]
            p[down] = box[0][down] + (row + 0.5) / face.shape[0] * extent(box)[down]
            p = turn @ p + at
            for (part, nth, k, s), over, shows, (m, t) in covers:
                q, way = m.T @ (p - t), m.T @ ray
                if [part, nth] == own or way[k] * s < 0.3:
                    continue
                far = ((over[0] if s < 0 else over[1])[k] - q[k]) / way[k]
                near = far < 4 or all(over[0] - 1e-3 < q) and all(q < over[1] + 1e-3)
                hit = [((q + far * way)[i] - over[0][i]) / extent(over)[i] for i in range(3) if i != k]
                if 0.02 < far and near and all(0 <= v < 1 for v in hit) and shows[int(hit[1] * shows.shape[0]), int(hit[0] * shows.shape[1])]:
                    out[row, column] = True
                    break
        return out

    def view(self, cube, side, skin):
        grid = side_of(cube, side)
        return seen(grid, texels(raw_boxes(self.shape.find(cube.part)[0])[cube.nth][0], cube.faces, grid.axis, grid.sign, skin))

    def both(self, side):
        """Each skin's texels on the animal's right and, turned over, on its left."""
        out = []
        for skin in self.skins:
            right = self.view(self.head, side, skin)
            out.append((right, (self.view(self.head, 'left', skin) if side == 'right' else right)[:, ::-1]))
        return out

    def find_eyes(self):
        side, *tones = EYES[self.kind]
        tones = [tones[0], any_of(*tones)]
        pairs = self.both(side)
        h, w = pairs[0][0].shape[:2]
        half = w if side == 'right' else w // 2
        # In four skins of five: some draw a brow or a patch of fur there.
        vote = lambda test, i: (np.mean([test(p[i]) & (p[i][..., 3] > 25) for p in pairs], 0) >= 0.8)[:, :half]
        sure = [{(int(x), int(y)) for y, x in np.argwhere(vote(tones[0], i))} for i in (0, 1)]
        right, left = ([p for p in patches(vote(tones[1], i)) if p & sure[i]] for i in (0, 1))
        twins = [(r, l) for r in right for l in left if r & l]
        assert twins, (self.layer, 'no eyes')
        best = max if self.kind in BIGGEST else min
        r, l = best(twins, key=lambda t: len(t[0]) if self.kind in BIGGEST else (around(t[0])[1], around(t[0])[0]))
        if self.kind in WITH_PUPIL:
            r, l = ({*e, *((x + 1, y) for x, y in e)} for e in (r, l))
        turned = {(w - 1 - x, y) for x, y in l}
        return (side, sorted(r)), ('left' if side == 'right' else side, sorted(turned))

    def find_ears(self):
        """The painted ear, else a person's: in the middle of the side of the head, level with the eyes."""
        pairs = self.both('right')
        h, w = pairs[0][0].shape[:2]
        if self.horns:
            ear = PAINTED_EARS[self.kind]
            votes = np.mean([ear(r) & ear(l) for r, l in pairs], 0) >= 0.5
            votes[h * 3 // 4:] = False
            found = [p for p in patches(votes) if len(p) >= 3]
            if found:
                x, y, wide, high = around(max(found, key=len))
                return ('right', (x, y, wide, high)), ('left', (w - x - wide, y, wide, high))
        side, (_, y, _, _) = self.eyes[0]
        wide, high = min(2, w), min(2, h)
        at = min(even(w / 2), w - wide), min(y if side != 'top' else (h - 1) // 2, h - high), wide, high
        return tuple((side, self.shown(side, at if side == 'right' else (w - at[0] - wide, *at[1:]))) for side in ('right', 'left'))

    def shown(self, side, at):
        """The place nearest to `at` whose texels are all painted and no eye, or as many as can be."""
        mask, (x, y, w, h) = self.mask(self.head, side_of(self.head, side)), at
        if mask is None:
            return at
        places = [(a, b) for b in range(mask.shape[0] - h + 1) for a in range(mask.shape[1] - w + 1)]
        bare = lambda p: int((~mask[p[1]:p[1] + h, p[0]:p[0] + w]).sum())
        return (*min(places, key=lambda p: (bare(p), abs(p[0] - x) + abs(p[1] - y))), w, h)

    def moved(self, under, side, at):
        """The same place on the wool that lies over it."""
        inner, outer = side_of(under.head, side), side_of(self.head, side)
        x, y = (float((inner.point((0, 0), 0) - outer.point((0, 0), 0))[k] * s) for k, s in (outer.right, outer.down))
        n = [int(round(v)) for v in outer.size]
        lo = [max(even(o + v), 0) for o, v in zip((x, y), at)]
        size = [min(at[i + 2], n[i] - lo[i]) for i in (0, 1)]
        return self.shown(side, (*lo, *size))

    def mask(self, cube, grid, nth=None):
        """The painted texels of a face by [row][column], or None when all are."""
        face = self.paint.faces.get((cube.part, cube.nth if nth is None else nth, grid.axis, 1 if grid.sign > 0 else -1))
        return None if face is None or face.all() else seen(grid, face)

    def opened(self, cube, grid, nth):
        """The texels [row][column] of a face a player can see and a mark may lie on, or None when all are."""
        return self.open.get((cube.part, nth, grid.axis, 1 if grid.sign > 0 else -1, grid.down))
