"""Pixel checks for the gore-switched blocks (stdlib only: PNG decode via zlib). Run: python3 -I tools/check_gore_blocks.py
Gore OFF (the sealed part cases and blood_clean) never has a blood-red pixel; gore ON (the raw parts and the blood
splatter) does read as flesh or blood. Exit 0 = pass; prints one line per failure. Used by core/tests/gore_tests.rs."""
import glob
import json
import os
import struct
import sys
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BLOCKS = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "block")
MODELS = os.path.join(ROOT, "assets", "foundry_settlements", "models", "block")


def pixels(path):
    """The (r, g, b, a) pixels of an 8-bit RGB or RGBA, non-interlaced PNG."""
    data = open(path, "rb").read()
    at, idat, head = 8, b"", None
    while at < len(data):
        size, tag = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + size]
        if tag == b"IHDR":
            head = struct.unpack(">IIBBBBB", body)
        elif tag == b"IDAT":
            idat += body
        at += 12 + size
    width, height, depth, colour, _, _, interlace = head
    if depth != 8 or colour not in (2, 6) or interlace:
        raise ValueError(f"{path}: unsupported PNG kind")
    bpp = 4 if colour == 6 else 3
    raw, stride, prev, out = zlib.decompress(idat), width * bpp, bytearray(width * bpp), []
    for y in range(height):
        kind, line = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b, c = prev[i], prev[i - bpp] if i >= bpp else 0
            p = a + b - c
            paeth = min((a, b, c), key=lambda v: abs(p - v))
            line[i] = (line[i] + (0, a, b, (a + b) // 2, paeth)[kind]) & 255
        prev = line
        out += [tuple(line[i:i + bpp]) + ((255,) if bpp == 3 else ()) for i in range(0, stride, bpp)]
    return out


def blood_red(p):
    return p[3] > 0 and p[0] > 150 and p[1] < 70 and p[2] < 70


def red_lean(p):
    """Blood or flesh to the eye: clearly more red than green and blue."""
    return p[3] > 0 and p[0] > p[1] + 25 and p[0] > p[2] + 25


def main():
    bad = []
    cases = glob.glob(os.path.join(BLOCKS, "placed_part_*_top.png")) + glob.glob(os.path.join(BLOCKS, "placed_part_*_side.png"))
    if len(cases) != 15 * 6 * 2:
        bad.append(f"expected 180 case textures, found {len(cases)}")
    for path in cases + [os.path.join(BLOCKS, "blood_clean.png")]:
        if any(blood_red(p) for p in pixels(path)):
            bad.append(f"{os.path.basename(path)}: blood-red pixel in a clean (gore OFF) texture")
    smudge = pixels(os.path.join(BLOCKS, "blood_clean.png"))
    if sum(red_lean(p) for p in smudge) > 0:
        bad.append("blood_clean.png: the smudge leans red")
    if sum(red_lean(p) for p in pixels(os.path.join(BLOCKS, "blood.png"))) < 20:
        bad.append("blood.png: the gore ON splatter must read as blood")
    raw = glob.glob(os.path.join(BLOCKS, "placed_part_*_raw_*.png"))
    raw = [p for p in raw if not p.endswith(("_top.png", "_side.png"))]
    if len(raw) != 15 * 6:
        bad.append(f"expected 90 raw textures, found {len(raw)}")
    for path in raw:
        if "_raw_fresh" in path and sum(red_lean(p) for p in pixels(path)) < 8:
            bad.append(f"{os.path.basename(path)}: a fresh raw part must read as flesh")
    # NEW-BLOOD2: every quad in every filth_blood_* model uses tintindex 0 and distinct micro-Y offsets.
    blood_models = sorted(glob.glob(os.path.join(MODELS, "filth_blood_*.json")))
    if len(blood_models) < 15:
        bad.append(f"expected at least 15 filth_blood_* models, found {len(blood_models)}")
    for path in blood_models:
        name = os.path.basename(path)
        data = json.load(open(path, encoding="utf-8"))
        if data.get("textures", {}).get("decal") != "foundry_settlements:block/filth_blood_1":
            bad.append(f"{name}: expected single shared decal texture filth_blood_1")
        elems = data.get("elements", [])
        if not elems:
            bad.append(f"{name}: no elements")
            continue
        ys = set()
        for idx, elem in enumerate(elems):
            y_top = elem["to"][1]
            if y_top in ys:
                bad.append(f"{name}: duplicate micro-Y offset {y_top} on element {idx}")
            ys.add(y_top)
            for fname, face in elem.get("faces", {}).items():
                if face.get("tintindex") != 0:
                    bad.append(f"{name}: element {idx} face {fname} missing tintindex 0")
    print("\n".join(bad))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
