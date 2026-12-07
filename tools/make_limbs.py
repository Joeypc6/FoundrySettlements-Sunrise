"""BN2: the overlay atlases drawn on colonists for missing limbs, eyes and bionics (spec BN2-model).

Run `python tools/make_limbs.py` to write, all procedural (exact pixels, no AI art, nothing copied):
  assets/foundry_settlements/textures/entity/citizen/limbs.png        Gore OFF: bandaged stumps, eyepatch (no red anywhere)
  assets/foundry_settlements/textures/entity/citizen/limbs_gore.png   Gore ON : raw stumps, empty sockets (same layout)
  assets/foundry_settlements/textures/entity/citizen/limbs_glow.png   only the glowing pixels (drawn unlit over either atlas)
  src/core/limb_parts.json                                            the part table the game reads (ids, boxes, uv)

Layout: every part is one or two boxes (`size` w,h,d in texels) with the vanilla cuboid UV layout at `uv`:
  top (u+d, v, w, d)  bottom (u+d+w, v, w, d)  west (u, v+d, d, h)  front (u+d, v+d, w, h)  east (u+d+w, v+d, d, h)
  back (u+d+w+d, v+d, w, h)        `front` is the -z face (what the viewer sees); left parts reuse the right part's uv mirrored.
`python tools/make_limbs.py --check` validates the table and the palette without writing.
"""
import json
import os
import sys
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TEX = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "entity", "citizen")
TABLE = os.path.join(ROOT, "src", "core", "limb_parts.json")
W = H = 64

# ---------------------------------------------------------------------------------------------- palette
CREAM, CREAM_D = (232, 222, 196), (190, 176, 140)
LEATHER, LEATHER_D = (122, 82, 48), (86, 58, 34)
DARK, DARK_STRAP = (46, 42, 40), (66, 60, 56)
WOOD, WOOD_D = (139, 107, 58), (112, 84, 44)
IRON, IRON_D, RIVET = (142, 144, 150), (104, 106, 114), (52, 54, 62)
STEEL, STEEL_D = (185, 190, 200), (58, 61, 69)
GRAPHITE, GRAPHITE_D, GOLD = (74, 79, 90), (48, 52, 60), (217, 164, 65)
CYAN, CYAN_SOCKET = (79, 227, 255), (24, 58, 70)
# relic: a white-gold shell, fine gold lines, a white-gold glow; the eye glows pale violet-white
ARCHO, ARCHO_D, ARCHO_LINE = (243, 232, 184), (196, 178, 120), (224, 176, 64)
ARCHO_GLOW, VIOLET, VIOLET_SOCKET = (255, 243, 196), (230, 217, 255), (86, 72, 112)
# gore ON only
FLESH, RIM, BONE, DRIED = (180, 68, 60), (110, 20, 20), (232, 224, 204), (74, 12, 12)
SOCKET, SOCKET_RIM, TOOTH = (90, 16, 16), (140, 40, 40), (236, 232, 220)
TIERS = {"simple": (IRON, IRON_D), "bionic": (STEEL, STEEL_D), "advanced": (GRAPHITE, GRAPHITE_D), "relic": (ARCHO, ARCHO_D)}

# ---------------------------------------------------------------------------------------------- the parts
# Each group is one picture (uv) used by the right part and, mirrored, by the left part.
# box = (origin, size, grow); `x_l` is the left side's origin x where it differs; sides: parent names per side.
GROUPS = []


def group(name, parent, origin, size, grow=0.0, on=None, left_x=None, sides=("r", "l"), parents=None, with_=None, parent_single=None):
    GROUPS.append(dict(name=name, parent=parent, origin=origin, size=size, grow=grow, on=on, left_x=left_x, sides=sides, parents=parents, with_=with_, parent_single=parent_single))


ARM, LEG = ("right_arm", "left_arm"), ("right_leg", "left_leg")
# arms: the right arm box starts at local x -3, the left at -1
group("shoulder_cap", ARM, [0, -2, -2], [1, 4, 4], 0.1, on="stump_raw_arm", left_x=-1)
group("wrist_cap", ARM, [-3, 7, -2], [4, 1, 4], 0.05, on="stump_raw_wrist", left_x=-1)
group("wooden_hand", ARM, [-3, 7, -2], [4, 3, 4], 0.05, left_x=-1)
for t in TIERS:
    group(f"plate_arm_{t}", ARM, [-3, -2, -2], [4, 12, 4], 0.02, left_x=-1)
