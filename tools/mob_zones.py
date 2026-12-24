"""Which texels of a box are of a body part that has no box of its own: a neck the base of the skull, the head and the trunk
of a strider their ends of its one box, the head of a llama the top of its long neck. The `zones` of src/engine/mob_skins.rs."""
import math
from functools import lru_cache
from itertools import product

import numpy as np

from mob_models import extent, model_parts, raw_boxes, side_of, walk

# How far from the trunk the base of a skull reaches: a share of the skull's length, and no less and no more texels than this.
REACH, LEAST, MOST = 0.35, 2.0, 6.0
# A skull that goes on this many rows below its snout is a neck there.
NECK = 4
# The share of a skull behind its face that is still face, from how many of the sides its base is seen, and how much farther it may be.
FACE, SEEN, MORE = 0.25, (0.4, 0.2), (0, 0.5, 1)


def cells(grid):
    return [math.ceil(n - 1e-3) for n in grid.size]


def middles(grid, move):
    """The middles of the texels [row][column] of a face in the model's space."""
    n = cells(grid)
    points = np.array([[grid.point((x + 0.5, y + 0.5), 0) for x in range(n[0])] for y in range(n[1])], float)
    return points @ move[0].T + move[1]


def distance(points, boxes):
    """How far points of the model's space are from the nearest of some boxes, each with the move of its part."""
    out = np.full(points.shape[:-1], np.inf)
    for (lo, hi), (m, t) in boxes:
        q = (points - t) @ m
        out = np.minimum(out, np.linalg.norm(q - np.clip(q, lo, hi), axis=-1))
    return out


def largest(mask, weight):
    """The rectangle (x, y, w, h) with the most texels of at least two by two that are all in a mask, of equals the one with the least weight."""
    best, found = (0, 0.0), None
    total, load = (np.pad(m, ((1, 0), (1, 0))).cumsum(0).cumsum(1) for m in (mask.astype(int), np.where(mask, weight, 0.0)))
    inner = lambda t, x, y, w, h: t[y + h, x + w] - t[y, x + w] - t[y + h, x] + t[y, x]
    rows, columns = mask.shape
    for y, x in np.argwhere(mask):
        for h in range(1, rows - y + 1):
            for w in range(1, columns - x + 1):
                if inner(total, x, y, w, h) < w * h:
                    break
                score = w * h, -round(float(inner(load, x, y, w, h)), 3)
                if min(w, h) >= 2 and score > best:
                    best, found = score, (int(x), int(y), w, h)
    return found


def find_zones(body, parts):
    """Puts the zones of one look of a body in the skins of its boxes: {(part, box, axis, sign): rectangle}."""
    on = {part: next((parts[n] for n in model_parts(body.shape, part) if n in parts), None) for part in ('head', 'neck', 'torso')}
    head, neck, torso = on.values()
    same = lambda a, b: a is not None and b is not None and (a.part, a.nth) == (b.part, b.nth)
    if head is None:
        return
    if same(head, torso):
        # From the face to the tail: head, neck and trunk of the one box.
        for part, first, last in (('head', 0, 0.35), ('neck', 0.3, 0.65), ('torso', 0.5, 1)):
            for nth, normal, grid, _ in seen_faces(body, torso):
                zone = along(normal, grid, first, last)
                if zone:
                    torso.skin.zones[part, nth, grid.axis, grid.sign] = zone
        return
    snout, skull = parts.get('head:muzzle'), parts['head:face']
    if snout is not None and skull.box[1][1] - snout.box[1][1] >= NECK:
        chin = int(round(float(snout.box[1][1] - skull.box[0][1])))
        for nth, normal, grid, _ in seen_faces(body, skull):
            wide, high = cells(grid)
            if normal[1] < -0.7:
                head.skin.zones['head', nth, grid.axis, grid.sign] = 0, 0, wide, high
                continue
            head.skin.zones['head', nth, grid.axis, grid.sign] = 0, 0, wide, chin + 1
            if same(neck, skull):
                head.skin.zones['neck', nth, grid.axis, grid.sign] = 0, chin + 1, wide, high - chin - 1
        return
    if neck is not None and neck.part == head.part and torso is not None:
        base_of_skull(body, neck, torso)


def seen_faces(body, cube, usual=False):
    """(box, normal, grid, from how many of the sides each texel is seen) of the sides of a cube that show."""
    out = []
    for box in cube.boxes():
        for normal, grid in body.faces(cube, None, box):
            free = cube.skin.free.get((cube.part, box.nth, grid.axis, 1 if grid.sign > 0 else -1, grid.down))
            if normal[1] < 0.7 and free is not None and (free.any() or usual):
                out.append((box.nth, normal, grid, body.usually(cube, box, grid) if usual else free))
    return out


def along(normal, grid, first, last):
    """The rectangle of a side between two shares of the box from its face to its tail."""
    wide, high = cells(grid)
    if abs(normal[2]) > 0.5:
        return (0, 0, wide, high) if (first == 0 if normal[2] < 0 else last == 1) else None
    if grid.right[0] == 2:
        a, b = round(first * wide + 1e-3), round(last * wide + 1e-3)
        return (a if grid.right[1] > 0 else wide - b, 0, b - a, high)
    a, b = round(first * high + 1e-3), round(last * high + 1e-3)
    return 0, a if grid.down[1] > 0 else high - b, wide, b - a


def base_of_skull(body, skull, torso):
    """The largest places by the trunk on the sides and the back of a skull, as low and as open as there are on two of them."""
    skin = skull.skin
    where = {name: (part, move) for name, part, move in walk('root', skin.shape.root)}
    part, move = where[torso.part]
    trunk = [(box, move) for box, _ in raw_boxes(part)]
    turn, at = where[skull.part][1]
    corners = np.array([[skull.box[i][0], skull.box[j][1], skull.box[k][2]] for i in (0, 1) for j in (0, 1) for k in (0, 1)]) @ turn.T + at
    middle, brow = corners[:, 1].mean(), corners[:, 2].min() + FACE * np.ptp(corners[:, 2])
    painted_ears = next((n for n in model_parts(body.shape, 'left_ear') if n in body.parts), '') == 'head:side'

    @lru_cache(None)
    def sides(usual):
        out = []
        for nth, normal, grid, free in seen_faces(body, skull, usual):
            # Never on the face.
            if normal[2] < -0.5:
                continue
            free, points = free.copy(), middles(grid, (turn, at))
            for side, (x, y, w, h) in skin.ears if painted_ears else ():
                ear = side_of(skull, side)
                if nth == skin.ear_box and (ear.axis, ear.sign, ear.down) == (grid.axis, grid.sign, grid.down):
                    free[y:y + h, x:x + w] = 0
            free[points[..., 2] < brow] = 0
            out.append((nth, grid, free, distance(points, trunk), points[..., 1]))
        return out

    near = min(far.min() for *_, far, _ in sides(False) or sides(True))
    reach = near + min(max(REACH * float(extent(skull.box).max()), LEAST), MOST)
    # On two sides or more, of a villager under one of many hoods in the clothes most wear, else on the one there is.
    for low, least, usual, seen, more in product((True, False), (2, 1), (False, True), SEEN, MORE):
        zones = {}
        for nth, grid, free, far, y in sides(usual):
            found = largest((free > seen) & (far <= reach + more) & (y > middle if low else True), far)
            if found:
                zones['neck', nth, grid.axis, grid.sign] = found
        if len(zones) >= least:
            skin.zones.update(zones)
            body.base = low, least, usual, seen, more
            return
    raise AssertionError((skin.layer, 'no neck'))
