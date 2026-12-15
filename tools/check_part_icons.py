"""Pixel checks for the 29 part/bionic icons in both modes (stdlib only: PNG decode via zlib). Run: python3 -I tools/check_part_icons.py
Gore ON = textures/item/<id>.png (hand-drawn by tools/make_part_icons.py); gore OFF = <id>_clean.png (the sealed cases, old rules); peg_leg and wooden_hand are shared.
Exit 0 = pass; prints one line per failure. Used by tests/part_icon_assets.rs."""
import os
import struct
import sys
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ITEMS = os.path.join(ROOT, "assets", "foundry_settlements", "textures", "item")
NATURAL = ["heart", "lung", "kidney", "liver", "stomach", "eye", "ear", "jaw", "arm", "hand", "leg", "foot", "finger", "toe", "nose"]
BIONICS = ["peg_leg", "wooden_hand", "simple_prosthetic_arm", "simple_prosthetic_leg", "cochlear_implant", "bionic_arm", "bionic_leg",
           "bionic_eye", "bionic_ear", "bionic_spine", "bionic_heart", "bionic_stomach", "advanced_bionic_arm", "advanced_bionic_leg",
           "advanced_bionic_eye", "relic_arm", "relic_leg", "relic_eye"]
IDS = ["part_" + k for k in NATURAL] + BIONICS
CASE = {"organ": ((184, 154, 104), (210, 184, 134)), "limb": ((122, 79, 46), (154, 106, 64)), "sense": ((127, 148, 128), (156, 176, 156)),
        "steel": ((138, 146, 155), (180, 188, 196)), "wood": ((168, 123, 74), (122, 86, 50)),
        "gold": ((232, 206, 120), (250, 240, 200))}


def family(i):
    if i in ("part_heart", "part_lung", "part_kidney", "part_liver", "part_stomach"):
        return "organ"
    if i in ("part_eye", "part_ear"):
        return "sense"
    if i.startswith("part_"):
        return "limb"
    if i.startswith("relic_"):
        return "gold"
    return "wood" if i in ("peg_leg", "wooden_hand") else "steel"


def read_png(path):
    with open(path, "rb") as file:
        data = file.read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
    pos, idat, ihdr = 8, b"", None
    ended = False
    while pos < len(data):
        assert pos + 12 <= len(data), "truncated PNG chunk"
        n, typ = struct.unpack(">I4s", data[pos:pos + 8])
        end = pos + 8 + n
        assert end + 4 <= len(data), "truncated PNG chunk data"
        body = data[pos + 8:end]
        expected_crc, = struct.unpack(">I", data[end:end + 4])
        assert zlib.crc32(typ + body) == expected_crc, "invalid PNG chunk CRC"
        if typ == b"IEND":
            assert n == 0 and end + 4 == len(data), "invalid PNG end"
            ended = True
            break
        if typ == b"IHDR":
            ihdr = struct.unpack(">IIBBBBB", body)
        elif typ == b"IDAT":
            idat += body
        pos += 12 + n
    assert ended and ihdr is not None and idat, "incomplete PNG"
    w, h, depth, ctype, _c, _f, interlace = ihdr
    assert (w, h, depth, ctype, interlace) == (16, 16, 8, 6, 0), f"want 16x16 RGBA 8-bit, got {ihdr}"
    raw, stride, rows, prev = zlib.decompress(idat), w * 4, [], bytearray(w * 4)
    assert len(raw) == h * (stride + 1), "invalid PNG scanline length"
    for y in range(h):
        f, line = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        assert 0 <= f <= 4, "invalid PNG filter"
        for x in range(stride):
            a = line[x - 4] if x >= 4 else 0
            b, c = prev[x], (prev[x - 4] if x >= 4 else 0)
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(line)
        prev = line
    return [[tuple(r[x * 4:x * 4 + 4]) for x in range(w)] for r in rows]


SPLIT = [i for i in IDS if i not in ("peg_leg", "wooden_hand")]
FAMILIES = [{"part_arm", "simple_prosthetic_arm", "bionic_arm", "advanced_bionic_arm", "relic_arm"}, {"part_leg", "simple_prosthetic_leg", "bionic_leg", "advanced_bionic_leg", "relic_leg"},
            {"part_eye", "bionic_eye", "advanced_bionic_eye", "relic_eye"}, {"part_ear", "bionic_ear", "cochlear_implant"}, {"part_heart", "bionic_heart"},
            {"part_stomach", "bionic_stomach"}]


def load(path, i, bad, tag):
    if not os.path.exists(path):
        bad.append(f"{i}{tag}: missing")
        return None
    try:
        return read_png(path)
    except AssertionError as e:
        bad.append(f"{i}{tag}: {e}")
        return None


