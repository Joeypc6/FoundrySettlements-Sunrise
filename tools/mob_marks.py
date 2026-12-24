"""Where src/engine/mob_wounds.rs lays each mark on a mob, texel for texel: `spot_of`, `limb_of`, `place`, `bandage`,
`frost` and `laid` of that file in Python, for the sheets (render_injuries.py) and the check (make_mob_faces.py)."""
import json
import math
import re

import numpy as np

from mob_models import CODES, PARTS, ROOT, RUST, Skin, last_max, model_parts, side_of
from wound_grid import Grid, even, pick

SIZES = {'tiny': ((2, 2), 2), 'small': ((3, 4), 3), 'large': ((6, 6), 4)}
OFFSET, STEP, BANDAGE, OUTER = (float(re.search(rf'\nconst {n}: f32 = ([\d.]+);', RUST)[1]) for n in ('OFFSET', 'STEP', 'BANDAGE', 'OUTER'))
SPOTS = dict(PARTS)


def plan(kind):
    """The body plan parts of a kind that a wound can show on."""
    health = ROOT / 'data/foundry_settlements/foundry_health'
    own = json.loads((health / f'{kind}.json').read_text(encoding='utf-8')) if (health / f'{kind}.json').exists() else {}
    name = own.get('body', '').partition(':')[2] or own.get('body', '')
    if not (health / f'body/{name}.json').exists():
        # The plan of a person is in the code.
        return [n for n in CODES if not re.match(r'front|rear|leg_|thorax|tail|beak|.*(antenna|sensor)', n)]
    parts = []

    def walk(part):
        if isinstance(part, dict):
            if 'name' in part and not part.get('inside'):
                parts.append(re.sub(r'_(finger|toe)_\d$', r'_\1', part['name']))
            for v in part.values():
                walk(v)
        elif isinstance(part, list):
            for v in part:
                walk(v)

    walk(json.loads((health / f'body/{name}.json').read_text(encoding='utf-8')))
    return [n for n in dict.fromkeys(parts) if n in CODES]


def lifted(function, kind, part):
    """What `skin_over` or `clothing_over` says of a part of a kind: how far out a mark on it lies, or None."""
    groups = {'torso': ('torso', 'thorax'), 'arm': ('left_arm', 'right_arm'), 'leg': ('left_leg', 'right_leg', 'left_foot', 'right_foot')}
    body = re.search(rf'\nfn {function}\(.*?\n}}', RUST, re.S)[0]
    for kinds, guard, value in re.findall(r'\n        ((?:"\w+"(?: \| )?)+)(?: if (.+?))? => (.+?),(?=\n)', body):
        if kind not in re.findall(r'\w+', kinds):
            continue
        when = lambda text: ('on_head' in text and on_head(part)) or part in re.findall(r'"(\w+)"', text) or any(part in groups.get(w, ()) for w in re.findall(r'\b[a-z]+\b', re.sub('".*?"', '', text)))
        if guard and not when(guard):
            continue
        covered, _, lift = value.strip('()').rpartition(', ')
        if not covered or covered == 'true' or when(covered):
            return OUTER if lift == 'OUTER' else float(lift)
        return None
    return None


def unit(k, s=1.0):
    v = np.zeros(3)
    v[k] = s
    return v


def downward(cube, among):
    turn = cube.turn()
    along = [(k, turn @ unit(k)) for k in among]
    way = 1 if any(abs(v[1]) > 0.5 for _, v in along) else 2
    k, v = last_max(along, lambda a: abs(a[1][way]))
    return k, -1 if v[way] < 0 else 1


def on_head(part):
    return part.endswith(('head', 'eye', 'ear', 'nose', 'jaw', 'beak', 'antenna', 'sensor'))


def limb_of(part, cube):
    """(axis, sign, whether it lies) or None."""
    if not part.endswith(('leg', 'foot', 'toe', 'arm', 'hand', 'finger')):
        return None
    size = cube.size
    up, sign = downward(cube, (0, 1, 2))
    long = last_max(range(3), lambda k: size[k])
    if size[up] * 1.6 >= size[long]:
        return up, sign, False
    slope = (cube.turn() @ unit(long))[1]
    out = slope if abs(slope) > 0.3 else cube.box[0][long] + cube.box[1][long]
    return long, -1 if out < 0 else 1, True


