"""What a player can see of a mob at rest: the cloth and skin a mark can lie on (`lay_planes`) and which texels of them
another part hides (`Sight`). mob_marks.py makes the masks of src/engine/mob_skins.rs from it."""
import math
import re

import numpy as np

from mob_models import PLANE, WHOLE, Cube, extent, raw_boxes, seen, side_of, texels, volume, walk

# Never part of a trunk or a head: these move against it.
LIMBS = re.compile(r'leg|arm|ear|tail|chest|cube|shoulder|hand|haunch|root')
# How a player may stand to a mob, in degrees round it and above it.
VIEWS = [(yaw, pitch) for pitch in (-28, 0, 28) for yaw in range(0, 360, 45)]
SPOTS = (0.12, 0.5, 0.88)


def towards(yaw, pitch):
    """The way from a mob to the eye that sees it so; y runs down."""
    a, b = math.radians(yaw), math.radians(pitch)
    return np.array([math.sin(a) * math.cos(b), -math.sin(b), -math.cos(a) * math.cos(b)])


def lookup(mask, box, axis, points):
    """Whether points of a box's space lie before a texel that `mask` (as mob_models.texels lays it) has."""
    across, up = [k for k in range(3) if k != axis]
    a, b = ((points[..., k] - box[0][k]) / extent(box)[k] for k in (across, up))
    inside = (a >= 0) & (a < 1) & (b >= 0) & (b < 1)
    x, y = (np.clip(v * n, 0, n - 1).astype(int) for v, n in ((a, mask.shape[1]), (b, mask.shape[0])))
    return inside & mask[y, x]


# ---- cloth and skin ------------------------------------------------------------------------------


def lay_planes(skin):
    """Gives each trunk, head, arm and leg the surfaces its marks lie on: hood, coat, rags and the skin where they gape."""
    parts, down = {}, {}
    for name, part, move in walk('root', skin.shape.root):
        parts[name] = part, move
        for child in part['children']:
            down[child] = name

    def related(name, own):
        while name in down and name != own:
            name = down[name]
        return name == own

    for on, cube in skin.shape.parts.items():
        if (':' in on and not on.startswith('arms')) or cube.planes or cube.nth >= 64:
            continue
        turn, at = parts[cube.part][1]
        own, near = cube.box, []
        for name, (part, (m, t)) in parts.items():
            if not (related(name, cube.part) or cube.part == 'body' and not LIMBS.search(name) and down.get(name) == 'root' and name != 'head'):
                continue
            if not np.allclose(turn, m, atol=1e-4):
                continue
            shift = turn.T @ (t - at)
            for nth, (box, _) in enumerate(raw_boxes(part)):
                moved = tuple((b + shift).astype(np.float32) for b in box)
                gaps = [*(own[0] - moved[0])[[0, 2]], *(moved[1] - own[1])[[0, 2]]]
                high = min(own[1][1], moved[1][1]) - max(own[0][1], moved[0][1])
                if extent(box).min() < 0.9 or max(map(abs, gaps)) > 1.05 or high < 0.7 * extent(own)[1]:
                    continue
                # A box as large as another one is the same one named twice.
                if any(np.allclose(moved, n[3], atol=1e-3) for n in near):
                    continue
                if any((name, nth, *side) in skin.paint.ever for side in ((2, -1), (0, 1))):
                    near.append((name, nth, box, moved))
        if len(near) < 2:
            continue
        limb = cube.part.endswith(('leg', 'arm')) or on.startswith('arms')
        near.sort(key=lambda n: (-volume(n[3]), n[0], n[1]))
        planes = []
        for name, nth, box, moved in near:
            lo, hi = moved[0].copy(), moved[1].copy()
            # A coat counts as the trunk down to the waist, a sleeve as all of the arm.
            hi[1] = own[1][1] if limb else min(hi[1], own[1][1])
            if limb:
                lo[1] = own[0][1]
            plane = Cube(cube.part, PLANE + len(planes), (lo, hi), cube.rest, None, skin.paint)
            plane.skin, plane.source, plane.shift = skin, (name, nth), moved[0] - box[0]
            shown = {}
            for axis in range(3):
                for sign in (-1, 1):
                    mask = visible(skin, plane, box, near, axis, sign)
                    if mask is not None:
                        shown[cube.part, plane.nth, axis, sign] = mask
            if any(mask.any() for (*_, axis, _), mask in shown.items() if axis != 1):
                planes.append(plane)
                skin.paint.faces.update(shown)
        if len(planes) < 2 and (not planes or planes[0].source == (cube.part, cube.nth)):
            for plane in planes:
                for key in [k for k in skin.paint.faces if k[:2] == (cube.part, plane.nth)]:
                    del skin.paint.faces[key]
            continue
        # Wraps go round all of it.
        cube.box = tuple(f([own[i], *(p.box[i] for p in planes)], axis=0) for i, f in enumerate((np.min, np.max)))
        cube.planes, cube.nth = planes, WHOLE
        if cube.part == skin.head.part:
            around(skin, cube)


