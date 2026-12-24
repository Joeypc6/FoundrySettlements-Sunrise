"""Contact sheets of the injury art: docs/art/injury-219.png to injury-224.png.

python tools/render_injuries.py <dir>    <dir> holds the game's own extracted entity-models.json and assets/ (cow, wolf)

Draws the colonist, raider and animal models with the wound sprites laid as src/engine/wound_render.rs and
mob_wounds.rs lay them, and the poses of #219 from the numbers in action_poses.rs and limp.rs. A number that is
no longer in the Rust source stops the script. Safe to run again: same bytes."""
import json
import math
import re
import sys
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
TEX = ROOT / 'assets/foundry_settlements/textures'
WOUNDS = TEX / 'entity/citizen/wounds'
OUT = ROOT / 'docs/art'
VANILLA = Path(sys.argv[1]) if len(sys.argv) > 1 else None

LIGHT, DARK, PAGE, INK = (214, 210, 200), (44, 44, 50), (139, 139, 139), (0, 0, 0)

# ---- numbers from the Rust source ---------------------------------------------------------------

NUM = r'(-?\d+(?:\.\d+)?)'


def rust(file, pattern):
    """The numbers of `pattern` (`#` stands for one) in a Rust source file."""
    text = (ROOT / 'src/engine' / file).read_text(encoding='utf-8')
    found = re.findall(re.escape(pattern).replace(r'\#', NUM), text)
    assert len(found) == 1, (file, pattern, found)
    return [float(v) for v in (found[0] if isinstance(found[0], tuple) else (found[0],))]


SKIN, = rust('wound_render.rs', 'const SKIN: f32 = #;')
STEP, = rust('wound_render.rs', 'const STEP: f32 = #;')
HAIR, = rust('wound_render.rs', 'const HAIR: f32 = #;')
DETAILS, = rust('wound_render.rs', 'const DETAILS: f32 = #;')
CHEST, = rust('wound_render.rs', 'const CHEST: f32 = #;')
HEADBAND = rust('wound_render.rs', 'const HEADBAND: [f32; 2] = [#, #];')
MAX_WOUNDS, = rust('../core/gore.rs', 'pub const MAX_WOUNDS: usize = #;')
MAX_MARKS, = rust('mob_wounds.rs', 'const MAX_MARKS: usize = #;')
MAX_PART_CUTS, = rust('../core/health.rs', 'pub const MAX_PART_CUTS: u8 = #;')
SCALE, = rust('citizens.rs', 'pub(super) const SCALE: f32 = #;')
MOB_OFFSET, = rust('mob_wounds.rs', 'const OFFSET: f32 = #;')
MOB_BANDAGE, = rust('mob_wounds.rs', 'const BANDAGE: f32 = #;')

FLINCH_TICKS, = rust('action_poses.rs', 'const FLINCH_TICKS: f32 = #;')
LUNGE_TICKS, = rust('action_poses.rs', 'const LUNGE_TICKS: f32 = #;')
FLINCH = [rust('action_poses.rs', p) for p in (
    'head_x: # * k', 'head_y: rel.clamp(#, #) * # * k', 'body_y: rel.sin() * # * k', 'body_x: # * k',
    'step: [rel.sin() * # * k, -rel.cos() * # * k]')]
LUNGE = rust('action_poses.rs', 'Some((# * k, # * k))')
LUNGE_HEAD, = rust('action_poses.rs', 'head.x_rot -= pitch * #;')
HUNCH, = rust('action_poses.rs', '# * if strength.is_finite() { strength.clamp(0.0, 1.0) } else { 0.0 }\n}\n\n/// What a raider')
HOLD = rust('action_poses.rs', '    # + # * if strength.is_finite()')
REACH = rust('action_poses.rs', 'const REACH: [f32; 2] = [#, #];')
HELD = rust('action_poses.rs', 'const HELD: [f32; 3] = [#, #, #];')
PAIN = rust('action_poses.rs', 'pain[spot] += if wound.severe { # } else { # } * if wound.tended { # } else { # };')
FULL_PAIN, = rust('action_poses.rs', 'strength: (pain[best] / #).min(1.0)')
CLUTCH = {name: (left, rust('action_poses.rs', f'Spot::{name} => ({str(left).lower()}, [#, #, #])'))
          for name, left in (('Head', True), ('Belly', True), ('LeftArm', False), ('RightArm', True), ('Neck', True))}
RHYTHM, = rust('limp.rs', 'pos * (1.0 - severity.clamp(0.0, 1.0) * #)')
SHORT, = rust('limp.rs', 'left_scale: if side == 1 { 1.0 - amount * # }')
LEAN, = rust('limp.rs', '* amount * support * #;')
DIP, = rust('limp.rs', 'dip: amount * support * #,')
STRIDE, = rust('limp.rs', '-phase * # * speed * gait.left_scale')
QUAD_SHORT, QUAD_LIFT = rust('limp.rs', '(x_rot * (1.0 - amount * #), y - amount * speed * # - dip)')
QUAD_DIP, = rust('limp.rs', 'speed.clamp(0.0, 1.0) * support * #')
WALK = 0.6662
FALL, = rust('blood_drops.rs', '    # * seconds * seconds')
SPOT_SECONDS, = rust('blood_drops.rs', 'const LIFETIME: Duration = Duration::from_secs(#);')
DRY_SECONDS = rust('blood_drops.rs', 'const DRYING: Duration = Duration::from_millis(#);')[0] / 1000

# ---- models: y down, looking along -z, the left arm at +x ----------------------------------------


def rot(x, y, z):
    (sx, cx), (sy, cy), (sz, cz) = ((math.sin(a), math.cos(a)) for a in (x, y, z))
    return np.array([[cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
                     [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
                     [-sy, cy * sx, cy * cx]])


class Part:
    def __init__(self, name, pose, quads=(), children=()):
        self.name, self.quads, self.children = name, list(quads), list(children)
        self.at, self.turn = list(pose[:3]), list(pose[3:6])
        self.scale = list(pose[6:9]) or [1.0] * 3
        self.shown = True

    def find(self, name):
        for child in self.children:
            found = child if child.name == name else child.find(name)
            if found:
                return found
        return None

    def move(self, up):
        m, t = up
        return m @ rot(*self.turn) @ np.diag(self.scale), m @ np.array(self.at, float) + t

    def chain(self, name, up=(np.eye(3), np.zeros(3))):
        """The transform of the named part and its rest rotations, its own first."""
        here = self.move(up)
        for child in self.children:
            if child.name == name:
                return child.move(here)
            found = child.chain(name, here)
            if found:
                return found
        return None

    def box(self, nth=0):
        points = np.array([v for q in self.quads[6 * nth:6 * nth + 6] for v in q[0]])
        return points.min(0), points.max(0)


def cube(uv, origin, size, grow, mirror, tex):
    (u, v), (w, h, d) = uv, size
    lo = [o - g for o, g in zip(origin, grow)]
    hi = [o + s + g for o, s, g in zip(origin, size, grow)]
    if mirror:
        lo[0], hi[0] = hi[0], lo[0]
    p = lambda x, y, z: [(lo, hi)[x][0], (lo, hi)[y][1], (lo, hi)[z][2]]
    faces = [([p(1, 0, 1), p(0, 0, 1), p(0, 0, 0), p(1, 0, 0)], (d, 0, d + w, d)),
             ([p(1, 1, 0), p(0, 1, 0), p(0, 1, 1), p(1, 1, 1)], (d + w, d, d + 2 * w, 0)),
             ([p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0)], (0, d, d, d + h)),
             ([p(1, 0, 0), p(0, 0, 0), p(0, 1, 0), p(1, 1, 0)], (d, d, d + w, d + h)),
             ([p(1, 0, 1), p(1, 0, 0), p(1, 1, 0), p(1, 1, 1)], (d + w, d, 2 * d + w, d + h)),
             ([p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)], (2 * d + w, d, 2 * d + 2 * w, d + h))]
    out = []
    for points, (u0, v0, u1, v1) in faces:
        s = [[(u + a) / tex[0], (v + b) / tex[1]] for a, b in ((u1, v0), (u0, v0), (u0, v1), (u1, v1))]
        out.append((points, s))
    return out


def colonist(key):
    data = json.loads((ROOT / 'src/engine/citizen_models.json').read_text(encoding='utf-8'))['models'][key]
    parts, root = [], Part('root', [0.0] * 6)
    for p in data['parts']:
        quads = [q for c in p['cubes'] for q in cube(c['uv'], c['origin'], c['size'], c['grow'], c['mirror'], data['texture'])]
        parts.append(Part(p['name'], p['pose'], quads))
        (root if p['parent'] < 0 else parts[p['parent']]).children.append(parts[-1])
    # Hats, beards and dresses are chosen per person; plain ones show the wounds best.
    for p in parts:
        p.shown = p.name in LIMBS or p.name == 'breast'
    return root


LIMBS = {'head': (0, 0, 0), 'body': (0, 0, 0), 'right_arm': (-5, 2, 0), 'left_arm': (5, 2, 0), 'right_leg': (-1.9, 12, 0), 'left_leg': (1.9, 12, 0)}


