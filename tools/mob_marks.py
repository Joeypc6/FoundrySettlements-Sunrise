"""Where src/engine/mob_wounds.rs lays each mark on a mob, texel for texel: `spot_of`, `limb_of`, `place`, `dressing`,
`frost`, `stain` and `laid` of that file in Python, for the sheets (render_injuries.py) and the check (make_mob_faces.py)."""
import json
import math
import re
from functools import lru_cache, reduce

import numpy as np

from mob_models import CODES, EYED, PARTS, ROOT, RUST, WORN, Skin, last_max, model_parts, side_of
from mob_sight import Sight, lay_planes
from mob_zones import find_zones
from wound_grid import Grid, even, pick, stride

SIZES = {'tiny': ((2, 2), 2), 'small': ((3, 4), 3), 'large': ((6, 6), 4)}
OFFSET, STEP, BANDAGE, OUTER = (float(re.search(rf'\nconst {n}: f32 = ([\d.]+);', RUST)[1]) for n in ('OFFSET', 'STEP', 'BANDAGE', 'OUTER'))
SPOTS = dict(PARTS)
# The two looks of a kind that has them: a sheep with and without its wool, a cat with and without a muzzle.
BARE = {'sheep': (True, False), 'cat': (False, True)}
# Where on a texel it is looked whether a player sees it, and from how many of the sides.
SAMPLES, SEEN_FROM = ((0.5, 0.5), (0.15, 0.15), (0.85, 0.15), (0.15, 0.85), (0.85, 0.85)), 0.4
# The share of a tiny wound that must lie on open texels, and of one that could be smaller.
ENOUGH, LARGER = 0.74, 0.9
# The saddlebags of a mount without any and a rolled-up armadillo.
HIDDEN = ('left_chest', 'right_chest', 'cube')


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


@lru_cache(None)
def clothing_over(kind, part):
    """How far out the clothes of a kind lie over a part, or None."""
    groups = {'torso': ('torso', 'thorax'), 'arm': ('left_arm', 'right_arm'), 'leg': ('left_leg', 'right_leg', 'left_foot', 'right_foot')}
    body = re.search(r'\nfn clothing_over\(.*?\n}', RUST, re.S)[0]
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
    # A little less than the half of a box turned by thirty degrees, which rounds to either side.
    way = 1 if any(abs(v[1]) > 0.49 for _, v in along) else 2
    # Of two as steep the last one, such as on a spider's leg turned by twice 45 degrees.
    k, v = reduce(lambda a, b: b if abs(b[1][way]) > abs(a[1][way]) - 1e-3 else a, along)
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


def rows(spot, limb, woolly, height, hidden):
    foot = max(math.floor(height - max(even(height * 0.25), 1 if height < 4 else 2)), 0)
    if limb and height >= 2:
        foot = max(foot, min(hidden + 2, math.floor(height) - 1))
    if spot == 'Foot':
        return foot, height
    if spot == 'Tip':
        return max(math.floor(height - 2), foot), height
    if spot == 'Any' and limb and height >= 2:
        return max(min(math.ceil(height * 0.55), foot - 2) if woolly else 0, min(hidden, foot - 1)), foot
    return 0, height


def shows(normal, grid, limb):
    return grid.axis != limb[0] and normal[1] < -0.49 if limb and limb[2] else abs(normal[1]) < 0.7 if limb else normal[1] < 0.7


def painted(cube, grid, within, nth=None):
    """The painted parts of a rectangle on a face of the box `nth`, a run of texels and the same ones below it at a time."""
    x, y, w, h = within
    mask = cube.skin.mask(cube, grid, nth)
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
                # Like the row above, it makes that one taller.
                above = next((i for i, o in enumerate(out) if (o[0], o[2]) == (left, right - left) and abs(o[1] + o[3] - top) < 1e-4), None)
                if above is None:
                    out.append((left, top, right - left, bottom - top))
                else:
                    out[above] = left, out[above][1], right - left, bottom - out[above][1]
            column += 1
    return out


def share(cube, grid, within, nth=None):
    return sum(r[2] * r[3] for r in painted(cube, grid, within, nth))