def around(skin, cube):
    """The eyes stay free of what goes round a head."""
    for side, at in skin.eye_texels:
        mine, grid = side_of(skin.head, side), side_of(cube, side)
        face = np.ones([max(int(np.ceil(2 * extent(cube.box)[k] - 1e-3)), 1) for k in reversed([k for k in range(3) if k != grid.axis])], bool)
        old = skin.paint.faces.get((cube.part, WHOLE, grid.axis, grid.sign), face)
        shown = seen(grid, old)
        for x, y in at:
            lo, hi = (mine.point(p, 0) - grid.corner for p in ((x, y), (x + 1, y + 1)))
            spans = [sorted(v[k] * s * n / size for v in (lo, hi)) for (k, s), n, size in zip((grid.right, grid.down), shown.shape[::-1], grid.size)]
            (a, b), (c, d) = ((int(np.floor(v[0] + 1e-3)), int(np.ceil(v[1] - 1e-3))) for v in spans)
            shown[max(c, 0):d, max(a, 0):b] = False
        skin.paint.faces[cube.part, WHOLE, grid.axis, grid.sign] = old


def visible(skin, plane, raw, near, axis, sign):
    """The texels of a plane that are painted in every skin and under no other box of `near`."""
    name, nth = plane.source
    painted = skin.paint.faces.get((name, nth, axis, sign))
    if painted is None:
        return None
    across, up = [k for k in range(3) if k != axis]
    whole = np.allclose(extent(raw), extent(plane.box), atol=1e-3)
    n = painted.shape[::-1] if whole else [max(int(round(2 * extent(plane.box)[k])), 1) for k in (across, up)]
    points = np.zeros((n[1], n[0], 9, 3))
    points[..., axis] = (plane.box[0] if sign < 0 else plane.box[1])[axis]
    steps = [(a, b) for b in SPOTS for a in SPOTS]
    for i, (a, b) in enumerate(steps):
        points[..., i, across] = plane.box[0][across] + (np.arange(n[0]) + a) / n[0] * extent(plane.box)[across]
        points[..., i, up] = plane.box[0][up] + ((np.arange(n[1]) + b) / n[1] * extent(plane.box)[up])[:, None]
    # The clipped end of a coat has no edge of its own.
    if axis == 1 and abs(points[0, 0, 0, 1] - ((raw[0] if sign < 0 else raw[1]) + plane.shift)[1]) > 1e-3:
        return np.zeros((n[1], n[0]), bool)
    # The back of a head some hood or other hides all of shows below what most wear.
    for worn in (skin.paint.ever, skin.paint.mostly):
        shown = lookup(painted, raw, axis, points - plane.shift)
        for other, k, box, moved in near:
            gap = ((moved[1] if sign > 0 else moved[0])[axis] - points[0, 0, 0, axis]) * sign
            over = worn.get((other, k, axis, sign))
            if over is not None and 1e-3 < gap < 1.1:
                shown &= ~lookup(over, moved, axis, points)
        if shown.any() or plane.part != skin.head.part:
            break
    return shown.all(2)


# ---- what other parts hide -----------------------------------------------------------------------


class Sight:
    """The painted sides of all boxes of a mob at rest, to look along straight lines: what any of its skins paints, or what most do."""

    def __init__(self, skins, hidden, most=False):
        self.sides, self.where = [], {}
        for skin in skins:
            painted = skin.paint.mostly if most else skin.paint.ever
            if skin.models.outer(skin.layer):
                root, image = skin.models.outer(skin.layer)
                for _, part, move in walk('root', root):
                    for box, faces in raw_boxes(part):
                        masks = [(k, s, m[..., 3] > 25) for k in range(3) for s in (-1, 1) if (m := texels(box, faces, k, s, image)) is not None]
                        self.sides += [(box, k, (box[0] if s < 0 else box[1])[k], m, move) for k, s, m in masks if m.any()]
            shut = []
            for name, part, move in walk('root', skin.shape.root):
                self.where[skin.layer, name] = move
                if name in hidden or any(part is p for p in shut):
                    shut += part['children'].values()
                    continue
                for nth, (box, _) in enumerate(raw_boxes(part)):
                    self.sides += [(box, k, (box[0] if s < 0 else box[1])[k], painted[name, nth, k, s], move)
                                   for k in range(3) for s in (-1, 1) if (name, nth, k, s) in painted and painted[name, nth, k, s].any()]

    def free(self, cube, points, normal):
        """How much of the views that face `normal` see each of `points` [n, k, 3] of a part's own space."""
        turn, at = self.where[cube.skin.layer, cube.part]
        ways = np.array([w for v in VIEWS if (w := towards(*v)) @ (turn @ normal) > 0.2])
        if not len(ways):
            return np.zeros(len(points))
        p = points.reshape(-1, 3) @ turn.T + at
        blocked = np.zeros((len(p), len(ways)), bool)
        for box, k, level, mask, (m, t) in self.sides:
            q, w = (p - t) @ m, ways @ m
            with np.errstate(divide='ignore', invalid='ignore'):
                far = (level - q[:, k, None]) / w[:, k]
            ahead = np.isfinite(far) & (far > 1e-3)
            blocked |= ahead & lookup(mask, box, k, q[:, None] + np.where(ahead, far, 0)[..., None] * w)
        return 1 - blocked.reshape(len(points), -1).mean(1)
