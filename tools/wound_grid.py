"""Texel grids on the faces of a box and the seeded pick among places, as in src/engine/wound_face.rs and wound_render.rs."""
import math

import numpy as np

TILE = 16.0


class Grid:
    def __init__(self, lo, hi, axis, sign, down):
        across = 3 - axis - down[0]
        cyclic = 1 if (axis + 1) % 3 == down[0] else -1
        self.axis, self.sign, self.down, self.right = axis, sign, down, (across, sign * down[1] * cyclic)
        self.corner = np.zeros(3, np.float32 if np.asarray(lo).dtype == np.float32 else float)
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

    def across(self, other, rect):
        """A rectangle of a face with the same normal as this grid counts it."""
        x, y, w, h = rect
        a, b = (other.point(p, 0) - self.corner for p in ((x, y), (x + w, y + h)))
        spans = [sorted((float(a[k] * s), float(b[k] * s))) for k, s in (self.right, self.down)]
        return spans[0][0], spans[1][0], spans[0][1] - spans[0][0], spans[1][1] - spans[1][0]

    def above(self, other):
        """How far out this face lies over one with the same normal."""
        return float((self.corner[self.axis] - other.corner[self.axis]) * self.sign)

    def quad(self, x, y, w, h, uv, lift, flare):
        left = x - (lift if flare and x <= 1e-4 else 0)
        right = x + w + (lift if flare and x + w >= self.size[0] - 1e-4 else 0)
        u0, v0, u1, v1 = uv
        return [self.point(p, lift) for p in ((right, y), (left, y), (left, y + h), (right, y + h))], [(u1, v0), (u0, v0), (u0, v1), (u1, v1)]

    def decal(self, at, size, lift, within=None):
        """A sprite cut off at the edges of the face, or of the rectangle `within`."""
        x, y, w, h = within or (0, 0, *self.size)
        lo = [max(at[0], x), max(at[1], y)]
        hi = [min(at[0] + size[0], x + w), min(at[1] + size[1], y + h)]
        if hi[0] - lo[0] < 0.45 or hi[1] - lo[1] < 0.45:
            return []
        uv = [(p[i] - at[i]) / size[i] for p in (lo, hi) for i in (0, 1)]
        return [self.quad(lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1], uv, lift, False)]

    def strip(self, x, w, y, h, ends, edge, start, lift, within=None):
        """A tile over a strip of the face; only what lies in the rectangle `within`."""
        (top, bottom), (first, last) = ends, edge
        middle = h - top - bottom
        if w <= 0 or middle < 0:
            return []
        left, above, wide, high = within or (x, y, w, h)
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
                x0, x1 = max(x + at, left), min(x + at + step, left + wide)
                y0, y1 = max(row, above), min(row + height, above + high)
                if x1 - x0 > 1e-4 and y1 - y0 > 1e-4:
                    u0, v0 = u + x0 - x - at, v + y0 - row
                    out.append(self.quad(x0, y0, x1 - x0, y1 - y0, [u0 / TILE, v0 / TILE, (u0 + x1 - x0) / TILE, (v0 + y1 - y0) / TILE], lift, True))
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
