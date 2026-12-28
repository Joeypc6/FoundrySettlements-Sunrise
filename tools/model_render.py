"""A small software renderer for contact sheets: block models, held items and citizens, posed as the game poses them."""
import json
import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets/foundry_settlements"
SHADE = {"up": 1.0, "down": 0.5, "north": 0.8, "south": 0.8, "west": 0.6, "east": 0.6}
# The display transforms of the vanilla models that Foundry's item models name as their parent.
HANDHELD = {
    "third_person": ((0, -90, 55), (0, 4.0, 0.5), 0.85),
    "first_person": ((0, -90, 25), (1.13, 3.2, 1.13), 0.68),
    "bow": ((-80, 260, -40), (-1, -2, 2.5), 0.9),
    "mace_third_person": ((0, -90, 55), (0, 4.0, 1), 1),
    "mace_first_person": ((0, -90, 25), (0, 3, 0.8), 0.9),
    "spear_third_person": ((5, 270, -40), (0, 2, 2), (1.7, 1.7, 0.85)),
    "spear_first_person": ((-20, 90, -35), (3.13, 2, 0.13), (1.36, 1.36, 0.68)),
}


def load(kind, name):
    return json.loads((ASSETS / kind / f"{name}.json").read_text(encoding="utf-8"))


def texture(ref):
    return np.asarray(Image.open(ASSETS / "textures" / f"{ref.split(':', 1)[-1]}.png").convert("RGBA"), dtype=np.uint8)


def shift(x, y, z):
    m = np.eye(4)
    m[:3, 3] = (x, y, z)
    return m


def scale(x, y=None, z=None):
    return np.diag((x, x if y is None else y, x if z is None else z, 1.0))


def turn(axis, degrees):
    c, s = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
    m = np.eye(4)
    i, j = {"x": (1, 2), "y": (2, 0), "z": (0, 1)}[axis]
    m[i, i], m[i, j], m[j, i], m[j, j] = c, -s, s, c
    return m


def element_matrix(part):
    """A block model element's own turn about its origin."""
    if "rotation" not in part:
        return np.eye(4)
    x, y, z = part["rotation"]["origin"]
    return shift(x, y, z) @ turn(part["rotation"]["axis"], part["rotation"]["angle"]) @ shift(-x, -y, -z)


