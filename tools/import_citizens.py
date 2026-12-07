"""Copies MineColonies' citizen models and textures (GPL-3.0, ldtteam) into Foundry Settlements.

Each job's `Male<Job>Model.java` / `Female<Job>Model.java` `createMesh()` (Blockbench exports: addOrReplaceChild,
CubeListBuilder texOffs/addBox/mirror, PartPose offset/offsetAndRotation) becomes a list of parts in
`src/engine/citizen_models.json`, which `src/engine/citizens.rs` builds into a model on the client. The job
textures (128x64) are copied to `assets/foundry_settlements/textures/entity/citizen/`.

Usage: python tools/import_citizens.py [MINECOLONIES_SRC]
"""

import json
import os
import random
import re
import shutil
import sys

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("MINECOLONIES_SRC", "../minecolonies")
MODELS = os.path.join(SRC, "src/main/java/com/minecolonies/core/client/model")
TEXTURES = os.path.join(SRC, "src/main/resources/assets/minecolonies/textures/entity/citizen/default")

# Foundry's work (by Work::name) -> MineColonies model class stem and texture stem.
JOBS = {
    "none": ("Citizen", "citizen"),
    "build": ("Builder", "builder"),
    "farm": ("Farmer", "farmer"),
    "mine": ("Miner", "miner"),
    "haul": ("Courier", "courier"),
    "smith": ("Blacksmith", "blacksmith"),
    "cook": ("Cook", "cook"),
    "guard": ("Knight", "knight"),
    "doctor": ("Healer", "healer"),
    "lumber": ("Forester", "forester"),
    "research": ("Student", "student"),
    "ranch": ("CowHerder", "cowfarmer"),
    "operate": ("Mechanist", "mechanist"),
    # The colony sim's work types (WK1), on the nearest MineColonies trade.
    "firefight": ("ConcreteMixer", "concretemixer"),
    "hunt": ("Archer", "archer"),
    "clean": ("Composter", "composter"),
    "tailor": ("Dyer", "dyer"),
    "craft": ("Crafter", "crafter"),
    "art": ("Enchanter", "enchanter"),
    # H1: the fisherman.
    "fish": ("Fisher", "fisherman"),
}
SUFFIXES = ["a", "b", "d", "w"]


def split_top(s, sep=","):
    """Splits `s` at `sep` outside parentheses and strings."""
    out, depth, cur, quote = [], 0, [], False
    for ch in s:
        if ch == '"':
            quote = not quote
        if not quote:
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
            elif ch == sep and depth == 0:
                out.append("".join(cur).strip())
                cur = []
                continue
        cur.append(ch)
    if "".join(cur).strip():
        out.append("".join(cur).strip())
    return out


def num(s):
    s = s.strip().rstrip("Ff")
    return float(s)


def calls(chain):
    """`a.b(x).c(y)` -> [("b", "x"), ("c", "y")] after the head."""
    out, i = [], 0
    while True:
        m = re.compile(r"\s*\.\s*(\w+)\s*\(").match(chain, i)
        if not m:
            break
        depth, j = 1, m.end()
        while depth:
            depth += {"(": 1, ")": -1}.get(chain[j], 0)
            j += 1
        out.append((m.group(1), chain[m.end():j - 1]))
        i = j
    return out


def deformation(arg):
    arg = arg.strip()
    if arg in ("CubeDeformation.NONE", ""):
        return [0.0, 0.0, 0.0]
    m = re.fullmatch(r"new\s+CubeDeformation\((.*)\)", arg)
    vals = [num(v) for v in split_top(m.group(1))]
    return vals * 3 if len(vals) == 1 else vals