def humanoid(tex, grow=0.0, hat=True, only=tuple(LIMBS)):
    boxes = {'head': ((0, 0), (-4, -8, -4), (8, 8, 8)), 'body': ((16, 16), (-4, 0, -2), (8, 12, 4)),
             'right_arm': ((40, 16), (-3, -2, -2), (4, 12, 4)), 'left_arm': ((40, 16), (-1, -2, -2), (4, 12, 4)),
             'right_leg': ((0, 16), (-2, 0, -2), (4, 12, 4)), 'left_leg': ((0, 16), (-2, 0, -2), (4, 12, 4))}
    root = Part('root', [0.0] * 6)
    for name in only:
        uv, origin, size = boxes[name]
        quads = cube(uv, origin, size, [grow] * 3, name.startswith('left'), tex)
        if hat and name == 'head':
            quads += cube((32, 0), origin, size, [grow + 0.5] * 3, False, tex)
        root.children.append(Part(name, [*LIMBS[name], 0, 0, 0], quads))
    return root


def vanilla(layer):
    def node(name, d):
        quads = [([v[:3] for v in q], [v[3:5] for v in q]) for q in d['polygons']]
        return Part(name, d['pose'], quads, [node(k, c) for k, c in d['children'].items()])
    return node('root', json.loads((VANILLA / 'entity-models.json').read_text(encoding='utf-8'))[layer])


def image(path):
    return np.array(Image.open(path).convert('RGBA'), np.float64)


# ---- drawing -------------------------------------------------------------------------------------


class Canvas:
    """Orthographic, `zoom` pixels to a texel; `turn` is the camera's yaw and pitch in degrees."""

    def __init__(self, size, zoom, middle, turn, back):
        self.px = np.empty((size[1], size[0], 3))
        self.px[:] = back
        self.depth = np.full((size[1], size[0]), np.inf)
        self.zoom, self.middle, self.size = zoom, middle, size
        self.view = rot(math.radians(turn[1]), 0, 0) @ rot(0, math.radians(turn[0]), 0)

    def quad(self, points, uv, move, tex, tint=(1.0, 1.0, 1.0)):
        m, t = move
        p = (np.array(points, float) @ m.T + t) @ self.view.T
        normal = np.cross(p[0] - p[1], p[2] - p[1])
        size = np.linalg.norm(normal)
        if size < 1e-9:
            return
        light = 0.62 + 0.38 * abs((normal / size) @ np.array([-0.35, -0.55, -0.76]))
        xy = (p[:, :2] - self.middle) * self.zoom + np.array(self.size) / 2
        a, b, d = xy[1], xy[0] - xy[1], xy[2] - xy[1]
        det = b[0] * d[1] - b[1] * d[0]
        if abs(det) < 1e-6:
            return
        x0, y0 = np.maximum(np.floor(xy.min(0)).astype(int), 0)
        x1, y1 = np.minimum(np.ceil(xy.max(0)).astype(int), self.size)
        if x0 >= x1 or y0 >= y1:
            return
        gx, gy = np.meshgrid(np.arange(x0, x1) + 0.5 - a[0], np.arange(y0, y1) + 0.5 - a[1])
        s, q = (gx * d[1] - gy * d[0]) / det, (gy * b[0] - gx * b[1]) / det
        z = p[1, 2] + s * (p[0, 2] - p[1, 2]) + q * (p[2, 2] - p[1, 2])
        uv = np.array(uv)
        u = uv[1] + s[..., None] * (uv[0] - uv[1]) + q[..., None] * (uv[2] - uv[1])
        h, w = tex.shape[:2]
        tx, ty = (np.clip((u[..., i] * n).astype(int), 0, n - 1) for i, n in ((0, w), (1, h)))
        texel = tex[ty, tx]
        inside = (s >= 0) & (s < 1) & (q >= 0) & (q < 1) & (texel[..., 3] > 2)
        window = self.depth[y0:y1, x0:x1]
        seen = inside & (z < window + 1e-6)
        alpha = texel[..., 3:] / 255
        px = self.px[y0:y1, x0:x1]
        px[seen] = (px * (1 - alpha) + texel[..., :3] * np.array(tint) * light * alpha)[seen]
        window[seen] = z[seen]

    def model(self, part, tex, tint=(1.0, 1.0, 1.0), up=(np.eye(3), np.zeros(3))):
        if not part.shown:
            return
        here = part.move(up)
        for points, uv in part.quads:
            self.quad(points, uv, here, tex, tint)
        for child in part.children:
            self.model(child, tex, tint, here)

    def picture(self):
        return Image.fromarray(np.clip(self.px + 0.5, 0, 255).astype(np.uint8))


# ---- faces, as in wound_face.rs ------------------------------------------------------------------

TILE = 16.0


class Grid:
    def __init__(self, lo, hi, axis, sign, down):
        across = 3 - axis - down[0]
        cyclic = 1 if (axis + 1) % 3 == down[0] else -1
        self.axis, self.sign, self.down, self.right = axis, sign, down, (across, sign * down[1] * cyclic)
        self.corner = np.zeros(3)
        self.corner[axis] = lo[axis] if sign < 0 else hi[axis]
        for k, s in (self.right, down):
            self.corner[k] = lo[k] if s > 0 else hi[k]
        self.size = (hi[across] - lo[across], hi[down[0]] - lo[down[0]])

    def point(self, at, lift):
        p = self.corner.copy()
        p[self.right[0]] += self.right[1] * at[0]
        p[self.down[0]] += self.down[1] * at[1]
        p[self.axis] += self.sign * lift
        return p

    def quad(self, x, y, w, h, uv, lift, flare):
        left = x - (lift if flare and x <= 1e-4 else 0)
        right = x + w + (lift if flare and x + w >= self.size[0] - 1e-4 else 0)
        u0, v0, u1, v1 = uv
        return [self.point(p, lift) for p in ((right, y), (left, y), (left, y + h), (right, y + h))], [(u1, v0), (u0, v0), (u0, v1), (u1, v1)]

    def decal(self, at, size, lift):
        lo = [max(v, 0) for v in at]
        hi = [min(at[i] + size[i], self.size[i]) for i in (0, 1)]
        if hi[0] - lo[0] < 0.5 or hi[1] - lo[1] < 0.5:
            return []
        uv = [(p[i] - at[i]) / size[i] for p in (lo, hi) for i in (0, 1)]
        return [self.quad(lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1], uv, lift, False)]

    def strip(self, x, w, y, h, ends, edge, start, lift):
        (top, bottom), (first, last) = ends, edge
        middle = h - top - bottom
        if w <= 0 or middle < 0:
            return []
        rows, done = [(y, top, first - top)], 0.0
        while done < middle - 1e-4:
            step = min(middle - done, TILE - first - last)
            rows.append((y + top + done, step, first))
            done += step
        rows.append((y + h - bottom, bottom, TILE - last))
        out = []
        for row, height, v in rows:
            at = 0.0
            while height > 1e-4 and at < w - 1e-4:
                u = (start + at) % TILE
                step = min(w - at, TILE - u)
                out.append(self.quad(x + at, row, step, height, [u / TILE, v / TILE, (u + step) / TILE, (v + height) / TILE], lift, True))
                at += step
        return out


def mix(value):
    h = value * 0x9E3779B1 & 0xFFFFFFFF
    h ^= h >> 15
    h = h * 0x85EBCA6B & 0xFFFFFFFF
    return h ^ (h >> 13)