def rows(spot, limb, woolly, height):
    foot = max(math.floor(height - max(even(height * 0.25), 1 if height < 4 else 2)), 0)
    if spot == 'Foot':
        return foot, height
    if spot == 'Tip':
        return max(math.floor(height - 2), foot), height
    if spot == 'Any' and limb and height >= 2:
        return min(math.ceil(height * 0.55), foot - 2) if woolly else 0, foot
    return 0, height


def painted(cube, grid, within):
    """The painted parts of a rectangle on a face, row by row."""
    x, y, w, h = within
    mask = cube.skin.mask(cube, grid)
    if mask is None:
        return [within]
    down, across = mask.shape
    a, b = grid.size[0] / across, grid.size[1] / down
    out = []
    for row in range(down):
        top, bottom = max(row * b, y), min((row + 1) * b, y + h)
        column = 0
        while bottom - top > 1e-3 and column < across:
            first = column
            while column < across and mask[row, column]:
                column += 1
            left, right = max(first * a, x), min(column * a, x + w)
            if right - left > 1e-3:
                out.append((left, top, right - left, bottom - top))
            column += 1
    return out


def share(cube, grid, within):
    return sum(r[2] * r[3] for r in painted(cube, grid, within))


class Placement:
    def __init__(self, grid, at, size, area):
        self.grid, self.at, self.size, self.area = grid, at, size, area

    def reach(self, limb):
        return (0, self.area[1], self.grid.size[0], self.area[3]) if limb else (0, 0, *self.grid.size)

    def canvas(self, limb):
        (x, y), ((w, h), _), (_, top, right, high) = self.at, SIZES[self.size], self.reach(limb)
        return x, y, min(w, right - x), min(h, top + high - y)