def cubes(expr):
    expr = expr.strip()
    assert expr.startswith("CubeListBuilder.create()"), expr[:60]
    out, tex, mirror = [], [0, 0], False
    for name, args in calls(expr[len("CubeListBuilder.create()"):]):
        a = split_top(args)
        if name == "texOffs":
            tex = [int(num(a[0])), int(num(a[1]))]
        elif name == "mirror":
            mirror = (a[0].strip() != "false") if a else True
        elif name == "addBox":
            if a and a[0].startswith('"'):
                a = a[1:]  # a named box
            box = {"uv": list(tex), "origin": [num(v) for v in a[0:3]], "size": [num(v) for v in a[3:6]], "grow": [0.0, 0.0, 0.0], "mirror": mirror}
            if len(a) > 6:
                if a[6].strip() in ("true", "false"):
                    box["mirror"] = a[6].strip() == "true"
                else:
                    box["grow"] = deformation(a[6])
            out.append(box)
        else:
            raise ValueError(f"cube call {name}")
    return out


def pose(expr):
    expr = expr.strip()
    if expr == "PartPose.ZERO":
        return [0.0] * 6
    m = re.fullmatch(r"PartPose\.(\w+)\((.*)\)", expr, re.S)
    vals = [num(v) for v in split_top(m.group(2))]
    if m.group(1) == "offset":
        return vals + [0.0, 0.0, 0.0]
    if m.group(1) == "rotation":
        return [0.0, 0.0, 0.0] + vals
    return vals


def model(path):
    text = open(path, encoding="utf-8").read()
    body = text[text.index("createMesh()"):]
    body = body[body.index("{") + 1:body.index("return LayerDefinition.create")]
    size = re.search(r"LayerDefinition\.create\(\s*\w+\s*,\s*(\d+)\s*,\s*(\d+)\s*\)", text)
    names = {"partdefinition": -1}  # variable -> part index (-1: root)
    parts = []
    for stmt in body.split(";"):
        stmt = " ".join(stmt.split())
        if "addOrReplaceChild" not in stmt:
            m = re.match(r"PartDefinition (\w+) = (\w+)((?:\.getChild\(\"\w+\"\))*)$", stmt)
            if m:
                names[m.group(1)] = resolve(parts, names, m.group(2), m.group(3))
            continue
        m = re.match(r"(?:PartDefinition (\w+) = )?(\w+)((?:\.getChild\(\"\w+\"\))*)\.addOrReplaceChild\((.*)\)$", stmt)
        if not m:
            raise ValueError(f"{path}: {stmt[:100]}")
        var, base, chain, args = m.groups()
        if base == "meshdefinition" and chain == "" and False:
            pass
        parent = resolve(parts, names, base, chain)
        a = split_top(args)
        name = a[0].strip('"')
        part = {"name": name, "parent": parent, "pose": pose(a[2]), "cubes": cubes(a[1])}
        # addOrReplaceChild replaces a part of that name under the same parent, keeping its children.
        same = next((i for i, p in enumerate(parts) if p["parent"] == parent and p["name"] == name), None)
        if same is None:
            parts.append(part)
            same = len(parts) - 1
        else:
            parts[same].update({"pose": part["pose"], "cubes": part["cubes"]})
        if var:
            names[var] = same
    return {"texture": [int(size.group(1)), int(size.group(2))], "parts": parts}


BASE_VARS = {"head": ["head"], "hat": ["hat"], "body": ["body"], "rightArm": ["right_arm"], "leftArm": ["left_arm"],
             "rightLeg": ["right_leg"], "leftLeg": ["left_leg"]}


def term(t, flags):
    """One `&&` term of a visibility expression -> [name, negated], or None when always true."""
    t = t.strip()
    neg = False
    while t.startswith("!"):
        neg, t = not neg, t[1:].strip()
    while t.startswith("(") and t.endswith(")"):
        t = t[1:-1].strip()
    if t in flags:
        return [[n, ng != neg] for n, ng in flags[t]] if not neg or len(flags[t]) == 1 else None
    if t in ("isWorking(entity)", "working"):
        return [["working", neg]]
    if t == "displayHat(entity)":
        return [["hat", neg]]
    if "Pose.SLEEPING" in t:
        return []
    m = re.fullmatch(r"entity\.hasItemInSlot\(EquipmentSlot\.(\w+)\)", t)
    if m:
        return [["wear_" + m.group(1).lower(), neg]]
    m = re.fullmatch(r"entity\.getRenderMetadata\(\)\.contains\(RENDER_META_(\w+)\)", t)
    if m:
        return [["meta_" + m.group(1).lower(), neg]]
    raise ValueError(f"visibility term {t}")