def common(i, img, bad, tag, maxcol):
    flat = [p for row in img for p in row]
    op = [p for p in flat if p[3] == 255]
    if any(p[3] not in (0, 255) for p in flat):
        bad.append(f"{i}{tag}: alpha not 0/255")
    if len(op) < 30:
        bad.append(f"{i}{tag}: only {len(op)} opaque pixels")
    if len({p[:3] for p in op}) > maxcol:
        bad.append(f"{i}{tag}: more than {maxcol} colours")
    for y in range(16):  # outline ring: an opaque pixel next to transparency (or the edge) is dark
        for x in range(16):
            if img[y][x][3] != 255:
                continue
            edge = any(not (0 <= x + dx < 16 and 0 <= y + dy < 16) or img[y + dy][x + dx][3] == 0 for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)))
            r, g, b, _ = img[y][x]
            if edge and 0.3 * r + 0.59 * g + 0.11 * b >= 70:
                bad.append(f"{i}{tag}: bright edge pixel at {x},{y}")
                return op
    return op


def lights(i, op, bad, tag):
    blue = sum(1 for r, g, b, _ in op if b > 200 and r < 120)
    gold = sum(1 for r, g, b, _ in op if r > 190 and g > 150 and b < 110)
    bionic = i.startswith("bionic_") or i.startswith("advanced_")
    if bionic and blue < 2:
        bad.append(f"{i}{tag}: needs >= 2 blue light pixels (has {blue})")
    if not bionic and blue:
        bad.append(f"{i}{tag}: must have no blue light")
    if i.startswith("advanced_") and gold < 1:
        bad.append(f"{i}{tag}: needs gold edge pixels")
    if i.startswith("relic_") and not tag:
        if gold < 2 or not any(b > 230 and r > 200 for r, g, b, _ in op):
            bad.append(f"{i}: needs gold and a violet-white glow")


def gore_red(p):
    return p[0] > 150 and p[1] < 70 and p[2] < 70


def main():
    bad = []
    on, masks = {}, {}
    for i in IDS:  # gore ON (and the two rods, which both modes share)
        img = load(os.path.join(ITEMS, i + ".png"), i, bad, "")
        if img is None:
            continue
        rod = i in ("peg_leg", "wooden_hand")
        op = common(i, img, bad, "", 14 if rod else 12)
        lights(i, op, bad, "")
        if rod and any(gore_red(p) for p in op):
            bad.append(f"{i}: gore-red pixel")
        if i.startswith(("bionic_", "advanced_", "simple_", "cochlear")) and any(gore_red(p) for p in op):
            bad.append(f"{i}: flesh-red pixel in a bionic")
        if i.startswith("part_") and sum(1 for p in op if p[0] > 130 and p[1] < 120 and p[2] < 120) < 3:
            bad.append(f"{i}: gore ON needs >= 3 cut/flesh red pixels")
        masks[i] = {(x, y) for y in range(16) for x in range(16) if img[y][x][3] == 255}
        on[i] = op
    names = list(masks)
    for a in range(len(names)):
        for b in range(a + 1, len(names)):
            x, y = names[a], names[b]
            if any(x in f and y in f for f in FAMILIES):
                continue
            iou = len(masks[x] & masks[y]) / len(masks[x] | masks[y])
            if iou >= 0.75:
                bad.append(f"{x} / {y}: silhouette IoU {iou:.2f} >= 0.75")
    if "part_heart" in on and "bionic_heart" in on:
        mh = [sum(p[k] for p in on["part_heart"]) / len(on["part_heart"]) for k in range(3)]
        mb = [sum(p[k] for p in on["bionic_heart"]) / len(on["bionic_heart"]) for k in range(3)]
        if sum((u - v) ** 2 for u, v in zip(mh, mb)) ** 0.5 <= 60:
            bad.append("part_heart vs bionic_heart: mean colour distance <= 60")
    for i in SPLIT:  # gore OFF: the sealed cases keep the old gate
        img = load(os.path.join(ITEMS, i + "_clean.png"), i, bad, "_clean")
        if img is None:
            continue
        op = common(i, img, bad, "_clean", 14)
        if img[8][8][3] != 255:
            bad.append(f"{i}_clean: (8,8) transparent")
        if any(gore_red(p) for p in op):
            bad.append(f"{i}_clean: gore-red pixel")
        light = [p for p in op if max(p[:3]) >= 60]
        fam = family(i)
        if light:
            mean = [sum(p[k] for p in light) / len(light) for k in range(3)]
            want = [(a + b) / 2 for a, b in zip(*CASE[fam])]
            if any(abs(m - w) > 45 for m, w in zip(mean, want)):
                bad.append(f"{i}_clean: mean colour {[round(m) for m in mean]} far from {fam} {[round(w) for w in want]}")
        lights(i, op, bad, "_clean")
    for b in bad:
        print(b)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
