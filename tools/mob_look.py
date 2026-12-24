"""Pictures of a mob's bare boxes by depth, four pixels a texel, to tell what a player sees of a mark laid on one of them.
For the check in make_mob_faces.py alone: it knows nothing of the masks mob_sight.py makes the places from."""
import math
from functools import lru_cache

import numpy as np

from mob_models import extent, raw_boxes, texels, walk

ZOOM = 4
# From its sides a mob is thin: three times as large, and how far beside it, in texels, a mark may lie.
FINE, BESIDE = 12, 0.25
# How a person who looks at a mob may stand: all round it in eighths, level, above and below, and to its sides.
VIEWS = [(yaw, pitch) for pitch in (0, 28, -28) for yaw in range(0, 360, 45)]
ASIDE = [(85, 0), (95, 0), (-85, 0), (-95, 0)]


@lru_cache(None)
def basis(view):
    """Right, up and towards the eye, in the model's space where y runs down."""
    a, b = (math.radians(v) for v in view)
    eye = np.array([math.sin(a) * math.cos(b), -math.sin(b), -math.cos(a) * math.cos(b)])
    right = np.array([math.cos(a), 0, math.sin(a)])
    return np.array([right, np.cross(eye, right), eye])


def cross(a, b):
    """np.cross is slow on single vectors."""
    return np.array([a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]])


def pixels(view, move, k, lo, hi, zoom=ZOOM):
    """The pixels whose middle shows the rectangle lo..hi of the plane `k` of a part, each with its depth and its point there."""
    (m, t), b = move, basis(view)
    none = np.zeros((0, 2), int), np.zeros(0), np.zeros((0, 3))
    steep = b[2] @ m[:, k]
    if abs(steep) < 1e-6:
        return none
    corners = np.array([lo, lo, hi, hi], float)
    a = 0 if k else 1
    corners[1, a], corners[2, a] = hi[a], lo[a]
    corners[:, k] = lo[k]
    flat = (corners @ m.T + t) @ b[:2].T * zoom
    first, last = np.floor(flat.min(0)).astype(int), np.ceil(flat.max(0)).astype(int)
    x, y = np.meshgrid(np.arange(first[0], last[0] + 1), np.arange(first[1], last[1] + 1))
    at = np.stack([x.ravel(), y.ravel()], 1)
    on = (at + 0.5) / zoom @ b[:2]
    depth = (lo[k] - (on - t) @ m[:, k]) / steep
    points = (on + depth[:, None] * b[2] - t) @ m
    inside = np.ones(len(at), bool)
    for a in range(3):
        if a != k:
            inside &= (points[:, a] >= lo[a]) & (points[:, a] < hi[a])
    return at[inside], depth[inside], points[inside]