def rules(path):
    """MineColonies' `setupAnim` part visibility: [{"path": [part names], "when": [[flag, negated], ...]}]
    (all terms must hold). The flags: working, hat (no helmet, awake), wear_<slot>, meta_<x>."""
    text = open(path, encoding="utf-8").read()
    if "setupAnim" not in text:
        return []
    body = text[text.index("setupAnim"):]
    body = body[body.index("{") + 1:]
    vars_ = dict(BASE_VARS)
    flags = {}
    out = []
    for stmt in body.split(";"):
        stmt = " ".join(stmt.split())
        m = re.fullmatch(r"(?:final )?ModelPart (\w+) = (\w+)((?:\.getChild\(\"\w+\"\))*)", stmt)
        if m:
            vars_[m.group(1)] = vars_[m.group(2)] + re.findall(r'getChild\("(\w+)"\)', m.group(3))
            continue
        m = re.fullmatch(r"(?:final )?boolean (\w+) = (.*)", stmt)
        if m:
            flags[m.group(1)] = [x for t in m.group(2).split("&&") for x in (term(t, flags) or [])]
            continue
        m = re.fullmatch(r"(\w+)((?:\.getChild\(\"\w+\"\))*)\.visible = (.*)", stmt)
        if m:
            target = vars_[m.group(1)] + re.findall(r'getChild\("(\w+)"\)', m.group(2))
            if target == ["hat"]:
                continue
            expr = m.group(3)
            if expr in ("false", "true"):
                out.append({"path": target, "when": [] if expr == "true" else [["never", False]]})
                continue
            when = []
            for t in expr.split("&&"):
                got = term(t, flags)
                if got is None:
                    raise ValueError(f"{path}: {expr}")
                when += got
            out.append({"path": target, "when": when})
        if stmt.startswith("}") or "public " in stmt:
            break
    return out


def resolve(parts, names, base, chain):
    at = names[base] if base in names else -1
    for child in re.findall(r'getChild\("(\w+)"\)', chain or ""):
        found = next((i for i, p in enumerate(parts) if p["parent"] == at and p["name"] == child), None)
        if found is None:
            parts.append({"name": child, "parent": at, "pose": [0.0] * 6, "cubes": []})
            found = len(parts) - 1
        at = found
    return at


# Foundry's own professions, made in MineColonies' style on the closest citizen (GPL-3.0 derivative):
# the base model's parts and textures, its clothes recoloured, new parts painted into texture space
# no variant uses. Each new part: (name, parent part, pose [x y z xr yr zr], cubes [(origin, size,
# colour)], shown-when rule).
NEW_JOBS = {
    "research": {  # Researcher: on the Student. Burgundy scholar's robe.
        "clothes": (107, 36, 52),
        "parts": [
            ("ScholarCap", "head", [0, 0, 0, 0, 0, 0], [((-4.5, -9.6, -4.5), (9, 2, 9), (38, 30, 46)), ((-5.5, -10.6, -5.5), (11, 1, 11), (28, 22, 34))], [["hat", False]]),
            ("CapTassel", "head", [0, 0, 0, 0, 0, 0], [((-0.5, -11.0, -0.5), (1, 1, 1), (214, 170, 60)), ((4.6, -10.4, -0.5), (0.4, 3, 0.4), (214, 170, 60))], [["hat", False]]),
            ("Quill", "head", [4.1, -6.0, 0.5, -0.45, 0, 0], [((0, -4.0, -0.5), (0.3, 5, 1.4), (236, 232, 220))], []),
            ("SatchelStrap", "body", [0, 0, 0, 0, 0, 0.62], [((-0.5, -1.5, -2.45), (1, 15, 0.3), (92, 58, 34)), ((-0.5, -1.5, 2.15), (1, 15, 0.3), (92, 58, 34))], [["working", False]]),
            ("Satchel", "body", [0, 0, 0, 0, 0, 0], [((4.0, 8.5, -2.2), (1.8, 4, 4.4), (120, 76, 42)), ((4.4, 8.0, -2.4), (1.6, 1.4, 4.8), (98, 60, 34))], [["working", False]]),
        ],
    },
    "operate": {  # Machine Operator: on the Mechanist. Navy overalls.
        "clothes": (46, 74, 110),
        "parts": [
            ("WorkApron", "body", [0, 0, 0, 0, 0, 0], [((-3.5, 2.0, -2.55), (7, 10, 0.4), (88, 62, 44)), ((-1.0, 0.0, -2.5), (2, 2, 0.3), (88, 62, 44))], [["working", False]]),
            ("ToolBelt", "body", [0, 0, 0, 0, 0, 0], [((-4.4, 9.2, -2.4), (8.8, 1.4, 4.8), (58, 40, 30)), ((-1.0, 9.0, -2.65), (2, 1.8, 0.3), (196, 160, 70))], []),
            ("Wrench", "body", [0, 0, 0, 0, 0, 0], [((-5.0, 9.6, -0.5), (0.8, 4.2, 0.8), (150, 156, 164)), ((-5.2, 13.4, -1.0), (1.2, 1.2, 1.8), (120, 126, 134))], [["working", False]]),
        ],
    },
}