group("hip_cap", LEG, [-2, 0, -2], [4, 1, 4], 0.05, on="stump_raw_leg")
group("ankle_cap", LEG, [-2, 10, -2], [4, 1, 4], 0.05, on="stump_raw_ankle")
group("peg", LEG, [-1, 6, -1], [2, 6, 2], 0.0)
group("peg_cuff", LEG, [-2, 5, -2], [4, 1, 4], 0.05, with_="peg")
for t in TIERS:
    group(f"plate_leg_{t}", LEG, [-2, 0, -2], [4, 12, 4], 0.02)
# head: x is the person's side (right = -x)
HEAD = ("head", "head")
group("eyepatch", HEAD, [-3.5, -4.5, -4], [3, 3, 1], 0.25, on="socket_raw", left_x=0.5)
group("eye_bionic", HEAD, [-3, -4, -4], [2, 2, 1], 0.15, left_x=1)
group("eye_advanced", HEAD, [-3, -4, -4], [2, 2, 1], 0.15, left_x=1)
group("eye_relic", HEAD, [-3, -4, -4], [2, 2, 1], 0.15, left_x=1)
group("ear_patch", HEAD, [-4, -5, -1], [1, 3, 2], 0.15, on="ear_raw", left_x=3)
group("ear_simple", HEAD, [-4, -4, 0], [1, 3, 1], 0.15, left_x=3)
group("ear_bionic", HEAD, [-4, -4, 0], [1, 3, 1], 0.15, left_x=3)
group("strap", "head", [-4, -5, -4], [8, 1, 8], 0.25, sides=("",))
group("jaw_bandage", "head", [-4, -3, -4], [8, 3, 1], 0.25, on="jaw_raw", sides=("",))
group("nose_patch", "head", [-1, -3, -4], [2, 2, 1], 0.3, on="nose_raw", sides=("",))
# torso cues of bionic organs (hidden under chest garments and armour)
group("chest_port", "body", [1, 2, -2], [3, 3, 1], 0.02, sides=("",))
group("belly_port", "body", [-2, 7, -2], [4, 2, 1], 0.02, sides=("",))
group("spine_strip", "body", [-1, 1, 1], [2, 10, 1], 0.02, sides=("",))


def faces(uv, size):
    """The six face rectangles (x, y, w, h) of a box at `uv`."""
    u, v = uv
    w, h, d = size
    return {"top": (u + d, v, w, d), "bottom": (u + d + w, v, w, d), "west": (u, v + d, d, h), "front": (u + d, v + d, w, h),
            "east": (u + d + w, v + d, d, h), "back": (u + d + w + d, v + d, w, h)}


def footprint(size):
    w, h, d = size
    return 2 * (d + w), d + h


def pack():
    """Shelf-pack the groups into 64x64; returns {name: (u, v)}."""
    order = sorted(GROUPS, key=lambda g: (-footprint(g["size"])[1], -footprint(g["size"])[0], g["name"]))
    x = y = shelf = 0
    out = {}
    for g in order:
        fw, fh = footprint(g["size"])
        if x + fw > W:
            x, y, shelf = 0, y + shelf, 0
        if y + fh > H:
            raise SystemExit("the limb atlas is full")
        out[g["name"]] = (x, y)
        x += fw
        shelf = max(shelf, fh)
    return out


# ---------------------------------------------------------------------------------------------- painting
class Atlas:
    def __init__(self):
        self.img = Image.new("RGBA", (W, H), (0, 0, 0, 0))

    def rect(self, r, color):
        x, y, w, h = r
        for j in range(y, y + h):
            for i in range(x, x + w):
                self.img.putpixel((i, j), color + (255,))

    def px(self, face, dx, dy, color):
        x, y, w, h = face
        if 0 <= dx < w and 0 <= dy < h:
            self.img.putpixel((x + dx, y + dy), color + (255,))


