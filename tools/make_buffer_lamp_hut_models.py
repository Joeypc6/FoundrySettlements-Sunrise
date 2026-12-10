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
            edge = x in (0, 15) or y in (0, 15)
            rivet = x in (3, 12) and y in (3, 12)
            factor = (0.78 if edge else 1.22 if rivet else 1.0) * rng.uniform(0.96, 1.04)
            px[x, y] = tuple(max(0, min(255, int(c * factor))) for c in base)
    return image


def make_materials():
    out = ROOT / "assets" / NS / "textures" / "block"
    out.mkdir(parents=True, exist_ok=True)
    steel_texture(4740, (68, 72, 78)).save(out / "battery_buffer_steel.png")
    steel_texture(4741, (43, 47, 52)).save(out / "battery_buffer_dark.png")
    steel_texture(4750, (68, 72, 78)).save(out / "lamp_steel.png")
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
    for name, color in {"white": (201, 190, 151), "red": (161, 67, 58), "black": (66, 68, 71), "blue": (72, 110, 144), "brown": (131, 90, 62), "cyan": (86, 148, 153), "gray": (119, 123, 126), "green": (90, 125, 78), "light_blue": (105, 145, 162), "light_gray": (165, 166, 158), "lime": (120, 150, 83), "magenta": (145, 88, 128), "orange": (167, 113, 62), "pink": (169, 119, 128), "purple": (114, 90, 145), "yellow": (177, 154, 75)}.items():
        image = Image.new("RGB", (16, 16), (35, 38, 42))
        px = image.load()
        for y in range(4, 12):
            for x in range(4, 12):
                if x in (4, 11) or y in (4, 11):
                    px[x, y] = tuple(int(c * 0.62) for c in color)
                else:
                    px[x, y] = tuple(int(c * (0.88 if (x + y) % 3 else 1.0)) for c in color)
        image.save(out / f"lamp_glass_{name}.png")


def write(name, textures, elements):
    OUT.mkdir(parents=True, exist_ok=True)
    with open(OUT / f"{name}.json", "w", encoding="utf-8", newline="\n") as stream:
        stream.write(json.dumps({"parent": "minecraft:block/block", "textures": textures, "elements": elements}, indent=2) + "\n")


def buffers():
    steel = f"{NS}:block/battery_buffer_steel"
    dark = f"{NS}:block/battery_buffer_dark"
    material = {"steel": steel, "dark": dark}
    for tier in ("ulv", "lv", "mv", "hv"):
        for slots in (1, 4, 9, 16):
            accent = f"{NS}:block/battery_buffer_{tier}_charge"
            textures = {"particle": steel, "steel": steel, "dark": dark, "accent": accent}
            elements = [
                box([1, 1, 3], [15, 14, 15], east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([1, 0, 2], [15, 2, 15], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([1, 14, 2], [15, 16, 15], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([0, 2, 2], [2, 14, 15], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([14, 2, 2], [16, 14, 15], north="steel", east="steel", west="steel", south="steel", up="steel", down="steel"),
                box([3, 3, 2], [13, 13, 3], north="dark", east="dark", west="dark", south="dark", up="dark", down="dark"),
                box([3, 3, 1.5], [13, 13, 2], north="steel", east="steel", west="steel", south="steel", up="steel"),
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
    # A shallow metal cup, raised rim and inset glass lens make each state legible in profile.
    frame = f"{NS}:block/lamp_steel"
    def lamp_elements(lens):
        return [box([2, 2, 7], [14, 14, 14], east="frame", west="frame", south="frame", up="frame", down="frame"),
                box([2, 2, 6], [4, 14, 8], north="frame", east="frame", west="frame", up="frame", down="frame"),
                box([12, 2, 6], [14, 14, 8], north="frame", east="frame", west="frame", up="frame", down="frame"),
                box([4, 12, 6], [12, 14, 8], north="frame", east="frame", west="frame", up="frame", down="frame"),
                box([4, 2, 6], [12, 4, 8], north="frame", east="frame", west="frame", up="frame", down="frame"),
                box([5, 5, 7], [11, 11, 8], north=("lens", [0, 0, 16, 16]), east="dark", west="dark", up=("lens", [0, 0, 16, 16]))]
    for state in ("off", "on"):
        lens = f"{NS}:block/electric_light_{state}"
        write(f"electric_light_{state}", {"particle": frame, "frame": frame, "lens": lens, "dark": f"{NS}:block/battery_buffer_dark"}, lamp_elements(lens))
    for state in ("off", "on"):
        lens = f"{NS}:block/raid_alarm_light_{state}"
        write(f"raid_alarm_light_{state}", {"particle": frame, "frame": frame, "lens": lens, "dark": f"{NS}:block/battery_buffer_dark"}, lamp_elements(lens))
    for state in ("off", "black", "blue", "brown", "cyan", "gray", "green", "light_blue", "light_gray", "lime", "magenta", "orange", "pink", "purple", "red", "white", "yellow"):
        lens = f"{NS}:block/lamp_glass_{state if state != 'off' else 'gray'}"
        write(f"colored_lamp_{state}", {"particle": frame, "frame": frame, "lens": lens, "dark": f"{NS}:block/battery_buffer_dark"}, lamp_elements(lens))


def smith_roof():
    path = OUT / "hut_smith.json"
    model = json.loads(path.read_text(encoding="utf-8"))
    model["elements"].extend([
        box([2, 13, 3], [14, 14, 13], north="4", east="4", west="4", south="4", up="4", down="4"),
        {"from": [3, 14, 3], "to": [13, 18, 13], "rotation": {"origin": [8, 14, 8], "axis": "z", "angle": 45}, "faces": {"north": {"texture": "#4"}, "south": {"texture": "#4"}, "east": {"texture": "#4"}, "west": {"texture": "#4"}, "up": {"texture": "#4"}}},
        box([11, 14, 10], [14, 20, 13], north="6", east="6", west="6", south="6", up="6", down="6"),
    ])
    with open(path, "w", encoding="utf-8", newline="\n") as stream:
        stream.write(json.dumps(model, indent=2) + "\n")


if __name__ == "__main__":
    make_materials()
    buffers()
    lamps()
    smith_roof()