def box_uv(size):
    """The texture area a cube of `size` takes in box UV: 2(w+d) wide, d+h high (whole texels)."""
    import math
    w, h, d = (max(1, math.ceil(v)) for v in size)
    return 2 * (w + d), d + h, (w, h, d)


def used_mask(model, images, tw, th):
    """Texels any variant paints or any cube of the model maps."""
    used = [[False] * tw for _ in range(th)]
    for im in images:
        px = im.load()
        for y in range(th):
            for x in range(tw):
                if px[x, y][3] > 0:
                    used[y][x] = True
    for p in model["parts"]:
        for c in p["cubes"]:
            bw, bh, _ = box_uv(c["size"])
            for y in range(c["uv"][1], min(th, c["uv"][1] + bh)):
                for x in range(c["uv"][0], min(tw, c["uv"][0] + bw)):
                    used[y][x] = True
    return used


def allocate(used, w, h):
    tw, th = len(used[0]), len(used)
    for y in range(th - h + 1):
        for x in range(tw - w + 1):
            if all(not used[yy][xx] for yy in range(y, y + h) for xx in range(x, x + w)):
                for yy in range(y, y + h):
                    for xx in range(x, x + w):
                        used[yy][xx] = True
                return x, y
    raise ValueError(f"no free {w}x{h} texture area")


def paint_box(px, uv, dims, colour, rnd):
    """A cube's faces in `colour`, lit on top, shaded at the sides and edges, with a little grain."""
    u, v = uv
    w, h, d = dims
    faces = [((u + d, v), (w, d), 1.15), ((u + d + w, v), (w, d), 0.7), ((u, v + d), (d, h), 0.85),
             ((u + d, v + d), (w, h), 1.0), ((u + d + w, v + d), (d, h), 0.85), ((u + 2 * d + w, v + d), (w, h), 0.8)]
    for (fx, fy), (fw, fh), k in faces:
        for y in range(fy, fy + fh):
            for x in range(fx, fx + fw):
                edge = 0.85 if (fw > 2 and x in (fx, fx + fw - 1)) or (fh > 2 and y in (fy, fy + fh - 1)) else 1.0
                g = k * edge * rnd.uniform(0.93, 1.05)
                px[x, y] = tuple(max(0, min(255, int(c * g))) for c in colour) + (255,)


# Clothing layers of the humanoid skin (the second skin over body, arms and legs) and the base body.
CLOTHES = [(16, 32, 24, 16), (40, 32, 16, 16), (48, 48, 16, 16), (0, 32, 16, 16), (0, 48, 16, 16), (16, 16, 24, 16),
           (40, 16, 16, 16), (32, 48, 16, 16), (0, 16, 16, 16), (16, 48, 16, 16)]