class Look:
    """A mob at rest in one of its skins."""

    def __init__(self, skins, images, hidden, plain):
        # Without the clothes of a trade.
        self.plain = plain
        self.sides, self.where, self.pictures, self.near = [], {}, {}, {}
        for skin, image in zip(skins, images):
            shut = []
            for name, part, move in walk('root', skin.shape.root):
                self.where[skin.layer, name] = move
                if name in hidden or any(part is p for p in shut):
                    shut += part['children'].values()
                    continue
                self.add(skin.layer, name, part, move, image)
            outer = skin.models.outer(skin.layer)
            for name, part, move in walk('root', outer[0]) if outer else ():
                self.add(skin.layer, name, part, move, outer[1])

    def add(self, layer, name, part, move, image):
        for box, faces in raw_boxes(part):
            for k in range(3):
                for sign in (-1, 1):
                    seen = texels(box, faces, k, sign, image)
                    if seen is not None and (seen[..., 3] > 25).any():
                        lo, hi = box[0].astype(float), box[1].astype(float)
                        (hi if sign < 0 else lo)[k] = box[0 if sign < 0 else 1][k]
                        self.sides.append((layer, name, k, sign, lo, hi, seen[..., 3] > 25, move))

    @staticmethod
    def painted(mask, k, lo, hi, points):
        a, b = [i for i in range(3) if i != k]
        x, y = (np.clip((points[:, i] - lo[i]) / (hi[i] - lo[i]) * n, 0, n - 1).astype(int) for i, n in ((a, mask.shape[1]), (b, mask.shape[0])))
        return mask[y, x]

    def picture(self, view, zoom=ZOOM):
        """(the depth of what shows at each pixel, the pixel of its corner)."""
        if (view, zoom) not in self.pictures:
            drawn = []
            for *_, k, _, lo, hi, mask, move in self.sides:
                at, depth, points = pixels(view, move, k, lo, hi, zoom)
                on = self.painted(mask, k, lo, hi, points)
                drawn.append((at[on], depth[on]))
            all_at = np.concatenate([a for a, _ in drawn])
            corner = all_at.min(0) - 24
            out = np.full(all_at.max(0) - corner + 25, -np.inf)
            for at, depth in drawn:
                np.maximum.at(out, tuple((at - corner).T), depth)
            self.pictures[view, zoom] = out, corner
        return self.pictures[view, zoom]

    def ink(self, view, move, quads, alpha, zoom=ZOOM, over=()):
        """The pixels of the ink of a mark on the sides that face the eye, and which of them show, also before the quads `over`."""
        out, corner = self.picture(view, zoom)
        if over:
            out = out.copy()
            for points, _ in over:
                p = np.array(points, float)
                at, depth, _ = pixels(view, move, int(np.ptp(p, 0).argmin()), p.min(0), p.max(0), zoom)
                on = ((at - corner >= 0) & (at - corner < out.shape)).all(1)
                np.maximum.at(out, tuple((at - corner)[on].T), depth[on])
        found, eye = [], basis(view)[2]
        for points, uv in quads:
            p, uv = np.array(points, float), np.array(uv, float)
            normal = cross(p[0] - p[1], p[2] - p[1])
            k = int(np.abs(normal).argmax())
            if (move[0] @ normal) @ eye * -1 <= 1e-6:
                continue
            at, depth, on = pixels(view, move, k, p.min(0), p.max(0), zoom)
            a, b = ((on - p[1]) @ (p[i] - p[1]) / ((p[i] - p[1]) @ (p[i] - p[1])) for i in (0, 2))
            u, v = (uv[1][i] + a * (uv[0][i] - uv[1][i]) + b * (uv[2][i] - uv[1][i]) for i in (0, 1))
            x, y = (np.clip(c * n, 0, n - 1).astype(int) for c, n in ((u, alpha.shape[1]), (v, alpha.shape[0])))
            inked = alpha[y, x] > 0
            found.append((at[inked], depth[inked]))
        if not found:
            return np.zeros((0, 2), int), np.zeros(0, bool)
        at, depth = (np.concatenate(f) for f in zip(*found))
        cell = at - corner
        inside = ((cell >= 0) & (cell < out.shape)).all(1)
        behind = np.full(len(at), -np.inf)
        behind[inside] = out[tuple(cell[inside].T)]
        return at, depth > behind - 1e-4

    def shows(self, move, quads, alpha, over=()):
        """The largest share of its ink a mark shows from any side."""
        p = quads[0][0]
        normal = cross(np.subtract(p[0], p[1]), np.subtract(p[2], p[1]))
        way = -move[0] @ (normal / np.linalg.norm(normal))
        most = 0.0
        for view in sorted(VIEWS, key=lambda v: -(basis(v)[2] @ way)):
            at, seen = self.ink(view, move, quads, alpha, over=over)
            if len(at):
                most = max(most, seen.mean())
            if most >= 0.5:
                break
        return most

    def sticks_out(self, move, quads, alpha, lift):
        """How many pixels of a mark lie beside the mob, looked at from its sides, but for the `lift` of a second layer."""
        most, reach = 0, math.ceil((BESIDE + lift) * FINE)
        for view in ASIDE:
            at, seen = self.ink(view, move, quads, alpha, FINE)
            out, corner = self.picture(view, FINE)
            if (view, reach) not in self.near:
                solid = np.isfinite(out)
                for axis in (0, 1):
                    solid = np.logical_or.reduce([np.roll(solid, i, axis) for i in range(-reach, reach + 1)])
                self.near[view, reach] = solid
            cell = at[seen] - corner
            inside = ((cell >= 0) & (cell < out.shape)).all(1)
            most = max(most, int((~inside).sum()) + int((~self.near[view, reach][tuple(cell[inside].T)]).sum()))
        return most

    def under(self, layer, name, points, inward, reach):
        """For points of a part's space the model parts painted right under each, at most `reach` on `inward`."""
        turn, at = self.where[layer, name]
        p, way = points @ turn.T + at, turn @ inward
        found = [set() for _ in p]
        for _, part, k, _, lo, hi, mask, (m, t) in self.sides:
            q, w = (p - t) @ m, way @ m
            if abs(w[k]) < 0.9:
                continue
            far = (lo[k] - q[:, k]) / w[k]
            on = q + far[:, None] * w
            hit = (far > -1e-4) & (far < reach) & np.logical_and.reduce([(on[:, a] >= lo[a]) & (on[:, a] < hi[a]) for a in range(3) if a != k])
            hit &= self.painted(mask, k, lo, hi, on)
            for i in np.nonzero(hit)[0]:
                found[i].add(part)
        return found