class Body:
    """`Geometry` of a kind, adult or young, and what `submit` does with a mark on it."""

    def __init__(self, models, kind, shape, young, shorn=True):
        self.kind, self.shape, self.young, self.woolly = kind, shape, young, False
        self.skin = Skin(models, kind, shape, young)
        self.skins, self.parts = [self.skin], dict(self.skin.shape.parts)
        for cube in self.parts.values():
            cube.skin = self.skin
        if kind == 'sheep' and not shorn:
            wool = Skin(models, kind, shape, young, self.skin)
            for name in ('head', 'head:side', 'body'):
                if name in wool.shape.parts:
                    self.parts[name] = wool.shape.parts[name]
                    self.parts[name].skin = wool
            self.skins.append(wool)
            self.woolly = not young

    def find(self, part):
        """The `model_parts` name a body plan part is drawn on, and its box."""
        return next(((n, self.parts[n]) for n in model_parts(self.shape, part) if n in self.parts), (None, None))

    def spot(self, part, on, cube):
        """`spot_of`: a word, (across, down), ('ear box', left) or (side, rectangle, left)."""
        spot = SPOTS[part]
        if spot.startswith('Face'):
            left = 'true' in spot
            if 'Ear' in spot and on.endswith('_ear'):
                return 'ear box', left
            side, at = (cube.skin.ears if 'Ear' in spot else cube.skin.eyes)[left]
            return side, at, left
        if spot.startswith('Front'):
            across, down = (float(v) for v in re.findall(r'[\d.]+', spot))
            return (0.2 if self.shape == 'Folk' and on == 'head:face' else across), down
        return spot

    @staticmethod
    def faces(cube, limb):
        out = []
        for k in range(3):
            down = limb[:2] if limb and limb[0] != k else downward(cube, ((k + 1) % 3, (k + 2) % 3))
            for sign in (-1, 1):
                grid = Grid(*cube.box, k, sign, down)
                if min(grid.size) >= 0.99:
                    out.append((cube.turn() @ unit(k, sign), grid))
        return out

    @staticmethod
    def settle(cube, limb, total, first, place):
        most, best = 0.0, place(first)
        if not cube.skin.has_holes(cube):
            return best
        for index in range(total):
            at = place((first + index) % total)
            canvas = at.canvas(limb)
            shown = share(cube, at.grid, canvas)
            if shown > canvas[2] * canvas[3] - 0.01:
                return at
            if shown > most + 0.01:
                most, best = shown, at
        return best

    def place(self, part, seed):
        """(name, cube, spot, limb, placement) of a mark, or None."""
        on, cube = self.find(part)
        if not cube:
            return None
        spot, limb = self.spot(part, on, cube), limb_of(part, cube)
        at = self.placed(cube, CODES[part], part, spot, limb, seed)
        return at and (on, cube, spot, limb, at)

    def placed(self, cube, code, part, spot, limb, seed):
        if isinstance(spot, tuple) and isinstance(spot[0], str):
            if spot[0] == 'ear box':
                sides = [side_of(cube, s) for s in ('top', 'left' if spot[1] else 'right', 'front')]
                grid = last_max(sides, lambda g: 0 if min(g.size) < 0.99 else share(cube, g, (0, 0, *g.size)))
                area, narrow = (0, 0, *grid.size), False
            else:
                side, area, left = spot
                grid, narrow = side_of(cube, side), left and area[2] < 2
            n = [max(math.floor(area[i + 2] - 2 + 1.001), 1) for i in (0, 1)]
            origin = area[0] + area[2] - 2 if narrow else area[0], area[1]

            def put(index):
                step = index % n[0], index // n[0]
                return Placement(grid, tuple(max(min(origin[i] + step[i], math.floor(grid.size[i] - 2)), 0) for i in (0, 1)), 'tiny', area)

            return self.settle(cube, False, n[0] * n[1], pick(n[0] * n[1], seed, code), put)
        faces = self.faces(cube, limb)
        if isinstance(spot, tuple):
            grid = min(faces, key=lambda f: f[0][2])[1]
            room = [max(span - 2, 0) for span in grid.size]
            aim = x, y = [math.floor(s * span + 1e-3) for s, span in zip(spot, room)]
            if cube.skin.mask(cube, grid) is not None:
                places = [(a, b) for b in range(math.floor(room[1]) + 1) for a in range(math.floor(room[0]) + 1)]
                places = [p for p in places if share(cube, grid, (*p, 2, 2)) > 1.99]
                x, y = min(places, key=lambda p: abs(p[0] - aim[0]) + abs(p[1] - aim[1]), default=aim)
            return Placement(grid, (x, y), 'tiny', (x, y, min(2, grid.size[0] - x), min(2, grid.size[1] - y)))
        largest = 'tiny' if spot != 'Any' else 'large' if part in ('torso', 'thorax') else 'small'
        rooms = []
        for normal, grid in faces:
            if not (grid.axis != limb[0] and normal[1] < -0.5 if limb and limb[2] else abs(normal[1]) < 0.7 if limb else normal[1] < 0.7):
                continue
            first, last = rows(spot, bool(limb), self.woolly, grid.size[1])
            order = ['large', 'small', 'tiny']
            size = next((s for s in order[order.index(largest):] if all(SIZES[s][0][i] <= (grid.size[0], last - first)[i] + 1e-3 for i in (0, 1))), 'tiny')
            w, h = max(grid.size[0] - SIZES[size][0][0], 0), max(last - SIZES[size][0][1], first)
            top = math.floor(first)
            n = lambda span: math.floor(span + 1.001)
            middle = spot == 'Tip'
            rooms.append((grid, size, math.floor(w / 2) if middle else 0, top, 1 if middle else n(w), 1 if middle else n(h - top), (0, first, grid.size[0], last - first)))
        total = sum(r[4] * r[5] for r in rooms)
        if not total:
            return None

        def put(index):
            for grid, size, x, y, across, down, area in rooms:
                if index < across * down:
                    return Placement(grid, (x + index % across, y + index // across), size, area)
                index -= across * down

        return self.settle(cube, bool(limb), total, pick(total, seed, code), put)

    # ---- what is laid there ----

    @staticmethod
    def strip(cube, grid, x, w, y, h, ends, edge, start, lift):
        return [q for rect in painted(cube, grid, (x, y, w, h)) for q in grid.strip(x, w, y, h, ends, edge, start, lift, rect)]

    @staticmethod
    def decal(cube, at, corner, size, reach, lift):
        return [q for rect in painted(cube, at.grid, reach) for q in at.grid.decal(corner, size, lift, rect)]

    def ring(self, cube, long, band, lift):
        out, start = [], 0.0
        a, b = (long + 1) % 3, (long + 2) % 3
        for k, sign in ((a, -1), (b, 1), (a, 1), (b, -1)):
            grid = Grid(*cube.box, k, sign, (long, 1))
            out += self.strip(cube, grid, 0, grid.size[0], *band, (0, 1), (0, 1), start, lift)
            start += grid.size[0]
        return out

    def bandage(self, part, cube, spot, limb, at, lift):
        (x, y), ((w, h), _), grid, size = at.at, SIZES[at.size], at.grid, cube.size
        left, right = max(x - 1, 0), min(x + w + 1, grid.size[0])
        pad = lambda: self.strip(cube, grid, left, right - left, y, min(h, grid.size[1] - y), (0, 1), (0, 1), 0, lift + STEP / 2)
        if on_head(part):
            up, sign = downward(cube, (0, 1, 2))
            return (self.ring(cube, up, (1 if sign > 0 else size[up] - 3, 2), lift) if size[up] >= 6 else []) + pad()
        long = limb[0] if limb else last_max(range(3), lambda k: size[k])
        high = (6 if at.size == 'large' else 4) if spot == 'Any' else 2 if spot == 'Tip' else 3
        end = lambda row: grid.point((0, row), 0)[long] - cube.box[0][long]
        first, last = sorted((end(at.area[1]), end(at.area[1] + at.area[3]))) if limb else (0, size[long])
        high = min(high, last - first)
        start = even(grid.point((x + w / 2, y + h / 2), 0)[long] - cube.box[0][long] - high / 2)
        return self.ring(cube, long, (max(min(start, last - high), first), high), lift) + (pad() if grid.axis == long else [])

    def frost(self, part, cube, spot, limb, at, lift):
        lay = lambda grid, x, y, w, h, ends: self.strip(cube, grid, x, w, y, h, ends, (2, 2), CODES[part] & 15, lift)
        if isinstance(spot, tuple):
            return lay(at.grid, *at.area, (0, 0))
        head, out = on_head(part), []
        _, first, _, own = at.area
        for normal, grid in self.faces(cube, limb):
            w, h = grid.size
            under, top = normal[1] > 0.7, normal[1] < -0.7
            if limb and grid.axis == limb[0]:
                if spot == 'Any' or grid.sign != limb[1]:
                    continue
                start, end, ends = 0, h, (0, 0)
            elif limb:
                start, end, ends = {'Tip': (h - 1, h, (0, 0)), 'Foot': (first, h, (1, 0)),
                                    'Any': (max(even(h * 0.25), first) if own > 2 else first, first + own, (1, 1))}[spot]
            elif head and not under and not top:
                start, end, ends = even(h * 0.6), h, (1, 0)
            elif not head and top:
                start, end, ends = 0, h, (0, 0)
            elif not head and not under:
                start, end, ends = 0, even(h * 0.5), (0, 2)
            else:
                continue
            if end - start >= 1:
                out += lay(grid, 0, start, w, end - start, ends if sum(ends) <= end - start else (0, 0))
        return out

    def over(self, part):
        """How far out the clothes a kind always wears over a part sit, or None."""
        return lifted('clothing_over', self.kind, part)

    def laid(self, found, part, shape, frame, order):
        """The quads of one sprite of a mark, `frame` its corner from the canvas and its size."""
        on, cube, spot, limb, at = found
        over = self.over(part)
        base = (over if over is not None else lifted('skin_over', self.kind, part) or 0.0) + OFFSET + STEP * order
        if shape == 'wrap':
            return self.bandage(part, cube, spot, limb, at, base + BANDAGE)
        if shape == 'frost':
            return self.frost(part, cube, spot, limb, at, base)
        (dx, dy), size = frame
        reach = at.reach(bool(limb) and shape in ('decal', 'stain'))
        return self.decal(cube, at, (at.at[0] + dx, at.at[1] + dy), size, reach, base + (BANDAGE + STEP * 0.75 if shape == 'stain' else 0))