class Scene:
    def __init__(self):
        self.quads = []

    def quad(self, matrix, corners, uvs, image, light):
        points = np.c_[np.array(corners, float), np.ones(4)] @ matrix.T
        self.quads.append((points[:, :3], np.array(uvs, float), image, light))

    def box(self, matrix, low, high, faces, turned=False):
        """`faces`: side -> (texture, four texel corners from the upper left, clockwise)."""
        (x0, y0, z0), (x1, y1, z1) = low, high
        corners = {
            "up": ((x0, y1, z0), (x1, y1, z0), (x1, y1, z1), (x0, y1, z1)),
            "down": ((x0, y0, z1), (x1, y0, z1), (x1, y0, z0), (x0, y0, z0)),
            "north": ((x1, y1, z0), (x0, y1, z0), (x0, y0, z0), (x1, y0, z0)),
            "south": ((x0, y1, z1), (x1, y1, z1), (x1, y0, z1), (x0, y0, z1)),
            "west": ((x0, y1, z0), (x0, y1, z1), (x0, y0, z1), (x0, y0, z0)),
            "east": ((x1, y1, z1), (x1, y1, z0), (x1, y0, z0), (x1, y0, z1)),
        }
        for side, (image, uvs) in faces.items():
            self.quad(matrix, corners[side], uvs, image, 0.9 if turned else SHADE[side])

    def block(self, model, matrix=None):
        """A block model's elements in block space (0..16), with the game's own default texture corners."""
        base = np.eye(4) if matrix is None else matrix
        images = {}
        for key in model["textures"]:
            ref = model["textures"][key]
            while ref.startswith("#"):
                ref = model["textures"][ref[1:]]
            images[key] = texture(ref)
        for part in model["elements"]:
            (x0, y0, z0), (x1, y1, z1) = part["from"], part["to"]
            default = {
                "up": (x0, z0, x1, z1), "down": (x0, 16 - z1, x1, 16 - z0),
                "north": (16 - x1, 16 - y1, 16 - x0, 16 - y0), "south": (x0, 16 - y1, x1, 16 - y0),
                "west": (z0, 16 - y1, z1, 16 - y0), "east": (16 - z1, 16 - y1, 16 - z0, 16 - y0),
            }
            faces = {}
            for side, face in part["faces"].items():
                u0, v0, u1, v1 = face.get("uv", default[side])
                assert all(-1e-6 <= v <= 16 + 1e-6 for v in (u0, v0, u1, v1)), f"{side} of {part['from']} reads outside its texture"
                corners = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
                steps = face.get("rotation", 0) // 90
                corners = [corners[(i - steps) % 4] for i in range(4)]
                image = images[face["texture"][1:]]
                faces[side] = (image, [(u * image.shape[1] / 16, v * image.shape[0] / 16) for u, v in corners])
            self.box(base @ element_matrix(part), part["from"], part["to"], faces, turned="rotation" in part)

    def item(self, image, matrix):
        """A flat sprite of any size, one sixteenth thick, in the model's 0..16 space."""
        solid = image[..., 3] > 0
        side = len(image)
        last, matrix = side - 1, matrix @ scale(16 / side, 16 / side, 1)
        for y, x in zip(*np.nonzero(solid)):
            flat = [(x + 0.5, y + 0.5)] * 4
            open_to = {
                "up": y == 0 or not solid[y - 1, x], "down": y == last or not solid[y + 1, x],
                "west": x == 0 or not solid[y, x - 1], "east": x == last or not solid[y, x + 1], "north": True, "south": True,
            }
            self.box(matrix, (x, last - y, 7.5), (x + 1, side - y, 8.5), {face: (image, flat) for face, shown in open_to.items() if shown})

    def citizen(self, model, image, poses, held=None, grip="third_person"):
        """A citizen from `citizen_models.json`; `poses` turns parts about x (degrees), `held` is its right hand's sprite, in the `grip` pose."""
        root = scale(1, -1, -1)
        matrices = []
        height, width = image.shape[:2]
        for part in model["parts"]:
            x, y, z, rx, ry, rz = part["pose"]
            parent = root if part["parent"] < 0 else matrices[part["parent"]]
            matrix = parent @ shift(x, y, z) @ turn("z", math.degrees(rz)) @ turn("y", math.degrees(ry)) @ turn("x", math.degrees(rx) + poses.get(part["name"], 0))
            matrices.append(matrix)
            for cube in part["cubes"]:
                u, v = cube["uv"]
                w, h, d = cube["size"]
                low = [o - g for o, g in zip(cube["origin"], cube["grow"])]
                high = [o + s + g for o, s, g in zip(cube["origin"], cube["size"], cube["grow"])]
                # Model space has y down, so the box's low y is its top.
                rects = {
                    "down": (u + d, v, w, d), "up": (u + d + w, v, w, d), "north": (u + d, v + d, w, h),
                    "south": (u + 2 * d + w, v + d, w, h), "west": (u, v + d, d, h), "east": (u + d + w, v + d, d, h),
                }
                self.cube(matrix, low, high, rects, image, cube["mirror"], width, height)
            if held is not None and part["name"] == "right_arm":
                hand = matrix @ turn("x", -90) @ turn("y", 180) @ shift(1, 2, -10)
                self.item(held, hand @ display(grip))

    def cube(self, matrix, low, high, rects, image, mirror, width, height):
        (x0, y0, z0), (x1, y1, z1) = low, high
        corners = {
            "down": ((x0, y0, z1), (x1, y0, z1), (x1, y0, z0), (x0, y0, z0)), "up": ((x0, y1, z1), (x1, y1, z1), (x1, y1, z0), (x0, y1, z0)),
            "north": ((x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0)), "south": ((x1, y0, z1), (x0, y0, z1), (x0, y1, z1), (x1, y1, z1)),
            "west": ((x0, y0, z1), (x0, y0, z0), (x0, y1, z0), (x0, y1, z1)), "east": ((x1, y0, z0), (x1, y0, z1), (x1, y1, z1), (x1, y1, z0)),
        }
        light = {"down": 1.0, "up": 0.5, "north": 0.95, "south": 0.8, "west": 0.75, "east": 0.75}
        for side, (u, v, w, h) in rects.items():
            if w <= 0 or h <= 0:
                continue
            left, right = (u + w, u) if mirror else (u, u + w)
            self.quad(matrix, corners[side], ((left, v), (right, v), (right, v + h), (left, v + h)), image, light[side])

    def render(self, size, view, zoom, centre=(0.5, 0.5), fov=None, background=(0, 0, 0, 0)):
        """Draws the scene: orthographic at `zoom` pixels a unit, or in perspective with a vertical `fov`."""
        width, height = size
        colour = np.zeros((height, width, 4), np.uint8)
        colour[:] = background
        depth = np.full((height, width), -np.inf)
        focal = height / 2 / math.tan(math.radians(fov) / 2) if fov else None
        for points, uvs, image, light in self.quads:
            p = np.c_[points, np.ones(4)] @ view.T
            if focal:
                if (p[:, 2] > -0.05).any():
                    continue
                factor = focal / -p[:, 2]
                near = 1 / -p[:, 2]
            else:
                factor, near = np.full(4, zoom), np.ones(4)
            sx, sy = width * centre[0] + p[:, 0] * factor, height * centre[1] - p[:, 1] * factor
            for tri in ((0, 1, 2), (0, 2, 3)):
                self.triangle(colour, depth, sx[list(tri)], sy[list(tri)], near[list(tri)] if focal else p[list(tri), 2], uvs[list(tri)], near[list(tri)], image, light)
        return Image.fromarray(colour, "RGBA")

    @staticmethod
    def triangle(colour, depth, sx, sy, z, uv, near, image, light):
        height, width = depth.shape
        x0, x1 = max(0, math.floor(sx.min())), min(width, math.ceil(sx.max()) + 1)
        y0, y1 = max(0, math.floor(sy.min())), min(height, math.ceil(sy.max()) + 1)
        area = (sx[1] - sx[0]) * (sy[2] - sy[0]) - (sx[2] - sx[0]) * (sy[1] - sy[0])
        if x0 >= x1 or y0 >= y1 or abs(area) < 1e-9:
            return
        gx, gy = np.meshgrid(np.arange(x0, x1) + 0.5, np.arange(y0, y1) + 0.5)
        b = ((gx - sx[0]) * (sy[2] - sy[0]) - (sx[2] - sx[0]) * (gy - sy[0])) / area
        c = ((sx[1] - sx[0]) * (gy - sy[0]) - (gx - sx[0]) * (sy[1] - sy[0])) / area
        a = 1 - b - c
        inside = (a >= -1e-6) & (b >= -1e-6) & (c >= -1e-6)
        zed = a * z[0] + b * z[1] + c * z[2]
        weight = a * near[0] + b * near[1] + c * near[2]
        weight = np.where(np.abs(weight) < 1e-9, 1, weight)
        u = (a * uv[0, 0] * near[0] + b * uv[1, 0] * near[1] + c * uv[2, 0] * near[2]) / weight
        v = (a * uv[0, 1] * near[0] + b * uv[1, 1] * near[1] + c * uv[2, 1] * near[2]) / weight
        texel = image[np.clip(np.floor(v + 1e-6), 0, image.shape[0] - 1).astype(int), np.clip(np.floor(u + 1e-6), 0, image.shape[1] - 1).astype(int)]
        hit = inside & (texel[..., 3] > 25) & (zed > depth[y0:y1, x0:x1] + 1e-7)
        shaded = np.clip(texel[..., :3] * light, 0, 255).astype(np.uint8)
        colour[y0:y1, x0:x1][hit] = np.dstack((shaded, np.full(hit.shape, 255, np.uint8)))[hit]
        depth[y0:y1, x0:x1][hit] = zed[hit]


