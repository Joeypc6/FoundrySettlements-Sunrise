"""Build the shaped models for battery buffers and industrial lamps."""
import json
import random
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
NS = "foundry_settlements"
OUT = ROOT / "assets" / NS / "models" / "block"


def box(lo, hi, **faces):
    mapped = {}
    for side, spec in faces.items():
        if isinstance(spec, tuple):
            tex, uv = spec
            mapped[side] = {"texture": f"#{tex}", "uv": uv}
        else:
            mapped[side] = {"texture": f"#{spec}"}
    return {"from": lo, "to": hi, "faces": mapped}


def steel_texture(seed, base):
    rng = random.Random(seed)
    image = Image.new("RGB", (16, 16))
    px = image.load()
    for y in range(16):
        for x in range(16):
            edge = x in (15,) or y in (15,)
            highlight = x == 0 or y == 0
            rivet = x in (3, 12) and y in (3, 12)
            factor = (0.76 if edge else 1.18 if highlight else 1.22 if rivet else 1.0) * rng.uniform(0.95, 1.05)
            px[x, y] = tuple(max(0, min(255, int(c * factor))) for c in base)
    return image


def wood_texture(seed):
    rng = random.Random(seed)
    image = Image.new("RGB", (16, 16))
    px = image.load()
    for y in range(16):
        seam = y in (0, 8, 15)
        for x in range(16):
            grain = 1 + 0.05 * (1 if (x + y // 8 * 5) % 5 < 2 else -1)
            factor = (0.70 if seam else grain) * rng.uniform(0.96, 1.04)
            px[x, y] = tuple(max(0, min(255, int(c * factor))) for c in (106, 78, 52))
    return image


def make_materials():
    out = ROOT / "assets" / NS / "textures" / "block"
    out.mkdir(parents=True, exist_ok=True)
    steel_texture(4740, (91, 96, 104)).save(out / "battery_buffer_steel.png")
    steel_texture(4741, (54, 58, 64)).save(out / "battery_buffer_dark.png")
    steel_texture(4750, (68, 72, 78)).save(out / "lamp_steel.png")
    wood_texture(4760).save(out / "hut_wood.png")
    steel_texture(4761, (188, 174, 144)).save(out / "hut_plaster.png")
    steel_texture(4762, (68, 72, 78)).save(out / "hut_iron.png")
    steel_texture(4763, (85, 62, 43)).save(out / "hut_roof.png")
    steel_texture(4764, (139, 106, 57)).save(out / "foundry_brass.png")
    for name, color in {"ulv": (146, 90, 44), "lv": (86, 125, 79), "mv": (71, 131, 143), "hv": (164, 132, 76)}.items():
        image = Image.new("RGB", (16, 16), (35, 38, 42))
        px = image.load()
        for y in range(3, 13):
            for x in range(3, 13):
                if x in (3, 12) or y in (3, 12):
                    px[x, y] = tuple(max(0, int(c * 0.72)) for c in color)
                elif 5 <= x <= 10 and 5 <= y <= 10:
                    px[x, y] = tuple(min(255, int(c * (0.78 if (x + y) % 3 == 0 else 1.0))) for c in color)
        image.save(out / f"battery_buffer_{name}_charge.png")
    glass_colors = {"white": (201, 190, 151), "red": (161, 67, 58), "black": (66, 68, 71), "blue": (72, 110, 144), "brown": (131, 90, 62), "cyan": (86, 148, 153), "gray": (119, 123, 126), "green": (90, 125, 78), "light_blue": (105, 145, 162), "light_gray": (165, 166, 158), "lime": (120, 150, 83), "magenta": (145, 88, 128), "orange": (167, 113, 62), "pink": (169, 119, 128), "purple": (114, 90, 145), "yellow": (177, 154, 75)}
    glass_colors.update({"warm": (184, 163, 112), "alarm_red": (158, 61, 54)})
    dark_colors = {"dark": (42, 45, 48), "alarm_dark": (91, 48, 45)}
    for name, color in {**glass_colors, **dark_colors}.items():
        lit = name not in dark_colors
        image = Image.new("RGB", (16, 16))
        px = image.load()
        for y in range(16):
            for x in range(16):
                edge = x in (0, 15) or y in (0, 15)
                shade = (0.78 if edge else (1.18 if lit and x == 3 and y == 3 else 1.0))
                shade *= 0.97 if (x + y) % 4 == 0 else 1.0
                px[x, y] = tuple(max(0, min(255, int(channel * shade))) for channel in color)
        image.save(out / f"lamp_glass_{name}.png")
    image = Image.new("RGB", (16, 16))
    px = image.load()
    for y in range(16):
        for x in range(16):
            edge = x in (0, 15) or y in (0, 15)
            shade = 0.66 if edge else (0.48 if (x + y) % 4 == 0 else 0.58)
            px[x, y] = tuple(int(channel * shade) for channel in glass_colors["gray"])
    image.save(out / "lamp_glass_gray_off.png")


def write(name, textures, elements):
    OUT.mkdir(parents=True, exist_ok=True)
    with open(OUT / f"{name}.json", "w", encoding="utf-8", newline="\n") as stream:
        stream.write(json.dumps({"parent": "minecraft:block/block", "textures": textures, "elements": elements}, indent=2) + "\n")


def buffers():
    steel = f"{NS}:block/battery_buffer_steel"
    dark = f"{NS}:block/battery_buffer_dark"
    brass = f"{NS}:block/foundry_brass"
    for tier in ("ulv", "lv", "mv", "hv"):
        for slots in (1, 4, 9, 16):
            accent = f"{NS}:block/battery_buffer_{tier}_charge"
            textures = {"particle": steel, "steel": steel, "dark": dark, "accent": accent, "brass": brass}
            elements = [
                box([3, 2, 4], [13, 14, 15], east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([2, 0, 2], [14, 2, 12], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([2, 14, 2], [14, 15, 15], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([0, 2, 4], [2, 14, 15], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([14, 2, 4], [16, 14, 15], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([0, 0, 1], [2, 16, 4], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([14, 0, 1], [16, 16, 4], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([3, 3, 2], [13, 13, 3], north="dark", east="dark", west="dark", south="dark", up="dark", down="dark"),
                box([2, 2, 1], [14, 3, 2], north="brass", east="brass", west="brass", up="steel", down="steel"),
                box([2, 13, 1], [14, 14, 2], north="brass", east="brass", west="brass", up="steel", down="steel"),
                box([2, 3, 1], [3, 13, 2], north="brass", east="brass", west="brass", up="steel", down="steel"),
                box([13, 3, 1], [14, 13, 2], north="brass", east="brass", west="brass", up="steel", down="steel"),
                box([2, 0, 12], [5, 2, 16], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([11, 0, 12], [14, 2, 16], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([6, 15, 11], [10, 16, 15], north="brass", east="brass", west="brass", south="brass", up="brass", down="brass"),
                box([6, 16, 11], [10, 17, 14], north="brass", east="brass", west="brass", south="brass", up="brass", down="brass"),
            ]
            grid = {1: 1, 4: 2, 9: 3, 16: 4}[slots]
            gap = {1: 0, 2: 1, 3: 1, 4: 1}[grid]
            cell = (10 - (grid - 1) * gap) / grid
            origin = 8 - (grid * cell + (grid - 1) * gap) / 2
            for row in range(grid):
                for col in range(grid):
                    x = origin + col * (cell + gap)
                    y = origin + row * (cell + gap)
                    elements.append(box([x, y, 0.5], [x + cell, y + cell, 1.5], north=("accent", [0, 0, 16, 16]), east="dark", west="dark", south="dark", up="steel"))
            # Side vents and a small tier marker are independent, reusable machine parts.
            for y in (5, 7, 9, 11):
                elements.append(box([2, y, 7], [3, y + 1, 12], east="dark", west="dark", north="steel", up="steel", down="steel"))
            write(f"battery_buffer_{tier}_{slots}", textures, elements)


def lamps():
    # Four slim corner rails frame a broad glass lantern body between thin iron plates.
    frame = f"{NS}:block/lamp_steel"
    brass = f"{NS}:block/foundry_brass"
    steel = {"north": "frame", "east": "frame", "south": "frame", "west": "frame", "up": "frame", "down": "frame"}
    glass_faces = {"north": "lens", "east": "lens", "south": "lens", "west": "lens", "up": "lens", "down": "lens"}
    def lantern_elements():
        parts = [box([1, 0, 1], [15, 1, 15], **steel),
                 box([3, 1, 3], [13, 2, 13], **steel),
                 box([3.05, 2.05, 3.05], [12.95, 12.95, 12.95], **glass_faces),
                 box([1, 13, 1], [15, 14, 15], **steel),
                 box([3, 14, 3], [13, 15, 13], **steel),
                 box([7, 15, 7], [9, 16, 9], **steel)]
        for x in (2, 12):
            for z in (2, 12):
                parts.append(box([x, 2, z], [x + 1, 13, z + 1], **steel))
        for x, z in ((2, 2), (12, 2), (2, 12), (12, 12)):
            parts.append(box([x, 1.05, z], [x + 2, 1.95, z + 2], **{"north": "brass", "east": "brass", "south": "brass", "west": "brass", "up": "brass", "down": "brass"}))
        return parts
    def alarm_elements():
        parts = [box([3, 0, 3], [13, 1, 13], **steel),
                 box([5, 1, 5], [11, 3, 11], **steel),
                 box([4, 3, 4], [12, 5, 12], **glass_faces),
                 box([3, 5, 3], [13, 7, 13], **glass_faces),
                 box([4, 7, 4], [12, 9, 12], **glass_faces),
                 box([5, 9, 5], [11, 11, 11], **glass_faces),
                 box([6, 11, 6], [10, 12, 10], **glass_faces),
                 box([7, 12, 7], [9, 13, 9], **steel)]
        return parts
    for state, glass in (("off", "dark"), ("on", "warm")):
        lens = f"{NS}:block/lamp_glass_{glass}"
        write(f"electric_light_{state}", {"particle": frame, "frame": frame, "lens": lens, "dark": f"{NS}:block/battery_buffer_dark", "brass": brass}, lantern_elements())
    for state, glass in (("off", "alarm_dark"), ("on", "alarm_red")):
        lens = f"{NS}:block/lamp_glass_{glass}"
        write(f"raid_alarm_light_{state}", {"particle": frame, "frame": frame, "lens": lens, "dark": f"{NS}:block/battery_buffer_dark", "brass": brass}, alarm_elements())
    write("colored_lamp_off", {"particle": frame, "frame": frame, "lens": f"{NS}:block/lamp_glass_gray_off", "dark": f"{NS}:block/battery_buffer_dark", "brass": brass}, lantern_elements())
    for color in ("black", "blue", "brown", "cyan", "gray", "green", "light_blue", "light_gray", "lime", "magenta", "orange", "pink", "purple", "red", "white", "yellow"):
        lens = f"{NS}:block/lamp_glass_{color}"
        write(f"colored_lamp_{color}", {"particle": frame, "frame": frame, "lens": lens, "dark": f"{NS}:block/battery_buffer_dark", "brass": brass}, lantern_elements())
    definitions = ROOT / "data" / NS / "sunrise" / "block"
    shapes = {
        "colored_lamp": [[1, 0, 1, 15, 16, 15]],
        "electric_light": [[1, 0, 1, 15, 16, 15]],
        "raid_alarm_light": [[3, 0, 3, 13, 1, 13], [5, 1, 5, 11, 3, 11], [4, 3, 4, 12, 5, 12], [3, 5, 3, 13, 7, 13], [4, 7, 4, 12, 9, 12], [5, 9, 5, 11, 11, 11], [6, 11, 6, 10, 12, 10], [7, 12, 7, 9, 13, 9]],
    }
    for name, boxes in shapes.items():
        path = definitions / f"{name}.json"
        data = json.loads(path.read_text(encoding="utf-8"))
        normalized = [[round(value / 16, 4) for value in bounds] for bounds in boxes]
        shape = {"default": normalized}
        data["shapes"] = shape
        data["collision_shapes"] = shape
        path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8", newline="\n")


def huts():
    tex = {"particle": f"{NS}:block/hut_wood", "wood": f"{NS}:block/hut_wood", "plaster": f"{NS}:block/hut_plaster", "iron": f"{NS}:block/hut_iron", "roof": f"{NS}:block/hut_roof", "brass": f"{NS}:block/foundry_brass"}
    for kind in ("barracks", "smith"):
        elements = [
            box([1, 0, 1], [15, 2, 15], up="wood", north="wood", east="wood", west="wood", south="wood", down="wood"),
            box([1, 1, 1], [3, 12, 3], north="wood", east="wood", west="wood", south="wood", up="wood", down="wood"),
            box([13, 1, 1], [15, 12, 3], north="wood", east="wood", west="wood", south="wood", up="wood", down="wood"),
            box([1, 1, 13], [3, 12, 15], north="wood", east="wood", west="wood", south="wood", up="wood", down="wood"),
            box([13, 1, 13], [15, 12, 15], north="wood", east="wood", west="wood", south="wood", up="wood", down="wood"),
            box([2, 10, 2], [14, 12, 14], north="wood", east="wood", west="wood", south="wood", up="wood", down="wood"),
            box([3, 2, 13], [13, 10, 14], north="plaster", east="plaster", west="plaster", south="plaster", up="plaster", down="plaster"),
            box([2, 2, 3], [3, 10, 13], east="plaster", west="plaster", north="plaster", south="plaster", up="plaster"),
            box([13, 2, 3], [14, 10, 13], east="plaster", west="plaster", north="plaster", south="plaster", up="plaster"),
            box([0, 11, 0], [16, 13, 16], north="wood", east="wood", west="wood", south="wood", up="roof", down="wood"),
        ]
        if kind == "barracks":
            elements.extend([
                box([2, 13, 0], [14, 14, 16], north="roof", east="roof", west="roof", south="roof", up="roof", down="roof"),
                box([4, 14, 0], [12, 15, 16], north="roof", east="roof", west="roof", south="roof", up="roof", down="roof"),
                box([6, 15, 1], [10, 16, 15], north="roof", east="roof", west="roof", south="roof", up="roof", down="roof"),
                box([7, 16, 2], [9, 17, 14], north="roof", east="roof", west="roof", south="roof", up="roof", down="roof"),
                box([5, 2, 1], [11, 9, 2], north="wood", east="wood", west="wood", up="wood", down="wood"),
                box([5, 2, 0.5], [11, 8, 1], north="iron", east="iron", west="iron", up="iron", down="iron"),
                box([4, 9, 0], [12, 10, 2], north="iron", east="iron", west="iron", up="iron", down="iron"),
                box([10, 4, 0], [11, 5, 0.75], north="brass", east="brass", west="brass", up="brass"),
            ])
        else:
            elements.extend([
                box([2, 13, 1], [8, 15, 15], north="roof", east="roof", west="roof", south="roof", up="roof", down="roof"),
                box([8, 13, 1], [14, 15, 15], north="roof", east="roof", west="roof", south="roof", up="roof", down="roof"),
                box([6, 15, 2], [10, 17, 14], north="roof", east="roof", west="roof", south="roof", up="roof", down="roof"),
                box([4, 2, 1], [12, 4, 9], north="wood", east="wood", west="wood", south="wood", up="wood", down="wood"),
                box([5, 4, 2], [11, 5, 8], north="iron", east="iron", west="iron", south="iron", up="iron", down="iron"),
                box([7, 5, 3], [9, 8, 6], north="iron", east="iron", west="iron", south="iron", up="iron", down="iron"),
                box([11, 13, 10], [14, 19, 13], north="iron", east="iron", west="iron", south="iron", up="iron", down="iron"),
                box([10, 18, 9], [15, 20, 14], north="brass", east="brass", west="brass", south="brass", up="brass", down="brass"),
            ])
        write(f"hut_{kind}", tex, elements)


if __name__ == "__main__":
    make_materials()
    buffers()
    lamps()
    huts()