def recolour(im, colour):
    """Clothes take `colour`, keeping their shading; skin (close to the face's) stays."""
    px = im.load()
    face = [px[x, y] for y in range(12, 16) for x in range(9, 15) if px[x, y][3] > 0]
    skin = tuple(sorted(c[i] for c in face)[len(face) // 2] for i in range(3)) if face else (200, 160, 130)
    for (x0, y0, w, h) in CLOTHES:
        for y in range(y0, y0 + h):
            for x in range(x0, x0 + w):
                r, g, b, a = px[x, y]
                if a == 0 or sum(abs(c - s) for c, s in zip((r, g, b), skin)) < 60:
                    continue
                lum = (0.3 * r + 0.59 * g + 0.11 * b) / 255
                if lum > 0.85:  # white collars and cuffs stay white
                    continue
                k = 0.45 + 1.1 * lum
                px[x, y] = tuple(max(0, min(255, int(c * k))) for c in colour) + (a,)


def make_new_jobs(out, textures, dst):
    for job, spec in NEW_JOBS.items():
        for sex in ("male", "female"):
            key = f"{job}_{sex}"
            model = out[key]
            tw, th = model["texture"]
            files = [os.path.join(dst, f"{key}{v}_{s}.png") for v in range(1, textures[key] + 1) for s in SUFFIXES]
            images = [Image.open(f).convert("RGBA") for f in files]
            # Their textures are full: the new parts get a second half below (UVs are in texels, so
            # the old parts keep theirs).
            th *= 2
            model["texture"] = [tw, th]
            grown = []
            for im in images:
                g = Image.new("RGBA", (tw, th), (0, 0, 0, 0))
                g.paste(im, (0, 0))
                grown.append(g)
            images = grown
            used = used_mask(model, images, tw, th)
            names = [p["name"] for p in model["parts"]]
            rnd_seed = hash(key) & 0xFFFF
            for name, parent, pose, cubes, when in spec["parts"]:
                cube_defs = []
                for origin, size, colour in cubes:
                    bw, bh, dims = box_uv(size)
                    uv = allocate(used, bw, bh)
                    cube_defs.append({"uv": list(uv), "origin": list(origin), "size": list(size), "grow": [0.0, 0.0, 0.0], "mirror": False})
                    for im in images:
                        paint_box(im.load(), uv, dims, colour, random.Random(rnd_seed + uv[0] * 131 + uv[1]))
                model["parts"].append({"name": name, "parent": names.index(parent), "pose": [float(v) for v in pose], "cubes": cube_defs})
                names.append(name)
                if when:
                    model["rules"].append({"path": [parent, name], "when": when})
            for im, f in zip(images, files):
                recolour(im, spec["clothes"])
                im.save(f)


def main():
    out, textures = {}, {}
    dst = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "entity", "citizen")
    shutil.rmtree(dst, ignore_errors=True)
    os.makedirs(dst)
    for job, (cls, tex) in JOBS.items():
        for sex in ("male", "female"):
            name = f"{sex.capitalize()}{cls}Model.java"
            out[f"{job}_{sex}"] = model(os.path.join(MODELS, name))
            out[f"{job}_{sex}"]["rules"] = rules(os.path.join(MODELS, name))
            n = 1
            while os.path.exists(os.path.join(TEXTURES, f"{tex}{sex}{n}_a.png")):
                n += 1
            textures[f"{job}_{sex}"] = n - 1
            for v in range(1, n):
                for s in SUFFIXES:
                    f = f"{tex}{sex}{v}_{s}.png"
                    shutil.copyfile(os.path.join(TEXTURES, f), os.path.join(dst, f"{job}_{sex}{v}_{s}.png"))
    make_new_jobs(out, textures, dst)
    data = {"source": "MineColonies (ldtteam, GPL-3.0) citizen models; research and operate are Foundry's own on them", "variants": textures, "suffixes": SUFFIXES, "models": out}
    with open(os.path.join(ROOT, "src", "engine", "citizen_models.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, separators=(",", ":"))
    print({k: len(v["parts"]) for k, v in out.items()}, sum(textures.values()) * 4, "textures")


if __name__ == "__main__":
    main()