def stride(n):
    step = max(n * 618 // 1000, 1)
    while math.gcd(step, n) != 1:
        step += 1
    return step


def pick(n, seed, salt):
    return (mix(salt + 1) % n + (seed & 15) * stride(n)) % n


def even(v):
    """Rust's f32::round."""
    return math.floor(abs(v) + 0.5) * (1 if v >= 0 else -1)


# ---- sprites of a wound, as in wound_layers.rs ---------------------------------------------------

SIZES = {'tiny': ((2, 2), 2), 'small': ((3, 4), 3), 'large': ((6, 6), 4)}


def layers(kind, severe, tended, seed, size, gore):
    n = seed % (1 if size == 'tiny' else 3)
    if (tended and kind in ('cut', 'burn', 'bleed')) or (kind == 'bleed' and not gore):
        out = [('both', 'wrap', 'bandage')]
        if gore and (kind == 'bleed' or (kind == 'cut' and severe)):
            out.append(('both', 'stain', f'stain_{size}_{n}'))
        return out
    depth = lambda mild, deep: f'{deep if severe else mild}_{size}_{n}'
    level = 'severe' if severe else 'mild'
    return {
        'frost': lambda: [('skin', 'frost', f'frost_{level}')],
        'scar': lambda: [('skin', 'decal', f'scar_cut_{size}_{n}')],
        'burn_scar': lambda: [('skin', 'decal', f'scar_burn_{size}_{n}')],
        'infection': lambda: [('skin', 'halo', f'infection_{"" if gore else "faint_"}{level}_{size}')],
        'cut': lambda: [('skin', 'decal', depth('cut_skin', 'cut_deep') if gore else f'scar_cut_{size}_{n}'), ('cloth', 'decal', depth('cut_cloth', 'cut_cloth_deep'))],
        'burn': lambda: [('skin', 'decal', depth('burn_skin', 'burn_deep') if gore else f'burn_faint_{size}_{n}'),
                         ('cloth', 'decal', depth('burn_cloth', 'burn_cloth_deep') if gore else f'burn_cloth_{size}_{n}')],
        'bleed': lambda: [('skin', 'run', depth('bleed_skin', 'bleed_deep')), ('cloth', 'run', depth('bleed_cloth', 'bleed_cloth_deep'))],
    }[kind]()


def frame(shape, size):
    (w, h), run = SIZES[size]
    return {'run': ((0, 0), (w, h + run)), 'halo': ((-2, -2), (w + 4, h + 4))}.get(shape, ((0, 0), (w, h)))


@lru_cache(None)
def sprite(name):
    return image(WOUNDS / f'{name}.png')


def drip(name, at, face):
    """Under the lowest texel of the run that shows, as `wound_layers::drip` finds it."""
    rows = sprite(name)[..., 3]
    for y in reversed(range(rows.shape[0])):
        if -1e-3 < at[1] + y and at[1] + y + 1 < face[1] + 1e-3:
            for x in range(rows.shape[1]):
                if rows[y, x] and -1e-3 < at[0] + x and at[0] + x + 1 < face[0] + 1e-3:
                    return at[0] + x + 0.5, at[1] + y + 1
    return None


# ---- people, as in wound_render.rs ---------------------------------------------------------------

FACING = {'front': (2, -1, 1), 'back': (2, 1, 1), 'west': (0, -1, 1), 'east': (0, 1, 1), 'end': (1, 1, 2)}
HEAD_CELLS = [(2, 1), (0, 5), (4, 1), (6, 5), (0, 1), (6, 6), (6, 1), (0, 6)]
FACE = {'left_eye': ('front', (5, 4), ('front', 5, 4, 2, 1)), 'right_eye': ('front', (1, 4), ('front', 1, 4, 2, 1)),
        'left_ear': ('east', (2, 4), ('east', 2, 4, 2, 2)), 'right_ear': ('west', (4, 4), ('west', 4, 4, 2, 2)),
        'jaw': ('front', (5, 6), ('front', 2, 7, 4, 1)), 'nose': ('front', (3, 5), ('front', 3, 5, 2, 1))}
# The wire order, which salts each part's place.
CODES = ['head', 'torso', 'left_arm', 'right_arm', 'left_hand', 'right_hand', 'left_leg', 'right_leg', 'left_foot', 'right_foot',
         'left_eye', 'right_eye', 'left_ear', 'right_ear', 'jaw', 'nose', 'left_finger', 'right_finger', 'left_toe', 'right_toe', 'neck']
TOES = [('front', 0, 11, 4, 1), ('east', 0, 11, 1, 1), ('west', 3, 11, 1, 1)]


def target(part):
    if part == 'head':
        return dict(model='head', rows='whole', spot=[('front', c) for c in HEAD_CELLS], frost=[('front', 0, 5, 8, 3)], size='tiny')
    if part in FACE:
        facing, at, patch = FACE[part]
        return dict(model='head', rows='whole', spot=[(facing, at)], frost=[patch], size='tiny')
    if part == 'torso':
        return dict(model='body', rows='whole', spot='spread', faces=['front', 'back'], frost=(1, False), size='large')
    if part == 'neck':
        return dict(model='body', rows='collar', spot=[('front', (3, 0)), ('front', (2, 0)), ('back', (3, 0)), ('front', (4, 0))],
                    frost=[('front', 2, 0, 4, 1), ('back', 2, 0, 4, 1)], size='tiny')
    side, what = part.split('_')
    model = f'{side}_{"arm" if what in ("arm", "hand", "finger") else "leg"}'
    out = dict(model=model, faces=['front', 'back', 'east' if side == 'left' else 'west'], spot='spread', rows='upper', frost=(3, False), size='small')
    if what in ('hand', 'foot'):
        out.update(rows='end', frost=(0, True), size='tiny')
    if what in ('finger', 'toe'):
        out.update(rows='tip', spot='middle', frost=(1, True) if what == 'finger' else TOES, size='tiny')
    return out


def rows_of(rows, height):
    height = even(height)
    return {'whole': (0, height), 'upper': (0, height if height <= 9 else height - 3), 'end': (max(height - 3, 0), height), 'tip': (max(height - 2, 0), height), 'collar': (0, 2)}[rows]


GARMENTS = {'shirt': (0.4, ('body', 'right_arm', 'left_arm')), 'trousers': (0.4, ('right_leg', 'left_leg'))}


class Person:
    def __init__(self, model, skin, wounds=(), female=False, garments=(), painted=False, gore=True):
        self.model, self.skin, self.wounds, self.female, self.garments = model, skin, wounds, female, garments
        self.painted, self.gore = painted, gore
        # What `visible_wounds` can send: six at most, open ones first, then the hue of an infection, then scars.
        rank = [1 if w[1] == 'infection' else 2 if 'scar' in w[1] else 0 for w in wounds]
        assert len(wounds) <= MAX_WOUNDS and rank == sorted(rank), wounds
        assert all(any(o[0] == w[0] and o[4] == w[4] for o in wounds if o is not w) for w in wounds if w[1] == 'infection'), wounds

    def cloth(self, model):
        rows, lift, arm = 0.0, 0.0, model.endswith('arm')
        if self.painted and model != 'head':
            rows, lift = (10.0 if arm else 12.0), 0.25
        wide = False
        for g in self.garments:
            grow, parts = GARMENTS[g]
            if model in parts:
                rows, lift, wide = max(rows, 10.0 if arm else 12.0), max(lift, grow), wide or arm
        return rows, lift + SKIN, wide

    def grid(self, box, facing, model=None):
        lo, hi = (list(v) for v in box)
        if model:
            a, b = (-1, 3) if model == 'left_arm' else (-3, 1)
            lo[0], hi[0] = min(lo[0], a), max(hi[0], b)
        axis, sign, down = FACING[facing]
        return Grid(lo, hi, axis, sign, (down, 1))

    def place(self, box, t, seed, code):
        (w, h), _ = SIZES[t['size']]
        top, bottom = rows_of(t['rows'], box[1][1] - box[0][1])
        if t['spot'] == 'middle':
            return 'front', (math.floor((self.grid(box, 'front').size[0] - w) / 2), bottom - h)
        if t['spot'] != 'spread':
            return t['spot'][pick(len(t['spot']), seed, code)]
        rooms = []
        for f in t['faces']:
            first = CHEST if self.female and t['model'] == 'body' and f == 'front' else top
            n = lambda span: max(math.floor(span + 1.001), 0)
            rooms.append((f, n(self.grid(box, f).size[0] - w), n(bottom - first - h), first))
        index = pick(sum(a * b for _, a, b, _ in rooms), seed, code)
        for f, across, down, first in rooms:
            if index < across * down:
                return f, (index % across, first + index // across)
            index -= across * down

    def marks(self, box, wound, cloth_pass, order):
        part, kind, severe, tended, seed = wound
        t, code = target(part), CODES.index(part)
        facing, at = self.place(box, t, seed, code)
        (w, h), _ = SIZES[t['size']]
        rows, over, wide = self.cloth(t['model'])
        cloth, head = at[1] + h / 2 < rows, t['model'] == 'head'
        lift = over if cloth else HAIR if head and (facing != 'front' or at[1] < 3) else SKIN
        grid = self.grid(box, facing, t['model'] if cloth and wide else None)
        raised = STEP * (order + 1)
        first, last = rows_of(t['rows'], box[1][1] - box[0][1])
        if head:
            band = tuple(HEADBAND)
        else:
            high = {'whole': 6, 'upper': 4, 'end': 3, 'tip': 2, 'collar': 2}[t['rows']]
            top = CHEST if self.female and t['rows'] == 'whole' and facing == 'front' else first
            band = max(min(even(at[1] + h / 2 - high / 2), last - high), top), high
        wrapped = raised + (max(over, HAIR) if head else over + 0.1 if band[0] < rows else 0.2)
        padded = head and not (facing == 'front' and at[1] == HEADBAND[0])
        out = []
        for surface, shape, name in layers(kind, severe, tended, seed, t['size'], self.gore):
            on_cloth = cloth and shape != 'frost'
            if not (surface == 'skin' and not cloth_pass and not on_cloth or surface == 'cloth' and cloth_pass and on_cloth or surface == 'both' and cloth_pass):
                continue
            if shape in ('decal', 'run', 'halo'):
                (x, y), size = frame(shape, t['size'])
                out.append((name, grid.decal((at[0] + x, at[1] + y), size, lift if shape == 'halo' else lift + raised)))
            elif shape == 'frost':
                out.append((name, self.frost(box, t, rows, seed, SKIN + raised)))
            elif shape == 'wrap' and t['rows'] == 'collar':
                out.append((name, [q for f in ('front', 'back') for q in self.grid(box, f).strip(2, 4, *band, (0, 1), (0, 1), 0, wrapped)]))
            elif shape == 'wrap':
                out.append((name, self.round(box, band, (0, 1), (0, 1), 0, wrapped, t['model'] if wide and band[0] < rows else None)))
                if padded:
                    out.append(('pad', grid.decal((at[0] - 1, at[1]), (4, 2), wrapped + STEP / 2)))
            else:
                out.append((name, grid.decal(at, (w, h), wrapped + STEP * 0.75)))
        return out

    def drip(self, up):
        """Where the first open wound drips from, as `drip_point` has it."""
        for part, kind, severe, tended, seed in self.wounds:
            if kind != 'bleed' or tended or not self.gore:
                continue
            t, on = target(part), self.model.find(target(part)['model'])
            box = on.box()
            facing, at = self.place(box, t, seed, CODES.index(part))
            rows, over, wide = self.cloth(t['model'])
            cloth = at[1] + SIZES[t['size']][0][1] / 2 < rows
            lift = over if cloth else HAIR if t['model'] == 'head' and (facing != 'front' or at[1] < 3) else SKIN
            grid = self.grid(box, facing, t['model'] if cloth and wide else None)
            name = next(n for s, shape, n in layers(kind, severe, tended, seed, t['size'], True) if shape == 'run' and s == ('cloth' if cloth else 'skin'))
            m, move = on.move(up)
            return m @ grid.point(drip(name, at, grid.size), lift) + move
        return None

    def round(self, box, band, ends, edge, start, lift, wide=None):
        out = []
        for facing in ('front', 'east', 'back', 'west'):
            grid = self.grid(box, facing, wide)
            out += grid.strip(0, grid.size[0], *band, ends, edge, start, lift)
            start += grid.size[0]
        return out

    def frost(self, box, t, covered, seed, lift):
        start, edge = (seed & 15) * 5.0, (2, 2)
        if isinstance(t['frost'], tuple):
            skip, cap = t['frost']
            first, last = rows_of(t['rows'], box[1][1] - box[0][1])
            top = max(first + skip, covered)
            h = last - top
            if h < 1:
                return []
            end = 2 if h >= 6 else 1 if h >= 3 else 0
            out = self.round(box, (top, h), (end, 0 if cap else end), edge, start, lift)
            if cap:
                grid = self.grid(box, 'end')
                out += grid.strip(0, grid.size[0], 0, grid.size[1], (0, 0), edge, start, lift)
            return out
        return [q for f, x, y, w, h in t['frost'] if y >= covered
                for q in self.grid(box, f).strip(x, w, y, h, (0, 0), edge, start, lift + (HAIR - SKIN if t['model'] == 'head' and f != 'front' else 0))]

    def wound_pass(self, canvas, up, cloth_pass):
        # Without gore a bleeding wound is all bandage and hides its own infection.
        hidden = lambda w: not self.gore and w[1] == 'infection' and any(o[1] == 'bleed' and (o[0], o[4]) == (w[0], w[4]) for o in self.wounds)
        for order, wound in sorted(enumerate(self.wounds), key=lambda w: w[1][1] != 'infection'):
            if hidden(wound):
                continue
            part = self.model.find(target(wound[0])['model'])
            for name, quads in self.marks(part.box(), wound, cloth_pass, order):
                for points, uv in quads:
                    canvas.quad(points, uv, part.move(up), sprite(name))

    def draw(self, canvas, up=(np.eye(3), np.zeros(3))):
        canvas.model(self.model, self.skin, up=up)
        self.wound_pass(canvas, up, False)
        for g in self.garments:
            grow, parts = GARMENTS[g]
            worn = humanoid((64, 64), grow, False, parts)
            for p in worn.children:
                src = self.model.find(p.name)
                p.at, p.turn = src.at, src.turn
            tint = {'shirt': (200, 110, 70), 'trousers': (140, 112, 88)}[g]
            canvas.model(worn, image(TEX / f'entity/citizen/garment_{g}.png'), [v / 255 for v in tint], up)
        self.wound_pass(canvas, up, True)


# ---- the cow, as in mob_wounds.rs ----------------------------------------------------------------

# Body plan part: model part, wire index, what of it a mark may take. The snout is the head's second box.
SNOUT = ('nose', 'jaw')
COW = {'torso': ('body', 0, 'any'), 'head': ('head', 2, 'any'), 'left_eye': ('head', 3, 'left eye'), 'right_eye': ('head', 4, 'right eye'),
       'left_ear': ('head', 5, 'left ear'), 'right_ear': ('head', 6, 'right ear'), 'nose': ('head', 7, (0.5, 0.65)), 'jaw': ('head', 8, (0.5, 1.0)), 'front_left_leg': ('left_front_leg', 10, 'any'),
       'front_left_foot': ('left_front_leg', 11, 'foot'), 'front_right_leg': ('right_front_leg', 12, 'any'), 'front_right_foot': ('right_front_leg', 13, 'foot'),
       'rear_left_leg': ('left_hind_leg', 14, 'any'), 'rear_left_foot': ('left_hind_leg', 15, 'foot'),
       'rear_right_leg': ('right_hind_leg', 16, 'any'), 'rear_right_foot': ('right_hind_leg', 17, 'foot')}


COW_FACE = rust('mob_face.rs', '"cow" | "mooshroom" => ([#, #, #], (Front, [#, #, #, #]), Some((Side, [#, #, #, #]))),')
COW_FACE = {'head': COW_FACE[:3], 'eye': COW_FACE[3:7], 'ear': COW_FACE[7:]}


def rows_of_leg(spot, limb, height):
    """`rows` of mob_wounds.rs: a leg ends where its foot begins."""
    foot = max(math.floor(height - max(even(height * 0.25), 2)), 0)
    return (foot, height) if spot == 'foot' else (0, foot) if limb and spot == 'any' and height >= 4 else (0, height)


def unit(k, s=1.0):
    v = np.zeros(3)
    v[k] = s
    return v


class Beast:
    def __init__(self, model, skin, wounds=(), gore=True):
        self.model, self.skin, self.wounds, self.gore = model, skin, wounds, gore
        self.rest = {name: rot(*model.find(part).turn) for name, (part, _, _) in COW.items() if model.find(part)}
        # What `encode_body` can send: eight marks, of a part one bleeding, burn, frost and scar, three cuts five seeds apart.
        assert len(wounds) <= MAX_MARKS, wounds
        for name in {w[0] for w in wounds}:
            of = [w for w in wounds if w[0] == name]
            cuts = [w[4] for w in of if w[1] in ('cut', 'bleed')]
            assert len(cuts) <= MAX_PART_CUTS and cuts == [cuts[0] + 5 * n & 15 for n in range(len(cuts))] if cuts else True, wounds
            rest = ['scar' if 'scar' in w[1] else w[1] for w in of if w[1] != 'cut']
            assert len(rest) == len(set(rest)) and 'infection' not in rest, wounds

    @staticmethod
    def downward(rest, among):
        along = [(k, rest @ unit(k)) for k in among]
        way = 1 if any(abs(v[1]) > 0.5 for _, v in along) else 2
        # Rust's max_by keeps the last of equals.
        k, v = max(reversed(along), key=lambda a: abs(a[1][way]))
        return k, -1 if v[way] < 0 else 1

    def faces(self, box, rest):
        out = []
        for k in range(3):
            down = self.downward(rest, [(k + 1) % 3, (k + 2) % 3])
            for sign in (-1, 1):
                grid = Grid(*box, k, sign, down)
                if min(grid.size) >= 1:
                    out.append((rest @ unit(k, sign), grid))
        return out

    def place(self, box, rest, name, seed):
        _, code, spot = COW[name]
        faces, limb = self.faces(box, rest), name.endswith('leg') or name.endswith('foot')
        if isinstance(spot, str) and ' ' in spot:
            side, what = spot.split()
            grid = Grid(*box, 2, -1, (1, 1)) if what == 'eye' else Grid(*box, 0, 1 if side == 'left' else -1, (1, 1))
            w, h, d = COW_FACE['head']
            assert np.allclose(grid.size, (w if what == 'eye' else d, h))
            x, y, w, h = COW_FACE[what]
            area = (grid.size[0] - x - w if side == 'left' else x, y, w, h)
            places = [max(math.floor(area[i + 2] - 2 + 1.001), 1) for i in (0, 1)]
            index = pick(places[0] * places[1], seed, code)
            step = index % places[0], index // places[0]
            return grid, tuple(max(min(area[i] + step[i], math.floor(grid.size[i] - 2)), 0) for i in (0, 1)), 'tiny', area
        if isinstance(spot, tuple):
            grid = min(faces, key=lambda f: f[0][2])[1]
            at = lambda share, span: math.floor(share * max(span, 0) + 1e-3)
            x, y = at(spot[0], grid.size[0] - 2), at(spot[1], grid.size[1] - 2)
            return grid, (x, y), 'tiny', (x, y, min(2, grid.size[0] - x), min(2, grid.size[1] - y))
        largest = 'tiny' if spot == 'foot' else 'large' if name == 'torso' else 'small'
        rooms = []
        for normal, grid in faces:
            if not (abs(normal[1]) < 0.7 if limb else normal[1] < 0.7):
                continue
            order = ['large', 'small', 'tiny'][['large', 'small', 'tiny'].index(largest):]
            first, last = rows_of_leg(spot, limb, grid.size[1])
            size = next((s for s in order if all(SIZES[s][0][i] <= (grid.size[0], last - first)[i] + 1e-3 for i in (0, 1))), 'tiny')
            w, h = max(grid.size[0] - SIZES[size][0][0], 0), max(last - SIZES[size][0][1], 0)
            top = math.floor(min(first, h))
            n = lambda span: math.floor(span + 1.001)
            rooms.append((grid, size, top, n(w), n(h - top), (0, first, grid.size[0], last - first)))
        index = pick(sum(r[3] * r[4] for r in rooms), seed, code)
        for grid, size, top, across, down, area in rooms:
            if index < across * down:
                return grid, (index % across, top + index // across), size, area
            index -= across * down

    def ring(self, box, long, band, ends, edge, lift):
        out, start = [], 0.0
        a, b = (long + 1) % 3, (long + 2) % 3
        for k, sign in ((a, -1), (b, 1), (a, 1), (b, -1)):
            grid = Grid(*box, k, sign, (long, 1))
            out += grid.strip(0, grid.size[0], *band, ends, edge, start, lift)
            start += grid.size[0]
        return out

    def bandage(self, box, rest, name, at, lift):
        grid, (x, y), size, area = at
        (w, h), _ = SIZES[size]
        extent = box[1] - box[0]
        left, right = max(x - 1, 0), min(x + w + 1, grid.size[0])
        pad = grid.strip(left, right - left, y, min(h, grid.size[1] - y), (0, 1), (0, 1), 0, lift + STEP / 2)
        if COW[name][0] == 'head':
            up, sign = self.downward(rest, [0, 1, 2])
            out = self.ring(box, up, (1 if sign > 0 else extent[up] - 3, 2), (0, 1), (0, 1), lift) if extent[up] >= 6 else []
            return out + pad
        long = max(reversed(range(3)), key=lambda k: extent[k])
        spot = COW[name][2]
        first, last = (sorted(grid.point((0, v), 0)[long] - box[0][long] for v in (area[1], area[1] + area[3]))
                       if name.endswith('leg') or name.endswith('foot') else (0, extent[long]))
        high = min(6 if size == 'large' else 4 if spot == 'any' else 3, last - first)
        middle = grid.point((x + w / 2, y + h / 2), 0)[long]
        start = even(middle - box[0][long] - high / 2)
        ring = self.ring(box, long, (max(min(start, last - high), first), high), (0, 1), (0, 1), lift)
        return ring + (pad if grid.axis == long else [])

    def frost(self, box, rest, name, at, lift):
        _, code, spot = COW[name]
        start, edge = code & 15, (2, 2)
        grid, _, _, (x, y, wide, high) = at
        if isinstance(spot, tuple) or ' ' in spot:
            return grid.strip(x, wide, y, high, (0, 0), edge, start, lift)
        limb, head, out = name.endswith('leg'), COW[name][0] == 'head', []
        for normal, grid in self.faces(box, rest):
            w, h = grid.size
            sole, top = normal[1] > 0.7, normal[1] < -0.7
            if spot == 'foot':
                if top:
                    continue
                first, last, ends = (0, h, (0, 0)) if sole else (rows_of_leg(spot, True, h)[0], h, (1, 0))
            elif limb:
                if sole or top:
                    continue
                first, last, ends = max(even(h * 0.25), y), y + high, (1, 1)
            elif head:
                if sole or top:
                    continue
                first, last, ends = even(h * 0.6), h, (1, 0)
            elif sole:
                continue
            else:
                first, last, ends = (0, h, (0, 0)) if top else (0, even(h * 0.5), (0, 2))
            rows = last - first
            if rows >= 1:
                out += grid.strip(0, w, first, rows, ends if sum(ends) <= rows else (0, 0), edge, start, lift)
        return out

    def draw(self, canvas, up=(np.eye(3), np.zeros(3))):
        canvas.model(self.model, self.skin, up=up)
        wrapped = set()
        for order, (name, kind, severe, tended, seed) in enumerate(self.wounds):
            part = self.model.find(COW[name][0])
            box, rest = part.box(int(name in SNOUT)), self.rest[name]
            at = grid, (x, y), size, _ = self.place(box, rest, name, seed)
            if tended or (kind == 'bleed' and not self.gore):
                # One bandage a part.
                if name in wrapped:
                    continue
                wrapped.add(name)
            base = MOB_OFFSET + STEP * order
            for surface, shape, sprite_name in layers(kind, severe, tended, seed, size, self.gore):
                if surface == 'cloth':
                    continue
                (dx, dy), span = frame(shape, size)
                if shape == 'wrap':
                    quads = self.bandage(box, rest, name, at, base + MOB_BANDAGE)
                elif shape == 'frost':
                    quads = self.frost(box, rest, name, at, base)
                else:
                    quads = grid.decal((x + dx, y + dy), span, base + (MOB_BANDAGE + STEP * 0.75 if shape == 'stain' else 0))
                for points, uv in quads:
                    canvas.quad(points, uv, self.model.chain(COW[name][0], up), sprite(sprite_name))


# ---- poses, as in action_poses.rs and limp.rs ----------------------------------------------------

HIPS = np.array(rust('action_poses.rs', 'const HIPS: [f32; 3] = [#, #, #];'))


def hinge(root, turn):
    by = rot(*turn)
    for p in root.children:
        if p.name.endswith('leg'):
            continue
        p.at = list(HIPS + by @ (np.array(p.at, float) - HIPS))
        m = by @ rot(*p.turn)
        p.turn = [math.atan2(m[2, 1], m[2, 2]), math.asin(min(max(-m[2, 0], -1), 1)), math.atan2(m[1, 0], m[0, 0])]


def walk(root, pos, speed):
    c = math.cos(pos * WALK)
    for name, x in (('right_arm', -c), ('left_arm', c), ('right_leg', c * STRIDE), ('left_leg', -c * STRIDE)):
        root.find(name).turn = [x * speed, 0.0, 0.0]


def clutch(root, where, severe):
    """The hold of one untended wound; the other hand crosses to a hurt arm."""
    strength = (PAIN[0] if severe else PAIN[1]) * PAIN[3] / FULL_PAIN
    left, goal = CLUTCH[where]
    arm, held = (root.find(n) for n in (('left_arm', 'right_arm') if left else ('right_arm', 'left_arm')))
    t = HOLD[0] + HOLD[1] * strength
    arm.turn = [a + (b - a) * t for a, b in zip(arm.turn, goal)]
    if where.endswith('Arm'):
        arm.at[0] += (-1 if left else 1) * REACH[0] * t
        arm.at[2] -= REACH[1] * t
        held.turn = [a + (b - a) * t for a, b in zip(held.turn, HELD)]
    hinge(root, [HUNCH * strength, 0, 0])


def flinch(root, ticks, rel):
    """Steps back; returns the shift in texels of the model's own space."""
    if not 0 <= ticks < FLINCH_TICKS:
        return np.zeros(3)
    k = math.sin(ticks / FLINCH_TICKS * math.pi)
    (hx,), (lo, hi, hy), (by,), (bx,), (sx, sz) = FLINCH
    head = root.find('head')
    head.turn[0] += hx * k
    head.turn[1] += min(max(rel, lo), hi) * hy * k
    hinge(root, [bx * k, math.sin(rel) * by * k, 0])
    # The layer's frame is +z forward and +x left; a model looks along -z with its left at +x.
    return np.array([math.sin(rel) * sx * k, 0, math.cos(rel) * sz * k]) * 16


def lunge(root, ticks):
    if not 0 <= ticks < LUNGE_TICKS:
        return np.zeros(3)
    k = math.sin(ticks / LUNGE_TICKS * math.pi)
    root.find('head').turn[0] -= LUNGE[1] * k * LUNGE_HEAD
    hinge(root, [LUNGE[1] * k, 0, 0])
    return np.array([0, 0, -LUNGE[0] * k * 16])


def limp(root, side, severity, pos, speed):
    """Returns how far the body drops, in texels."""
    phase = math.cos(pos * (1 - severity * RHYTHM) * WALK)
    amount, support = severity * speed, max(-phase if side == 1 else phase, 0)
    root.find('left_leg').turn[0] = -phase * STRIDE * speed * (1 - amount * SHORT if side == 1 else 1)
    root.find('right_leg').turn[0] = phase * STRIDE * speed * (1 - amount * SHORT if side == 2 else 1)
    hinge(root, [0, 0, (-1 if side == 1 else 1) * amount * support * LEAN])
    return amount * support * DIP * 16


QUAD = ['left_front_leg', 'right_front_leg', 'left_hind_leg', 'right_hind_leg']


def trot(root, pos, speed, hurt=None, amount=0.0):
    """The game's own four-legged walk, then the limp; returns how far the body drops, in texels."""
    phase, dip = math.cos(pos * WALK), 0.0
    for name, sign in zip(QUAD, (1, -1, -1, 1)):
        root.find(name).turn[0] = sign * phase * STRIDE * speed
    if hurt is not None:
        dip = amount * speed * max(phase if hurt in (0, 3) else -phase, 0) * QUAD_DIP
        for i, name in enumerate(QUAD):
            leg, a = root.find(name), amount if i == hurt else 0.0
            leg.turn[0] *= 1 - a * QUAD_SHORT
            leg.at[1] -= a * speed * QUAD_LIFT + dip
    return dip


# ---- sheets --------------------------------------------------------------------------------------

FONT = ImageFont.load_default(size=11)


class Sheet:
    def __init__(self, width):
        self.width, self.rows, self.row, self.x, self.y, self.high = width, [], [], 8, 8, 0

    def add(self, picture, label):
        if self.x + picture.width + 8 > self.width:
            self.newline()
        self.rows.append((self.x, self.y, picture, label))
        self.x += max(picture.width, int(FONT.getlength(label))) + 10
        self.high = max(self.high, picture.height + 16)

    def newline(self, gap=6):
        self.x, self.y, self.high = 8, self.y + self.high + gap, 0

    def title(self, text):
        if self.high:
            self.newline()
        self.rows.append((8, self.y, None, text))
        self.y += 18

    def save(self, name):
        self.newline()
        im = Image.new('RGB', (self.width, self.y), PAGE)
        draw = ImageDraw.Draw(im)
        for x, y, picture, label in self.rows:
            draw.text((x, y), label, INK, FONT)
            if picture:
                im.paste(picture, (x, y + 14))
        im.save(OUT / name)
        print(name, im.size)


def swatch(path, zoom=8):
    """A sprite at 8x on light and on dark ground."""
    im = Image.open(path).convert('RGBA')
    big = im.resize((im.width * zoom, im.height * zoom), Image.NEAREST)
    out = Image.new('RGB', (big.width * 2 + 16, big.height + 8), LIGHT)
    out.paste(DARK, (big.width + 8, 0, out.width, out.height))
    for x in (4, big.width + 12):
        out.paste(big, (x, 4), big)
    return out


def shot(body, turn=(0, 0), size=(176, 272), zoom=8, middle=(0.0, 8.0), back=LIGHT, shift=(0, 0, 0)):
    canvas = Canvas(size, zoom, np.array(middle), turn, back)
    body.draw(canvas, (np.eye(3), np.array(shift, float)))
    return canvas.picture()


def person(wounds=(), clothed=False, female=False, gore=True, skin='a'):
    sex = 'female' if female else 'male'
    tex = image(TEX / f'entity/citizen/underwear_{sex}_{skin}.png')
    return Person(colonist(f'none_{sex}'), tex, wounds, female, ('trousers', 'shirt') if clothed else (), gore=gore)


def cow(wounds=(), gore=True):
    return Beast(vanilla('minecraft:cow#main'), image(VANILLA / 'assets/minecraft/textures/entity/cow/cow_temperate.png'), wounds, gore)


def cow_shot(wounds=(), gore=True, turn=(-40, 12), size=(272, 232), body=None, shift=(0, 0, 0), zoom=8):
    return shot(body or cow(wounds, gore), turn, size, zoom, (0.0, 11.5), LIGHT, shift)


def both_sides(sheet, label, **look):
    sheet.add(shot(person(**look)), f'{label}: front')
    sheet.add(shot(person(**look), (180, 0)), 'back')


def neighbours(sheet, names):
    for path in names:
        sheet.add(swatch(TEX / path), f'neighbour {Path(path).stem}')


def sprites(sheet, names):
    for name in names:
        sheet.add(swatch(WOUNDS / f'{name}.png'), name)


def wound(part, kind, severe=False, tended=False, seed=0):
    return part, kind, severe, tended, seed


def sized(*kinds):
    return [f'{k}_{s}_{i}' for k in kinds for s, n in (('large', 3), ('small', 3), ('tiny', 1)) for i in range(n)]


def sheet_219():
    s = Sheet(1500)
    small = dict(size=(154, 220), zoom=6, middle=(0.0, 8.0))
    cycle = 2 * math.pi / WALK
    tight = dict(size=(124, 184), zoom=5, middle=(0.0, 8.0))
    s.title('#219 walking, unhurt and holding one mild or severe cut: two steps from the front, one from behind')
    for view, turn, step in (('', (-28, 8), 0), ('', (-28, 8), 4), ('behind', (152, 8), 4)):
        for where, part in ((None, None), ('Head', 'head'), ('Neck', 'neck'), ('Belly', 'torso'), ('LeftArm', 'left_arm'), ('RightArm', 'right_arm')):
            for severe in (False, True) if where else (False,):
                p = person([wound(part, 'cut', severe, seed=2)] if where else [], True)
                walk(p.model, cycle * step / 8, 0.7)
                if where:
                    clutch(p.model, where, severe)
                s.add(shot(p, turn, **tight), f'{where} {"severe" if severe else "mild"}' if where else f'{view or "front"} {step}/8')
        s.newline()
    s.title('#219 the same hold seen along the arm: the hand is on the other arm, not in the air')
    for where, part, turns in (('LeftArm', 'left_arm', ((-75, 20), (0, 50))), ('RightArm', 'right_arm', ((75, 20), (0, 50)))):
        for turn in turns:
            for severe in (False, True):
                p = person([wound(part, 'cut', severe, seed=2)])
                walk(p.model, cycle / 4, 0.7)
                clutch(p.model, where, severe)
                s.add(shot(p, turn, **small), f'{where} {"severe" if severe else "mild"}')
    s.title(f'#219 flinch, {FLINCH_TICKS:.0f} ticks: struck from the front, then from its right (seen from the side)')
    for rel, turn in ((0.0, (62, 6)), (math.pi / 2, (-28, 8))):
        for tick in (0, 1, 2, 3.5, 5, 6, 7):
            p = person(clothed=True)
            step = flinch(p.model, tick, rel)
            s.add(shot(p, turn, shift=step, **small), f'tick {tick}')
        s.newline()
    s.title(f'#219 lunge of a biter, {LUNGE_TICKS:.0f} ticks: a raider and a wolf (the bitten one flinches)')
    raider = lambda: Person(humanoid((64, 32)), image(TEX / 'entity/raiders/barbarian1.png'), painted=True)
    for tick in (0, 1, 2, 4, 6, 7, 8):
        p = raider()
        step = lunge(p.model, tick)
        s.add(shot(p, (62, 6), (176, 220), 6, (-1.5, 8.0), shift=step), f'tick {tick}')
    s.newline()
    for tick in (0, 1, 2, 4, 6, 7, 8):
        w = Beast(vanilla('minecraft:wolf#main'), image(VANILLA / 'assets/minecraft/textures/entity/wolf/wolf.png'))
        k = math.sin(tick / LUNGE_TICKS * math.pi) if tick < LUNGE_TICKS else 0.0
        w.model.find('head').turn[0] += LUNGE[1] * k * 0.5
        s.add(cow_shot(body=w, turn=(62, 6), size=(176, 176), zoom=6, shift=(0, 0, -LUNGE[0] * k * 16)), f'tick {tick}')
    s.title('#219 limp over one stride: a sound colonist, one with a hurt left leg, a raider with a hurt right leg')
    for make, side in ((lambda: person(clothed=True), 0), (lambda: person([wound('left_leg', 'cut', True, seed=1)], True), 1), (raider, 2)):
        for i in range(8):
            p = make()
            severity = 1.0 if side else 0.0
            pos = cycle * i / 8 / (1 - severity * RHYTHM)
            walk(p.model, pos, 0.7)
            drop = limp(p.model, side, severity, pos, 0.7)
            s.add(shot(p, (-28, 6), shift=(0, drop, 0), **small), f'{i}/8')
        s.newline()
    s.title('#219 limp of a four-legged animal over one stride: sound, then a hurt left foreleg')
    for hurt in (None, 0):
        for i in range(8):
            c = cow([wound('front_left_leg', 'bleed', True, seed=2)] if hurt is not None else [])
            drop = trot(c.model, cycle * i / 8, 0.7, hurt, 1.0)
            s.add(cow_shot(body=c, turn=(62, 6), size=(176, 132), zoom=4, shift=(0, drop, 0)), f'{i}/8')
        s.newline()
    s.save('injury-219.png')


def composite(sheet, title, on_person, on_cow, gores=(True,)):
    """Before and after on a colonist's front and back, bare and clothed, and on a cow."""
    sheet.title(f'{title}: colonist')
    both_sides(sheet, 'before')
    for severe, word in ((False, 'mild'), (True, 'severe')):
        both_sides(sheet, word, wounds=on_person(severe))
    sheet.newline()
    both_sides(sheet, 'clothed before', clothed=True)
    for severe, word in ((False, 'mild'), (True, 'severe')):
        both_sides(sheet, f'clothed {word}', wounds=on_person(severe), clothed=True)
    if False in gores:
        sheet.newline()
        for severe, word in ((False, 'mild'), (True, 'severe')):
            both_sides(sheet, f'gore off {word}', wounds=on_person(severe), gore=False)
        both_sides(sheet, 'gore off clothed', wounds=on_person(True), clothed=True, gore=False)
    sheet.title(f'{title}: cow')
    sheet.add(cow_shot(), 'before')
    for gore in gores:
        for severe, word in ((False, 'mild'), (True, 'severe')):
            for turn in ((-40, 14), (140, 14)):
                sheet.add(cow_shot(on_cow(severe), gore, turn), f'{word}{"" if gore else " gore off"}')


def cow_heads(sheet, title, kind):
    """Each eye and each ear of a cow alone, from its own side."""
    sheet.title(title)
    close = dict(size=(168, 150), zoom=9)
    for part, turn in (('left_eye', 0), ('right_eye', 0), ('left_ear', 78), ('right_ear', -78)):
        for wounds, word in (((), 'before'), ([wound(part, kind, True)], part)):
            canvas = Canvas(close['size'], close['zoom'], np.array((0.0 if not turn else -11.0 * math.copysign(1, turn), 4.5)), (turn, 0), LIGHT)
            cow(wounds).draw(canvas)
            sheet.add(canvas.picture(), word)


def sheet_220():
    s = Sheet(1500)
    s.title('#220 frostbite sprites')
    sprites(s, ['frost_mild', 'frost_severe'])
    neighbours(s, ['block/ice_box_frost.png'])
    parts = ['nose', 'left_ear', 'right_ear', 'left_finger', 'right_hand', 'right_foot']
    composite(s, '#220 nose, ears, fingers, hand, foot', lambda deep: [wound(p, 'frost', deep, seed=i) for i, p in enumerate(parts)],
              lambda deep: [wound(p, 'frost', deep) for p in ('left_ear', 'right_ear', 'nose', 'jaw', 'front_left_foot', 'front_right_foot', 'rear_left_foot', 'rear_right_leg')])
    cow_heads(s, '#220 the eyes and ears of a cow, each alone', 'frost')
    s.title('#220 each part alone, severe')
    for part in ('nose', 'jaw', 'left_ear', 'left_eye', 'head', 'neck', 'left_finger', 'left_hand', 'left_arm', 'left_toe', 'left_foot', 'left_leg', 'torso'):
        s.add(shot(person([wound(part, 'frost', True)]), (32, 8), (104, 172), 5), part)
    s.save('injury-220.png')


def sheet_221():
    s = Sheet(1500)
    s.title('#221 cut sprites: skin, deep, cloth, deep cloth, scar')
    sprites(s, sized('cut_skin', 'cut_deep', 'cut_cloth', 'cut_cloth_deep', 'scar_cut'))
    neighbours(s, ['item/medicine.png'])
    parts = [('torso', 1), ('torso', 2), ('left_arm', 0), ('right_arm', 5), ('left_leg', 2), ('head', 0)]
    # A part's cuts lie five seeds apart, three at most.
    flank = [('torso', n) for n in (4, 9, 14)]
    composite(s, '#221 cuts', lambda deep: [wound(p, 'cut', deep, seed=n) for p, n in parts],
              lambda deep: [wound(p, 'cut', deep, seed=n) for p, n in flank + [('head', 2), ('front_left_leg', 1), ('rear_right_leg', 3)]], (True, False))
    cow_heads(s, '#221 the eyes and ears of a cow, each cut alone', 'cut')
    s.title('#221 a cut on the front left leg of a cow, all sixteen places, seen from its side: never on the three rows of the foot (frozen here)')
    for seed in range(16):
        c = cow([wound('front_left_leg', 'cut', True, seed=seed), wound('front_left_foot', 'frost')])
        leg = c.model.find('left_front_leg')
        grid = c.place(leg.box(), c.rest['front_left_leg'], 'front_left_leg', seed)[0]
        for p in c.model.children:
            p.shown = p is leg
        turn = {(2, -1): 0, (2, 1): 180, (0, -1): -90, (0, 1): 90}[grid.axis, grid.sign]
        x = {0: 4, 180: -4, 90: -5, -90: 5}[turn]
        canvas = Canvas((72, 120), 8, np.array((float(x), 18.0)), (turn, 0), LIGHT)
        c.draw(canvas)
        s.add(canvas.picture(), f'seed {seed}')
    s.title('#221 one torso cut on eight people: each has their own place, front or back')
    for seed in range(8):
        look = dict(wounds=[wound('torso', 'cut', True, seed=seed)])
        s.add(shot(person(**look), (0, 0), (82, 172), 5), f'seed {seed}')
        s.add(shot(person(**look), (180, 0), (82, 172), 5), 'back')
    s.title('#221 a neck wound: mild and severe cut, burn, bleeding, bandaged, and on a woman')
    for look in ([wound('neck', 'cut')], [wound('neck', 'cut', True)], [wound('neck', 'burn', True)], [wound('neck', 'bleed', True)], [wound('neck', 'cut', True, True)]):
        s.add(shot(person(look), (0, 0), (110, 172), 5), ('severe ' if look[0][2] else 'mild ') + look[0][1] + (', tended' if look[0][3] else ''))
    s.add(shot(person([wound('neck', 'cut', True)], female=True), (0, 0), (110, 172), 5), 'cut, woman')
    s.title('#221 healed: scars, on a man, a woman and a cow')
    healed = [wound(p, 'scar', seed=n) for p, n in parts if (p, n) != ('torso', 2)]
    both_sides(s, 'man', wounds=healed)
    both_sides(s, 'woman', wounds=healed, female=True)
    s.add(cow_shot([wound(p, 'scar', seed=n) for p, n in (('torso', 0), ('head', 2), ('front_left_leg', 1), ('rear_left_leg', 3))]), 'cow')
    s.save('injury-221.png')


def sheet_222():
    s = Sheet(1500)
    s.title('#222 burn sprites: red, charred, singed cloth, charred cloth, scar, and the faint tint without gore')
    sprites(s, sized('burn_skin', 'burn_deep', 'burn_cloth', 'burn_cloth_deep', 'scar_burn', 'burn_faint'))
    neighbours(s, ['item/medicine.png'])
    parts = [('torso', 2), ('torso', 3), ('left_arm', 3), ('right_hand', 1), ('left_leg', 4), ('head', 3)]
    # An animal's part has one burn.
    composite(s, '#222 burns', lambda deep: [wound(p, 'burn', deep, seed=n) for p, n in parts],
              lambda deep: [wound(p, 'burn', deep, seed=n) for p, n in (('torso', 4), ('head', 0), ('front_left_leg', 2), ('rear_left_leg', 1), ('rear_right_leg', 6))], (True, False))
    s.title('#222 one torso burn on four cows, both sides')
    for seed in (1, 4, 7, 10):
        for turn in ((-40, 14), (140, 14)):
            s.add(cow_shot([wound('torso', 'burn', True, seed=seed)], turn=turn, size=(170, 145), zoom=5), f'seed {seed}')
    s.title('#222 healed: burn scars, and a burn under a bandage')
    healed = [wound(p, 'burn_scar', True, seed=n) for p, n in parts if (p, n) != ('torso', 3)]
    both_sides(s, 'man', wounds=healed)
    both_sides(s, 'woman', wounds=healed, female=True)
    both_sides(s, 'bandaged', wounds=[wound(p, 'burn', True, True, n) for p, n in parts])
    s.add(cow_shot([wound('torso', 'burn_scar', True, seed=4), wound('front_left_leg', 'burn_scar', True, seed=2)]), 'cow')
    s.save('injury-222.png')


def infected(wounds, severe):
    """The wounds, then the hue round each, as many as a body can show."""
    return wounds + [wound(p, 'infection', severe, seed=n) for p, _, _, _, n in wounds][:int(MAX_WOUNDS) - len(wounds)]


def sheet_223():
    s = Sheet(1500)
    s.title('#223 infection sprites, mild and severe, then without gore')
    sprites(s, [f'infection_{v}_{z}' for v in ('mild', 'severe', 'faint_mild', 'faint_severe') for z in ('large', 'small', 'tiny')])
    neighbours(s, ['item/medicine.png'])
    base = [wound(p, 'cut', False, seed=n) for p, n in (('torso', 1), ('left_arm', 0), ('head', 3))]
    s.title('#223 a cut: clean, infected, badly infected, cured')
    for female in (False, True):
        both_sides(s, 'clean', wounds=base, female=female)
        for severe, word in ((False, 'infected'), (True, 'badly infected')):
            both_sides(s, word, wounds=infected(base, severe), female=female)
        both_sides(s, 'cured', wounds=base, female=female)
    s.title('#223 badly infected torso cut (seed 1) with gore on and off: closed, then still bleeding, where the bandage hides the hue')
    for kind, word in (('cut', 'closed'), ('bleed', 'bleeding')):
        for gore in (True, False):
            for severe in (False, True):
                look = infected([wound('torso', kind, True, seed=1)], severe)
                s.add(shot(person(look, gore=gore)), f'{word}, {"bad" if severe else "mild"}{"" if gore else ", gore off"}')
    s.newline()
    for gore in (True, False):
        both = infected([wound('left_arm', 'bleed', True, seed=0), wound('torso', 'cut', True, seed=1)], True)
        both_sides(s, f'bleeding arm, closed torso{"" if gore else ", gore off"}', wounds=both, gore=gore)
    s.title('#223 on every skin tone; clothes hide it')
    ill = [wound('torso', 'cut', seed=1), wound('left_arm', 'cut', seed=0), wound('torso', 'infection', True, seed=1), wound('left_arm', 'infection', seed=0)]
    for skin in 'abdw':
        both_sides(s, f'skin {skin}', wounds=ill, skin=skin)
    both_sides(s, 'clothed', wounds=ill, clothed=True)
    s.newline()
    for skin in 'abdw':
        both_sides(s, f'gore off, skin {skin}', wounds=ill, skin=skin, gore=False)
    s.save('injury-223.png')


def blood(name):
    text = (ROOT / 'src/engine/blood_drops.rs').read_text(encoding='utf-8')
    return [int(re.search(rf'const {name}: u32 = 0x(..)(..)(..);', text)[k], 16) for k in (1, 2, 3)]


def spot_shapes():
    text = (ROOT / 'src/engine/blood_drops.rs').read_text(encoding='utf-8')
    body = text.split('const SHAPES')[1].split('= [')[1].split('\n];')[0]
    return [[(int(x), int(z), wet == 'true') for x, z, wet in re.findall(r'\((-?\d+), (-?\d+), (true|false)\)', one)] for one in body.split('&[')[1:]]


class Scene:
    """A body that stood still for `seconds` since it began to drip every `every`, with the drops and spots of blood_drops.rs."""

    def __init__(self, body, every, seconds, stopped=0.0, bled=None):
        # `bled` is the body before it was tended, `stopped` seconds ago.
        self.body, self.every, self.seconds, self.stopped, self.bled = body, every, seconds, stopped, bled or body

    def draw(self, canvas, up):
        still, flat = (np.eye(3), np.zeros(3)), [(1, 0), (0, 0), (0, 1), (1, 1)]
        ground = image(TEX / 'block/steel_floor.png')
        # A body is drawn smaller than the blocks it stands on.
        block = 16 / SCALE
        for x in (-block, 0):
            for z in (-block, 0):
                canvas.quad([[x + block, 24, z], [x, 24, z], [x, 24, z + block], [x + block, 24, z + block]], flat, still, ground)
        self.body.draw(canvas, up)
        source = self.bled.drip(up)
        if source is None:
            return
        colour = {w: np.array([[(*blood(w), 255.0)]]) for w in ('WET', 'DARK')}
        texel, shapes, spots = 1 / SCALE, spot_shapes(), []
        # At yaw 0 the world is the model with y and z turned round.
        cell = [math.floor(source[0] / texel), math.floor(-source[2] / texel)]
        height = (24 - source[1]) / block
        for nth in range(int((self.seconds - self.stopped) / self.every) + 1):
            age = self.seconds - nth * self.every
            landed = age - math.sqrt(height / FALL)
            if landed < 0:
                y = source[1] + FALL * age * age * block
                top = max(y - texel, source[1])
                for dx, dz in ((texel / 2, 0), (0, texel / 2)):
                    for low, high, tone in ((min(y, 24), y - texel / 2, 'WET'), (y - texel / 2, top, 'DARK')):
                        if low > high:
                            a, b = [source[0] - dx, source[2] + dz], [source[0] + dx, source[2] - dz]
                            canvas.quad([[b[0], high, b[1]], [a[0], high, a[1]], [a[0], low, a[1]], [b[0], low, b[1]]], flat, still, colour[tone])
            elif landed < SPOT_SECONDS:
                spots.append((nth, landed > SPOT_SECONDS - DRY_SECONDS))
        for order, (nth, drying) in enumerate(spots):
            for a, b, wet in shapes[nth % len(shapes)]:
                a, b = [(a, b), (-b, a), (-a, -b), (b, -a)][nth // len(shapes) % 4]
                if wet or not drying:
                    x, z, y = (cell[0] + a) * texel, -(cell[1] + b + 1) * texel, 24 - 0.05 - order * 0.005
                    canvas.quad([[x + texel, y, z], [x, y, z], [x, y, z + texel], [x + texel, y, z + texel]], flat, still, colour['WET' if wet and not drying else 'DARK'])


def sheet_224():
    s = Sheet(1500)
    s.title('#224 bleeding sprites: skin, deep, cloth, deep cloth, bandage, pad, stain')
    sprites(s, sized('bleed_skin', 'bleed_deep', 'bleed_cloth', 'bleed_cloth_deep') + ['bandage', 'pad'] + sized('stain'))
    neighbours(s, ['item/medicine.png', 'item/herbal_medicine.png'])
    parts = [('torso', 1), ('torso', 2), ('left_arm', 0), ('right_arm', 5), ('left_leg', 2), ('head', 1)]
    beast = [('torso', 3), ('head', 2), ('front_left_leg', 1), ('rear_right_foot', 3)]
    composite(s, '#224 bleeding', lambda deep: [wound(p, 'bleed', deep, seed=n) for p, n in parts],
              lambda deep: [wound(p, 'bleed', deep, seed=n) for p, n in beast], (True, False))
    s.title('#224 tended: the bleeding stops, the bandage shows what bled')
    dressed = [wound(p, 'cut', True, True, n) for p, n in parts]
    both_sides(s, 'bare', wounds=dressed)
    both_sides(s, 'clothed', wounds=dressed, clothed=True)
    both_sides(s, 'woman', wounds=dressed, female=True)
    s.newline()
    for turn in ((-40, 14), (140, 14)):
        s.add(cow_shot([wound(p, 'cut', True, True, n) for p, n in beast], True, turn), 'cow')
    s.title('#224 the dressing is where the wound was: a woman (torso), then the torso of a cow (seeds 0 to 3)')
    for seed in (0, 1, 4):
        woman = person(female=True)
        turn = (180 if woman.place(woman.model.find('body').box(), target('torso'), seed, CODES.index('torso'))[0] == 'back' else 0, 0)
        for tended in (False, True):
            s.add(shot(person([wound('torso', 'cut' if tended else 'bleed', True, tended, seed)], female=True), turn, (130, 200), 6), f'seed {seed} {"tended" if tended else "bleeding"}')
    s.newline()
    for seed in range(4):
        grid = cow().place(cow().model.find('body').box(), cow().rest['torso'], 'torso', seed)[0]
        # The camera looks at the side the wound is on.
        facing = cow().rest['torso'] @ unit(grid.axis, grid.sign)
        turn = (35, 6) if facing[2] < -0.5 else (145, 6) if facing[2] > 0.5 else (-60 if facing[0] < -0.5 else 60, 20)
        for tended in (False, True):
            s.add(cow_shot([wound('torso', 'cut' if tended else 'bleed', True, tended, seed)], turn=turn, size=(176, 150), zoom=5), f'seed {seed} {"tended" if tended else "bleeding"}')
    s.title('#224 blood on the ground under a colonist who stands still: a drop leaves the run and the spots lie under it')
    slow, fast = [wound('left_arm', 'bleed', seed=0)], [wound('torso', 'bleed', True, seed=1), wound('left_arm', 'bleed', True, seed=0)]
    for label, look, every, seconds, stopped in (
            ('slow, a drop leaves', slow, 2.5, 2.6, 0), ('slow, 0.2 s on', slow, 2.5, 2.7, 0), ('fast, first drop', fast, 1.0, 0.15, 0), ('fast, after 2 s', fast, 1.0, 2.2, 0),
            ('fast, after 5 s', fast, 1.0, 5.2, 0), ('drying', fast, 1.0, 8.2, 4.0), ('gone', fast, 1.0, 12.0, 6.0)):
        # Drying and gone: it was tended meanwhile.
        now = [(p, 'cut', d, True, n) for p, _, d, _, n in look] if stopped else look
        s.add(shot(Scene(person(now), every, seconds, stopped, person(look)), (-24, 32), (200, 250), 7, (0.0, 9.0)), label)
    s.add(shot(Scene(person(fast, gore=False), 1.0, 5.2), (-24, 32), (200, 250), 7, (0.0, 9.0)), 'gore off')
    s.title('#224 the first texels of a drop, close to the wound it leaves')
    for label, look, turn in (('torso, mild, seed 1', [wound('torso', 'bleed', seed=1)], (0, 0)), ('torso, severe, seed 2', [wound('torso', 'bleed', True, seed=2)], (180, 0)), ('left arm, seed 0', slow, (0, 0)), ('neck', [wound('neck', 'bleed', True)], (0, 0))):
        s.add(shot(Scene(person(look), 1.0, 0.1), turn, (176, 176), 12, (1.0, 6.0)), label)
    s.save('injury-224.png')


def main():
    assert VANILLA and (VANILLA / 'entity-models.json').exists(), __doc__
    OUT.mkdir(parents=True, exist_ok=True)
    for sheet in (sheet_219, sheet_220, sheet_221, sheet_222, sheet_223, sheet_224):
        sheet()


if __name__ == '__main__':
    main()