def paint(atlas, glow, name, uv, size, gore):
    f = faces(uv, size)
    allf = list(f.values())
    big = [f["front"], f["back"], f["west"], f["east"]]

    def fill(c, which=allf):
        for r in which:
            atlas.rect(r, c)

    def line(c, row, which=big):  # a horizontal line `row` texels from the top of each large face
        for r in which:
            for i in range(r[2]):
                atlas.px(r, i, row, c)

    def vline(c, col, which=big):
        for r in which:
            for j in range(r[3]):
                atlas.px(r, col, j, c)

    if name in ("shoulder_cap", "wrist_cap", "hip_cap", "ankle_cap"):
        if gore:
            fill(FLESH)
            for r in allf:  # darker rim around every face
                for i in range(r[2]):
                    atlas.px(r, i, 0, RIM)
                    atlas.px(r, i, r[3] - 1, RIM)
                for j in range(r[3]):
                    atlas.px(r, 0, j, RIM)
                    atlas.px(r, r[2] - 1, j, RIM)
            for r in (f["front"], f["back"], f["west"], f["east"]):
                atlas.px(r, r[2] // 2, r[3] // 2, BONE)
            if name == "shoulder_cap":  # a dried streak down the torso side
                for r in (f["front"], f["back"]):
                    for j in range(1, 4):
                        atlas.px(r, 1, j, DRIED)
        else:
            fill(CREAM)
            line(CREAM_D, max(r[3] for r in big) // 2)
            vline(CREAM_D, 2)
    elif name == "wooden_hand":
        fill(WOOD)
        for k in (1, 2):
            line(WOOD_D, k, [f["front"], f["back"]])
        line(LEATHER, 0)
    elif name == "peg":
        fill(WOOD)
        vline(WOOD_D, 1)
    elif name == "peg_cuff":
        fill(LEATHER)
        line(LEATHER_D, 0)
    elif name.startswith(("plate_arm_", "plate_leg_")):
        tier = name.rsplit("_", 1)[1]
        base, dark = TIERS[tier]
        fill(base)
        vline(dark, 0, [f["front"], f["back"]])
        if tier == "simple":
            for row in (1, 9):  # leather straps at the joints
                line(LEATHER, row)
                line(LEATHER_D, row + 1)
            for r in (f["front"], f["back"]):
                atlas.px(r, 1, 4, RIVET)
                atlas.px(r, 2, 6, RIVET)
        elif tier == "relic":
            for row in (2, 9):
                line(ARCHO_LINE, row)
            for j in range(3, 9):  # the glow strip down the front
                atlas.px(f["front"], 1, j, ARCHO_GLOW)
                glow.px(f["front"], 1, j, ARCHO_GLOW)
        else:
            for row in (3, 8):
                line(dark, row)
            if tier == "advanced":
                for row in (2, 9):
                    line(GOLD, row, [f["front"], f["back"], f["west"], f["east"]])
        # the lights sit on the front face: dark socket in the lit atlas, the glow in the glow atlas
        lights = {"bionic": [(1, 10)], "advanced": [(1, 10), (2, 5)]}.get(tier, [])
        if name.startswith("plate_leg_"):
            lights = [(1, 4)] if tier == "bionic" else [(1, 4), (2, 8)] if tier == "advanced" else []
        for (dx, dy) in lights:
            atlas.px(f["front"], dx, dy, CYAN_SOCKET)
            glow.px(f["front"], dx, dy, CYAN)
    elif name == "eyepatch":
        if gore:
            fill(SOCKET)
            for r in (f["front"],):
                for i in range(r[2]):
                    atlas.px(r, i, 0, SOCKET_RIM)
                    atlas.px(r, i, r[3] - 1, SOCKET_RIM)
                for j in range(r[3]):
                    atlas.px(r, 0, j, SOCKET_RIM)
                    atlas.px(r, r[2] - 1, j, SOCKET_RIM)
        else:
            fill(DARK)
            atlas.px(f["front"], 1, 1, DARK_STRAP)
    elif name == "strap":
        if gore:
            return  # not drawn with gore ON
        fill(DARK_STRAP)
        for r in (f["top"], f["bottom"]):  # the box's top and bottom sit inside the head
            atlas.rect(r, DARK_STRAP)
    elif name in ("eye_bionic", "eye_advanced"):
        ring = STEEL if name == "eye_bionic" else GOLD
        fill(ring)
        atlas.px(f["front"], 0, 0, STEEL_D if name == "eye_bionic" else GRAPHITE_D)
        atlas.px(f["front"], 1, 1, STEEL_D if name == "eye_bionic" else GRAPHITE_D)
        atlas.px(f["front"], 0, 1, CYAN_SOCKET)
        glow.px(f["front"], 0, 1, CYAN)
        if name == "eye_advanced":
            atlas.px(f["front"], 1, 0, CYAN_SOCKET)
            glow.px(f["front"], 1, 0, CYAN)
    elif name == "eye_relic":
        fill(ARCHO_LINE)
        atlas.px(f["front"], 0, 0, ARCHO)
        atlas.px(f["front"], 1, 1, ARCHO)
        for (dx, dy) in ((0, 1), (1, 0)):
            atlas.px(f["front"], dx, dy, VIOLET_SOCKET)
            glow.px(f["front"], dx, dy, VIOLET)
    elif name == "ear_patch":
        if gore:
            fill((150, 40, 40))
            line((100, 20, 20), 1, [f["west"], f["east"], f["front"], f["back"]])
        else:
            fill(CREAM)
            line(CREAM_D, 1, big)
    elif name in ("ear_simple", "ear_bionic"):
        fill(IRON if name == "ear_simple" else STEEL)
        if name == "ear_bionic":
            for r in (f["west"], f["east"]):
                atlas.px(r, 0, 1, CYAN_SOCKET)
                glow.px(r, 0, 1, CYAN)
    elif name == "jaw_bandage":
        if gore:
            fill(RIM)
            atlas.rect((f["front"][0], f["front"][1] + 1, f["front"][2], 1), TOOTH)
            for i in range(0, f["front"][2], 2):
                atlas.px(f["front"], i, 0, DRIED)
        else:
            fill(CREAM)
            vline(CREAM_D, 2, [f["front"]])
            vline(CREAM_D, 5, [f["front"]])
    elif name == "nose_patch":
        if gore:
            fill(FLESH)
            atlas.px(f["front"], 0, 0, DRIED)
            atlas.px(f["front"], 1, 1, DRIED)
        else:
            fill(CREAM)
            atlas.px(f["front"], 0, 1, CREAM_D)
            atlas.px(f["front"], 1, 1, CREAM_D)
    elif name in ("chest_port", "belly_port", "spine_strip"):
        fill(STEEL)
        for r in (f["front"], f["back"]):
            for i in range(r[2]):
                atlas.px(r, i, 0, STEEL_D)
        cues = {"chest_port": [(1, 1)], "belly_port": [(2, 1)], "spine_strip": [(0, 2), (0, 5), (0, 8)]}[name]
        for (dx, dy) in cues:
            tgt = f["back"] if name == "spine_strip" else f["front"]
            atlas.px(tgt, dx, dy, CYAN_SOCKET)
            glow.px(tgt, dx, dy, CYAN)
    else:
        raise SystemExit(f"no art for {name}")


def table(uvs):
    rows = []
    for g in GROUPS:
        for side in g["sides"]:
            suffix = f"_{side}" if side else ""
            ox, oy, oz = g["origin"]
            if side == "l" and g["left_x"] is not None:
                ox = g["left_x"]
            parent = g["parent_single"] or (g["parent"] if isinstance(g["parent"], str) else g["parent"][0 if side == "r" else 1])
            rows.append({
                "id": g["name"] + suffix,
                "on": (g["on"] + suffix) if g["on"] else None,
                "parent": parent,
                "origin": [ox, oy, oz],
                "size": g["size"],
                "grow": g["grow"],
                "uv": list(uvs[g["name"]]),
                "mirror": side == "l",
                "with": (g["with_"] + suffix) if g["with_"] else None,
            })
    return rows


def main():
    uvs = pack()
    rows = table(uvs)
    clean, gore, glow = Atlas(), Atlas(), Atlas()
    for g in GROUPS:
        paint(clean, glow, g["name"], uvs[g["name"]], g["size"], False)
        paint(gore, Atlas(), g["name"], uvs[g["name"]], g["size"], True)
    problems = []
    for y in range(H):  # clean atlas: nothing may read as blood
        for x in range(W):
            r, g_, b, a = clean.img.getpixel((x, y))
            if a and r > 1.5 * g_ and r > 1.5 * b:
                problems.append(f"red-dominant pixel at {x},{y} in the clean atlas")
    for p in problems:
        print("PROBLEM:", p)
    if "--check" in sys.argv:
        sys.exit(1 if problems else 0)
    os.makedirs(TEX, exist_ok=True)
    clean.img.save(os.path.join(TEX, "limbs.png"))
    gore.img.save(os.path.join(TEX, "limbs_gore.png"))
    glow.img.save(os.path.join(TEX, "limbs_glow.png"))
    with open(TABLE, "w", newline="\n") as f:
        json.dump(rows, f, indent=1)
        f.write("\n")
    print("wrote", len(rows), "parts;", len(problems), "problems")
    if problems:
        sys.exit(1)


if __name__ == "__main__":
    main()