def held_model(name):
    """The model an item's definition shows in the hand."""
    model = load("items", name)["model"]
    while "fallback" in model:
        model = model["fallback"]
    return model["model"].split("/", 1)[1]


def grip_of(name, view):
    """How the item model `name` sits in the right hand in `view` (`third_person`, `first_person`): its own display, else its vanilla parent's."""
    parent = f"foundry_settlements:item/{name}"
    while parent.startswith("foundry_settlements:item/"):
        model = load("models/item", parent.split("/", 1)[1])
        own = model.get("display", {}).get(f"{view.replace('_', '')}_righthand")
        if own:
            return tuple(own["rotation"]), tuple(own["translation"]), tuple(own["scale"])
        parent = model["parent"]
    return HANDHELD["bow" if parent.endswith("item/bow") and view == "third_person" else view]


def display(kind):
    """A display transform for a sprite in 0..16 space: one of `HANDHELD` by name, or the values themselves."""
    (rx, ry, rz), offset, size = HANDHELD[kind] if isinstance(kind, str) else kind
    return shift(*offset) @ turn("x", rx) @ turn("y", ry) @ turn("z", rz) @ scale(*np.atleast_1d(size)) @ shift(-8, -8, -8)


def orbit(yaw, pitch, target):
    """Looks at `target` from `yaw` degrees round it (0: from the south) and `pitch` degrees above."""
    return turn("x", pitch) @ turn("y", -yaw) @ shift(*(-v for v in target))


def block_view(name, size=(240, 240), yaw=205, pitch=30, zoom=9.0, target=(8, 5, 8), background=(0, 0, 0, 0)):
    scene = Scene()
    scene.block(load("models/block", name))
    return scene.render(size, orbit(yaw, pitch, target), zoom, background=background)


def first_person(sprite, size=(320, 180), background=(0, 0, 0, 0), grip="first_person"):
    """The sprite in the player's own right hand at rest."""
    scene = Scene()
    scene.item(sprite, shift(0.56, -0.52, -0.72) @ scale(1 / 16) @ display(grip))
    return scene.render(size, np.eye(4), 1, fov=70, background=background)