def fit(cube, nth, grid, canvas):
    """How much of a canvas lies on painted texels a player can see, and a little for the other painted ones."""
    x, y, w, h = canvas
    mask, paint = cube.skin.opened(cube, grid, nth), share(cube, grid, canvas, nth)
    if mask is None:
        return paint
    rows, columns = (range(max(math.floor(a), 0), min(math.ceil(a + n - 1e-3), of)) for a, n, of in ((y, h, mask.shape[0]), (x, w, mask.shape[1])))
    seen = sum((min(a + 1, x + w) - max(a, x)) * (min(b + 1, y + h) - max(b, y)) for b in rows for a in columns if mask[b, a])
    return seen + paint * 0.01


def hidden_rows(cube, limb):
    """`hidden_rows`: how many rows of a limb its body hides all round."""
    if not limb:
        return 0
    sides = [(box.nth, g) for box in cube.boxes() for normal, g in Body.faces(cube, limb, box) if shows(normal, g, limb)]
    height = min((math.floor(g.size[1]) for _, g in sides), default=0)
    return next((row for row in range(height) if any(fit(cube, nth, g, (0, row, g.size[0], 1)) > 0.5 * g.size[0] for nth, g in sides)), 0)


def walk_places(total, first, step):
    """All places from `first` on, sixteen steps of the seeds at a time, so no two seeds meet while there are others."""
    lap = total // math.gcd(16, total)
    return ((first + (16 * n + n // lap) * step) % total for n in range(total))


class Placement:
    def __init__(self, nth, grid, at, size, area, mirror=False, only=False):
        self.nth, self.grid, self.at, self.size, self.area, self.mirror, self.only = nth, grid, at, size, area, mirror, only

    def reach(self, limb):
        """The rectangle a mark is cut to: the whole face, of a leg its own rows, of a zone or a flat nose just that."""
        if self.only:
            return self.area
        return (0, self.area[1], self.grid.size[0], self.area[3]) if limb else (0, 0, *self.grid.size)

    def canvas(self, limb):
        (x, y), ((w, h), _), (left, top, wide, high) = self.at, SIZES[self.size], self.reach(limb)
        x0, y0 = max(x, left), max(y, top)
        return x0, y0, min(x + w, left + wide) - x0, min(y + h, top + high) - y0

    def run(self, limb):
        """The rectangles a run of blood is cut to: its wound to the body part's own rows, its trail to the face or the zone."""
        (left, top, w, high), core = self.reach(limb), self.at[1] + SIZES[self.size][0][1]
        return [(left, top, w, min(high, core - top)), (left, core, w, (top + high if self.only else self.grid.size[1]) - core)]


def enough(cube, limb, at):
    """The share of the canvas of a mark that is open, and whether it is enough."""
    canvas = at.canvas(limb)
    part = fit(cube, at.nth, at.grid, canvas) / (canvas[2] * canvas[3])
    return part, part > (ENOUGH if at.size == 'tiny' else LARGER)


class Room:
    """The places of a mark of one size in the rectangle `area` of a face, row by row."""

    def __init__(self, nth, grid, size, area, middle, only):
        (left, first, wide, high), (w, h) = area, SIZES[size][0]
        w, h = max(wide - w, 0), max(first + high - h, first)
        n = lambda span: 1 if middle else math.floor(span + 1.001)
        self.nth, self.grid, self.size, self.area, self.only = nth, grid, size, area, only
        self.x, self.y = left + (math.floor(w / 2) if middle else 0), math.floor(first)
        self.across, self.total = n(w), n(w) * n(h - self.y)

    def at(self, index):
        return Placement(self.nth, self.grid, (self.x + index % self.across, self.y + index // self.across), self.size, self.area, only=self.only)


class EyeBox:
    """The head box as the mark of one of its eyes sees it."""

    def __init__(self, head, left):
        self.nth, self.box = EYED[left], head.box


class Body:
    """`Geometry` of a kind, adult or young, and what `submit` does with a mark on it."""

    def __init__(self, models, kind, shape, young, bare=False):
        self.kind, self.shape, self.young, self.woolly = kind, shape, young, False
        self.skin = Skin(models, kind, shape, young, layer='persian' if kind == 'cat' and bare else 'main')
        self.crossed, self.usual = False, {}
        self.skins, self.parts = [self.skin], self.dressed(self.skin)
        if kind == 'sheep':
            wool = Skin(models, kind, shape, young, self.skin)
            over = {name: cube for name, cube in self.dressed(wool).items() if name in ('head', 'head:side', 'body')}
            looks = [(self.skins, self.parts), ([self.skin, wool], self.parts | over)]
            # What its wool hides is no place for a mark on a shorn one either.
            for skins, parts in looks:
                self.look(skins, parts)
            if not bare:
                self.skins, self.parts = looks[1]
                self.woolly = not young
        else:
            self.look(self.skins, self.parts)
        self.settle_in()
        for parts in ([parts for _, parts in looks] if kind == 'sheep' else [self.parts]):
            find_zones(self, parts)

    def settle_in(self):
        """Moves the ears of a person to where a player sees them, and leaves out a box nobody sees, such as a ravager's neck."""
        for name, cube in list(self.parts.items()):
            masks = [m for key, m in cube.skin.open.items() if key[0] == cube.part and key[1] in [b.nth for b in cube.boxes()]]
            if masks and not any(m.any() for m in masks):
                cube.skin.paint.blank.add((cube.part, cube.nth))
                del self.parts[name], cube.skin.shape.parts[name]
        cube = self.parts.get('head:side')
        if cube and not self.skin.horns and cube.skin.layer == self.skin.layer:
            self.skin.ear_box, self.skin.ears = self.seen_ears(cube)

    @staticmethod
    def seen_ears(cube):
        """(the box, the texels there) of the ears on the skin or the hood, else on the edges of the face of a head whose sides are under a hat."""
        seen = lambda box, side, at: fit(cube, box.nth, side_of(box, side), at)
        # The three texels a mild cut paints.
        ink = lambda box, side, at: round(sum(seen(box, side, (at[0] + a, at[1] + b, 1, 1)) for a, b in ((0, 0), (0, 1), (1, 1))), 1)
        for box in cube.boxes():
            ears = []
            for side, (x, y, w, h) in cube.skin.ears:
                size = side_of(box, side).size
                places = [(a, b, w, h) for b in range(int(size[1]) - h + 1) for a in range(int(size[0]) - w + 1)]
                ears.append((side, min(places, key=lambda p: (-ink(box, side, p), -round(seen(box, side, p), 2), abs(p[0] - x) + abs(p[1] - y)))))
            if all(ink(box, side, at) >= 2 for side, at in ears):
                return box.nth, tuple(ears)
        for box in cube.boxes():
            mask = cube.skin.opened(cube, side_of(box, 'front'), box.nth)
            run = lambda x, y: int(mask[y:y + 2, x].cumprod().sum())
            edges = [(x, max(range(len(mask)), key=lambda y: (run(x, y), -y))) for x in (0, mask.shape[1] - 1)]
            if all(run(*at) for at in edges):
                return box.nth, tuple(('front', (*at, 1, run(*at))) for at in edges)
        raise AssertionError((cube.skin.layer, 'no ears'))

    @staticmethod
    def dressed(skin):
        for cube in skin.shape.parts.values():
            cube.skin = skin
        lay_planes(skin)
        parts = dict(skin.shape.parts)
        if 'head:side' in parts and parts['head'].part == parts['head:side'].part:
            parts['head:side'].planes = parts['head'].planes
        return parts

    def look(self, skins, parts):
        """Finds the texels a player can see, on each face a mark may lie on, whichever pair of arms shows."""
        paired = {'left_arm', 'arms:left'} <= set(parts)
        poses = [(Sight(skins, HIDDEN + gone), gone) for gone in ((('arms',), ('left_arm', 'right_arm')) if paired else ((),))]
        done = set()
        for part, spot in PARTS:
            on = next((n for n in model_parts(self.shape, part) if n in parts), None)
            for on in [n for n in model_parts(self.shape, part) if n in parts and (n == on or 'arm' in n)]:
                cube = parts[on]
                limb = limb_of(part, cube)
                for box in [EyeBox(cube, 'true' in spot)] if 'Eye' in spot else cube.boxes():
                    for grid in (g for g in self.sides(on, spot, box, cube, limb) if min(g.size) > 0.99):
                        key = cube.part, box.nth, grid.axis, 1 if grid.sign > 0 else -1, grid.down
                        if (cube.skin.layer, key) in done:
                            continue
                        done.add((cube.skin.layer, key))
                        for sight, gone in poses:
                            if on.partition(':')[0] not in gone:
                                free = self.exposed(sight, cube, box, grid, self.lift(part, 3))
                                cube.skin.free[key] = np.minimum(free, cube.skin.free.get(key, 1))
                                cube.skin.open[key] = cube.skin.free[key] > SEEN_FROM

    def usually(self, cube, box, grid):
        """`exposed` of a face of the head on a mob in the clothes most of its kind wear."""
        if cube.skin not in self.usual:
            self.usual[cube.skin] = Sight(self.skins if cube.skin in self.skins else [*self.skins, cube.skin], self.hidden(), True)
        return self.exposed(self.usual[cube.skin], cube, box, grid, OFFSET)

    def sides(self, on, spot, box, cube, limb):
        """The faces of a box marks of a part may lie on."""
        if 'Eye' in spot:
            return [side_of(cube, cube.skin.eyes['true' in spot][0])]
        if spot.startswith('Face'):
            return [side_of(box, s) for s in (('top', 'left' if 'true' in spot else 'right', 'front') if on.endswith('_ear') else ('left', 'right', 'front') if 'Ear' in spot else ())]
        found = self.faces(cube, limb, box)
        if spot.startswith('Front'):
            return [min(found, key=lambda f: f[0][2])[1]]
        return [grid for normal, grid in found if shows(normal, grid, limb)]

    @staticmethod
    def exposed(sight, cube, box, grid, lift):
        """From how many of the sides a player can see a mark on each texel [row][column] of a face, none for a bare one."""
        cells = [(x, y) for y in range(math.ceil(grid.size[1] - 1e-3)) for x in range(math.ceil(grid.size[0] - 1e-3))]
        spans = [(x, y, min(1, grid.size[0] - x), min(1, grid.size[1] - y)) for x, y in cells]
        points = np.array([[grid.point((x + a * w, y + b * h), lift) for a, b in SAMPLES] for x, y, w, h in spans])
        free = sight.free(cube, points, unit(grid.axis, grid.sign))
        whole = [share(cube, grid, s, box.nth) > s[2] * s[3] - 0.01 for s in spans]
        return np.where(whole, free, 0).reshape(-1, math.ceil(grid.size[0] - 1e-3))

    def find(self, part):
        """The `model_parts` name a body plan part is drawn on, and its box."""
        hidden = self.hidden()
        return next(((n, self.parts[n]) for n in model_parts(self.shape, part) if n in self.parts and self.parts[n].part not in hidden), (None, None))

    def hidden(self):
        """The model parts that are not shown: one pair of the arms of who has two."""
        return HIDDEN + (() if not self.two_pairs() else ('left_arm', 'right_arm') if self.crossed else ('arms',))

    def two_pairs(self):
        return {'left_arm', 'arms:left'} <= set(self.parts)

    def spot(self, part, on, cube):
        """`spot_of`: a word, (across, down), ('ear box', left) or (side, rectangle, left)."""
        spot = SPOTS[part]
        if spot.startswith('Face'):
            left = 'true' in spot
            if 'Ear' in spot and on.endswith('_ear'):
                return 'ear box', left
            side, at = (cube.skin.ears if 'Ear' in spot else cube.skin.eyes)[left]
            return side, at, left
        flat = cube.skin.flat.get(part) if on == 'head:face' else None
        if flat:
            return 'only', flat
        if spot.startswith('Front'):
            across, down = (float(v) for v in re.findall(r'[\d.]+', spot))
            return (0.2 if self.shape == 'Folk' and on == 'head:face' else across), down
        return spot

    @staticmethod
    def faces(cube, limb, box=None):
        out = []
        for k in range(3):
            down = limb[:2] if limb and limb[0] != k else downward(cube, ((k + 1) % 3, (k + 2) % 3))
            for sign in (-1, 1):
                grid = Grid(*(box or cube).box, k, sign, down)
                if min(grid.size) >= 0.99:
                    out.append((cube.turn() @ unit(k, sign), grid))
        return out

    @staticmethod
    def settle(cube, limb, total, seed, code, place):
        """The first place in the order of the seed that is seen as good as whole, else the one seen most."""
        first, step = pick(total, seed, code), stride(total)
        most, best = 0.0, place(first)
        for index in walk_places(total, first, step):
            at = place(index)
            part, good = enough(cube, limb, at)
            if good:
                return at
            if part > most + 1e-3:
                most, best = part, at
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
            nth, only = cube.nth, spot[0] == 'only'
            if spot[0] == 'ear box':
                sides = [side_of(cube, s) for s in ('top', 'left' if spot[1] else 'right', 'front')]
                grid = last_max(sides, lambda g: 0 if min(g.size) < 0.99 else share(cube, g, (0, 0, *g.size)))
                area, narrow = (0, 0, *grid.size), False
            elif only:
                grid, area, narrow = side_of(cube, 'front'), spot[1], False
            else:
                side, area, left = spot
                eye = part.endswith(('eye', 'sensor'))
                box = cube if eye else next(b for b in cube.boxes() if b.nth == cube.skin.ear_box)
                grid, narrow, nth = side_of(box, side), left and area[2] < 2, EYED[left] if eye else box.nth
            n = [max(math.floor(area[i + 2] - 2 + 1.001), 1) for i in (0, 1)]
            origin = area[0] + area[2] - 2 if narrow else area[0], area[1]

            def put(index):
                step = index % n[0], index // n[0]
                at = tuple(max(min(origin[i] + step[i], math.floor(grid.size[i] - 2)), 0) for i in (0, 1))
                return Placement(nth, grid, at, 'tiny', area, area[2] < 2 and at[0] < area[0], only)

            return self.settle(cube, False, n[0] * n[1], seed, code, put)
        faces = self.faces(cube, limb)
        if isinstance(spot, tuple):
            grid = min(faces, key=lambda f: f[0][2])[1]
            room = [max(span - 2, 0) for span in grid.size]
            aim = x, y = [math.floor(s * span + 1e-3) for s, span in zip(spot, room)]
            places = [(a, b) for b in range(math.floor(room[1]) + 1) for a in range(math.floor(room[0]) + 1)]
            places = [p for p in places if fit(cube, cube.nth, grid, (*p, 2, 2)) > 1.99]
            x, y = min(places, key=lambda p: abs(p[0] - aim[0]) + abs(p[1] - aim[1]), default=aim)
            # The middle of an odd face, a cat's nose, lies under the second column.
            odd = spot[0] == 0.5 and x == aim[0] and room[0] % 2 > 0.9
            return Placement(cube.nth, grid, (x, y), 'tiny', (x, y, min(2, grid.size[0] - x), min(2, grid.size[1] - y)), odd)
        largest = 'tiny' if spot != 'Any' else 'large' if part in ('torso', 'thorax') else 'small'
        hidden, sizes, rooms = hidden_rows(cube, limb), ['large', 'small', 'tiny'], []
        for nth, grid in ((box.nth, grid) for box in cube.boxes() for normal, grid in self.faces(cube, limb, box) if shows(normal, grid, limb)):
            first, last = rows(spot, bool(limb), self.woolly, grid.size[1], hidden)
            area = self.zone(cube, part, nth, grid) if self.zoned(cube, part) else (0, first, grid.size[0], last - first)
            if not area:
                continue
            fitting = [s for s in sizes[sizes.index(largest):] if all(SIZES[s][0][i] <= area[i + 2] + 1e-3 for i in (0, 1))]
            found = [Room(nth, grid, size, area, spot == 'Tip', self.zoned(cube, part)) for size in fitting or ['tiny']]
            # A smaller mark finds room where a large one is half under something.
            rooms.append(next((r for r in found if any(enough(cube, bool(limb), r.at(i))[1] for i in range(r.total))), found[-1]))
        total = sum(r.total for r in rooms)

        def put(index):
            for room in rooms:
                if index < room.total:
                    return room.at(index)
                index -= room.total

        return self.settle(cube, bool(limb), total, seed, code, put) if total else None

    @staticmethod
    def zoned(cube, part):
        """Whether a part has only some of the box it is drawn on: a neck the base of the skull."""
        return any(key[0] == part for key in cube.skin.zones)

    @staticmethod
    def zone(cube, part, nth, grid):
        """The rectangle of a face that is of such a part, or None."""
        at = cube.skin.zones.get((part, nth, grid.axis, 1 if grid.sign > 0 else -1))
        return at and (at[0], at[1], min(at[2], grid.size[0] - at[0]), min(at[3], grid.size[1] - at[1]))

    def zones(self, cube, part):
        """(box, face, rectangle) of all of it."""
        sides = [(box.nth, normal, grid) for box in cube.boxes() for normal, grid in self.faces(cube, None, box)]
        return [(nth, normal, grid, at) for nth, normal, grid in sides if (at := self.zone(cube, part, nth, grid))]

    # ---- what is laid there ----

    @staticmethod
    def strip(cube, nth, grid, x, w, y, h, ends, edge, start, lift):
        return [q for rect in painted(cube, grid, (x, y, w, h), nth) for q in grid.strip(x, w, y, h, ends, edge, start, lift, rect)]

    @staticmethod
    def decal(cube, at, corner, size, reach, lift):
        return [q for rect in painted(cube, at.grid, reach, at.nth) for q in at.grid.decal(corner, size, lift, rect)]

    @staticmethod
    def ring(cube, long, band, lift):
        out, start = [], 0.0
        a, b = (long + 1) % 3, (long + 2) % 3
        for k, sign in ((a, -1), (b, 1), (a, 1), (b, -1)):
            grid = Grid(*cube.box, k, sign, (long, 1))
            out.append((cube.nth, grid, (0, band[0], grid.size[0], band[1]), start, lift))
            start += grid.size[0]
        return out

    @staticmethod
    def within(strip, zones):
        """What of a strip of a ring lies on the zones of its part."""
        nth, grid, (x, y, w, h), start, lift = strip
        out = []
        for a, b, c, d in (grid.across(side, rect) for _, _, side, rect in zones if (side.axis, side.sign) == (grid.axis, grid.sign)):
            left, top, right, low = max(x, a), max(y, b), min(x + w, a + c), min(y + h, b + d)
            if right - left > 1e-3 and low - top > 1e-3:
                out.append((nth, grid, (left, top, right - left, low - top), start + left - x, lift))
        return out

    def dressing(self, part, cube, spot, limb, at, lift):
        """The strips of a bandage: (box, face, rectangle, first column of the tile, lift)."""
        (x, y), ((w, h), _), grid, size = at.at, SIZES[at.size], at.grid, cube.size
        zoned, (wide, high) = self.zoned(cube, part), grid.size
        near, far, foot = (at.area[0], at.area[0] + at.area[2], at.area[1] + at.area[3]) if zoned else (0, wide, high)
        left, right = max(x - 1, near), min(x + w + 1, far)
        pad = (at.nth, grid, (left, y, right - left, min(h, foot - y)), 0, lift + STEP / 2)
        zones = self.zones(cube, part)
        if on_head(part):
            up, sign = downward(cube, (0, 1, 2))
            band = self.ring(cube, up, (1 if sign > 0 else size[up] - 3, 2), lift) if size[up] >= 6 else []
            return ([strip for whole in band for strip in self.within(whole, zones)] if zoned else band) + [pad]
        if part == 'neck' and zones and not any(normal[2] < -0.5 for _, normal, _, _ in zones):
            # A collar that leaves the face free.
            return [(nth, side, rect, 0, lift) for nth, _, side, rect in zones] + [pad]
        long = limb[0] if limb else last_max(range(3), lambda k: size[k])
        band = (6 if at.size == 'large' else 4) if spot == 'Any' else 2 if spot == 'Tip' else 3
        spans = [(side, rect) for _, _, side, rect in zones if side.axis != long] or ([(grid, at.area)] if limb and grid.axis != long else [])
        ends = [side.point(p, 0)[long] - cube.box[0][long] for side, (a, b, c, d) in spans for p in ((a, b), (a + c, b + d))]
        first, last = (min(ends), max(ends)) if ends else (0, size[long])
        band = min(band, last - first)
        start = even(grid.point((x + w / 2, y + h / 2), 0)[long] - cube.box[0][long] - band / 2)
        return self.ring(cube, long, (max(min(start, last - band), first), band), lift) + ([pad] if grid.axis == long else [])

    def bandage(self, part, cube, spot, limb, at, lift):
        return [q for nth, grid, (x, y, w, h), start, up in self.dressing(part, cube, spot, limb, at, lift)
                for q in self.strip(cube, nth, grid, x, w, y, h, (0, 1), (0, 1), start, up)]

    def stain(self, part, cube, spot, limb, at, size, lift):
        """What seeps through a bandage: on the strips over the wound, as far out as they are."""
        grid, above = at.grid, lambda strip: strip[1].above(at.grid)
        over = [strip for strip in self.dressing(part, cube, spot, limb, at, lift) if (strip[1].axis, strip[1].sign) == (grid.axis, grid.sign)]
        # A pad covers all of its wound, and a band only what lies on it.
        if over[-1][4] > lift and above(over[-1]) > max(map(above, over)) - 1e-3:
            over = over[-1:]
        return [q for strip in over for rect in painted(cube, strip[1], strip[2], strip[0])
                for q in grid.decal(at.at, size, lift + STEP * 0.75 + above(strip), grid.across(strip[1], rect))]

    def frost(self, part, cube, spot, limb, at, lift):
        lay = lambda nth, grid, x, y, w, h, ends: self.strip(cube, nth, grid, x, w, y, h, ends, (2, 2), CODES[part] & 15, lift)
        if isinstance(spot, tuple):
            return lay(at.nth, at.grid, *at.area, (0, 0))
        head, zoned, out = on_head(part), self.zoned(cube, part), []
        _, first, _, own = at.area
        for nth, normal, grid in ((box.nth, *face) for box in cube.boxes() for face in self.faces(cube, limb, box)):
            left, above, w, h = (self.zone(cube, part, nth, grid) or (0, 0, 0, 0)) if zoned else (0, 0, *grid.size)
            under, top = normal[1] > 0.7, normal[1] < -0.7
            if limb and grid.axis == limb[0]:
                if spot == 'Any' or grid.sign != limb[1]:
                    continue
                start, end, ends = 0, h, (0, 0)
            elif limb:
                start, end, ends = {'Tip': (h - 1, h, (0, 0)), 'Foot': (first, h, (1, 0)),
                                    'Any': (max(even(h * 0.25), first) if own > 2 else first, first + own, (1, 1))}[spot]
            elif zoned and part == 'neck':
                start, end, ends = 0, h, (0, 0)
            elif head and not under and not top:
                start, end, ends = even(h * 0.6), h, (1, 0)
            elif not head and top:
                start, end, ends = 0, h, (0, 0)
            elif not head and not under:
                start, end, ends = 0, even(h * 0.5), (0, 2)
            else:
                continue
            if end - start >= 1:
                out += lay(nth, grid, left, above + start, w, end - start, ends if sum(ends) <= end - start else (0, 0))
        return out

    def over(self, part):
        """How far out the clothes a kind always wears over a part sit, or None."""
        return clothing_over(self.kind, part)

    def lift(self, part, order):
        """`Site::lift`."""
        over = self.over(part)
        return (over if over is not None else OUTER if self.kind in WORN else 0.0) + OFFSET + STEP * order

    def drip(self, found, part, alpha, order):
        """`Site::drip`: (the texel under the lowest one of a run that shows, the point in the part's space)."""
        _, cube, _, limb, at = found
        cuts = at.run(bool(limb))
        # What lies under something else does not drip, unless all of it does.
        found = []
        for y, x in ((y, x) for y in reversed(range(alpha.shape[0])) for x in range(alpha.shape[1]) if alpha[y, x]):
            c = at.at[0] + (alpha.shape[1] - 1 - x if at.mirror else x), at.at[1] + y
            inside = any(c[0] > a - 1e-3 and c[1] > b - 1e-3 and c[0] + 1 < a + w + 1e-3 and c[1] + 1 < b + h + 1e-3 for a, b, w, h in cuts)
            if inside and share(cube, at.grid, (*c, 1, 1), at.nth) > 0.5:
                found.append(c)
        c = next((c for c in found if fit(cube, at.nth, at.grid, (*c, 1, 1)) > 0.5), found[0] if found else None)
        return c and (c, at.grid.point((c[0] + 0.5, c[1] + 1), self.lift(part, order)))

    def laid(self, found, part, shape, frame, order):
        """The quads of one sprite of a mark, `frame` its corner from the canvas and its size."""
        on, cube, spot, limb, at = found
        base = self.lift(part, order)
        if shape == 'wrap':
            return self.bandage(part, cube, spot, limb, at, base + BANDAGE)
        if shape == 'frost':
            return self.frost(part, cube, spot, limb, at, base)
        (dx, dy), size = frame
        if shape == 'stain':
            quads = self.stain(part, cube, spot, limb, at, size, base + BANDAGE)
            return [(points, [(1 - u, v) for u, v in uv]) for points, uv in quads] if at.mirror else quads
        cuts = at.run(bool(limb)) if shape == 'run' else [at.reach(bool(limb) and shape != 'halo')]
        quads = [q for cut in cuts for q in self.decal(cube, at, (at.at[0] + dx, at.at[1] + dy), size, cut, base)]
        return [(points, [(1 - u, v) for u, v in uv]) for points, uv in quads] if at.mirror else quads
