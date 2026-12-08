"""Draws the garment item icons (AP1-AP3, #200) and writes their item files.

24 items `foundry_settlements:<material>_<kind>` (cloth, wool, leather x thermals, shirt, trousers,
jacket, duster, parka, hat, cap), plus `cloth_bolt`, `prisoner_tunic`, and `prisoner_trousers`:
16x16 vanilla-style pixel art with dark outlines, hue-shifted shading ramps, and tactile trim,
matching vanilla leather armor's silhouette weight and contrast.

Run: python -I tools/make_garments.py
"""

import json
import os

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS = os.path.join(ROOT, "assets", "foundry_settlements")
DATA = os.path.join(ROOT, "data", "foundry_settlements")


def clamp(v):
    return max(0, min(255, int(round(v))))


def ramp(base, trim_rgb=None, fur_rgb=(228, 220, 204), buckle_rgb=(176, 152, 92)):
    """Builds a vanilla-style 10-tone palette from a base RGB with warm/cool hue-shifted shadows."""
    r, g, b = base

    def sc(kr, kg, kb):
        return (clamp(r * kr), clamp(g * kg), clamp(b * kb), 255)

    tr = trim_rgb if trim_rgb is not None else (clamp(r * 0.68), clamp(g * 0.64), clamp(b * 0.58))
    return {
        "o": sc(0.24, 0.21, 0.19),  # crisp dark outline (vanilla armor weight)
        "k": sc(0.36, 0.32, 0.29),  # deep inner opening (collar/neck)
        "d": sc(0.54, 0.50, 0.46),  # deep fold/crease shadow
        "s": sc(0.76, 0.73, 0.70),  # mid shadow
        "m": (clamp(r), clamp(g), clamp(b), 255),  # base tone
        "h": (clamp(r * 1.15 + 8), clamp(g * 1.13 + 6), clamp(b * 1.09 + 4), 255),  # lit surface
        "b": (clamp(r * 1.28 + 16), clamp(g * 1.25 + 14), clamp(b * 1.20 + 10), 255),  # specular highlight
        "t": (clamp(tr[0]), clamp(tr[1]), clamp(tr[2]), 255),  # trim / belt / cuff
        "T": (clamp(tr[0] * 0.62), clamp(tr[1] * 0.58), clamp(tr[2] * 0.54), 255),  # dark trim / button
        "f": (clamp(fur_rgb[0]), clamp(fur_rgb[1]), clamp(fur_rgb[2]), 255),  # fur / light collar
        "F": (clamp(fur_rgb[0] * 0.78), clamp(fur_rgb[1] * 0.76), clamp(fur_rgb[2] * 0.72), 255),  # shaded fur
        "g": (clamp(buckle_rgb[0]), clamp(buckle_rgb[1]), clamp(buckle_rgb[2]), 255),  # brass/iron buckle
    }


MATERIALS = {
    "cloth": ("Cloth", "Stoff"),
    "wool": ("Wool", "Woll"),
    "leather": ("Leather", "Leder"),
}

# Material + kind base colors aligned to `src/engine/citizens.rs::tint` and vanilla leather armor.
KIND_BASES = {
    "cloth": {
        "thermals": ((212, 204, 184), (156, 144, 120)),
        "shirt": ((218, 210, 190), (152, 136, 110)),
        "trousers": ((194, 180, 148), (128, 108, 82)),
        "jacket": ((208, 198, 174), (138, 118, 92)),
        "duster": ((198, 186, 156), (124, 102, 76)),
        "parka": ((214, 206, 186), (144, 128, 104)),
        "hat": ((206, 194, 166), (126, 98, 70)),
        "cap": ((204, 196, 174), (134, 122, 100)),
    },
    "wool": {
        "thermals": ((208, 174, 142), (148, 116, 88)),
        "shirt": ((188, 104, 68), (128, 64, 42)),
        "trousers": ((136, 108, 84), (88, 66, 48)),
        "jacket": ((160, 82, 58), (104, 52, 36)),
        "duster": ((146, 110, 72), (94, 66, 40)),
        "parka": ((178, 68, 54), (118, 42, 34)),
        "hat": ((182, 80, 62), (114, 48, 36)),
        "cap": ((104, 118, 144), (66, 76, 98)),
    },
    "leather": {
        # Matched to vanilla leather armor (#A06540) warmth and contrast curve.
        "thermals": ((146, 94, 58), (96, 58, 34)),
        "shirt": ((156, 100, 62), (102, 62, 36)),
        "trousers": ((138, 88, 54), (88, 54, 32)),
        "jacket": ((132, 82, 50), (84, 50, 30)),
        "duster": ((144, 90, 56), (92, 56, 32)),
        "parka": ((152, 96, 60), (98, 60, 36)),
        "hat": ((148, 94, 58), (92, 54, 32)),
        "cap": ((126, 78, 48), (80, 48, 28)),
    },
}

KINDS = {
    "thermals": ("Thermals", "Thermounterwäsche", [
        "................",
        "...ooo....ooo...",
        "..obhhoooohhbo..",
        ".obhhmkkkkmmhbo.",
        ".ohmmmsddsmmmho.",
        ".ommsmmhhmmsmdo.",
        "..oommmssmmmoo..",
        "...ommsddsmmo...",
        "...ommmhhmmmo...",
        "...ottgttgtto...",
        "...ommsddsmmo...",
        "...ommo..ommo...",
        "...omso..osmo...",
        "...odto..otdo...",
        "....oo....oo....",
        "................",
    ]),
    "shirt": ("Shirt", "Hemd", [
        "................",
        "................",
        "..oooo....oooo..",
        ".obhhhoooohhhto.",
        ".ohhhmmkkmmhhso.",
        ".ohmmmsTTsmmmso.",
        ".osmmmhmmhmmmso.",
        "..ooohmmmmhooo..",
        "...omhmmmmhmo...",
        "...omhmmmmhso...",
        "...omsmmmmsso...",
        "...odsmmmssdo...",
        "...otttttttto...",
        "....oooooooo....",
        "................",
        "................",
    ]),
    "trousers": ("Trousers", "Hose", [
        "................",
        "....oooooooo....",
        "...otttggttto...",
        "...ohmmhhmmso...",
        "...ohmmmmmmso...",
        "...ommsddsmso...",
        "...ommooommso...",
        "...ohmo..omso...",
        "...ohmo..omso...",
        "...omso..osdo...",
        "...odso..osdo...",
        "...omso..osdo...",
        "...otto..otto...",
        "....oo....oo....",
        "................",
        "................",
    ]),
    "jacket": ("Jacket", "Jacke", [
        "................",
        "..oooo....oooo..",
        ".obhhhoooohhhto.",
        ".ohhhmtkktmhhso.",
        ".ohmmtTmmTtmhso.",
        ".ommmhtmmthmmso.",
        ".ommshtmmthsmso.",
        ".osmsmtmmtmsmso.",
        ".ottsmtmmtmstto.",
        "..ooomtmmtmooo..",
        "...omdtmmtdmo...",
        "...otttttttto...",
        "....oooooooo....",
        "................",
        "................",
        "................",
    ]),
    "duster": ("Duster", "Staubmantel", [
        "..oooo....oooo..",
        ".obhhhoooohhhto.",
        ".ohhhmtkktmhhso.",
        ".ohmmtTmmTtmhso.",
        ".ommmhtmmthmmso.",
        ".ommshtmmthsmso.",
        ".osmsmtmmtmsmso.",
        ".ottsmtmmtmstto.",
        "..oootggggtooo..",
        "...ohmtmmtmso...",
        "...ohmtmmtmso...",
        "...omstmmtsso...",
        "...omstmmtsso...",
        "...oddo..oddo...",
        "....oo....oo....",
        "................",
    ]),
    "parka": ("Parka", "Parka", [
        "....oooooooo....",
        "...ofFFffFFfo...",
        "..ofFfhkkhfFfo..",
        ".obhFfhTThfFhbo.",
        ".ohhhmhtthmmhso.",
        ".ommmhmmmmhmmso.",
        ".osssdsTTsdssso.",
        ".ommmhmmmmhmmso.",
        ".oFFomsttsmoFFo.",
        "..ooomhmmmhooo..",
        "...omhmmmmhso...",
        "...oFFffffFFo...",
        "....oooooooo....",
        "................",
        "................",
        "................",
    ]),
    "hat": ("Hat", "Hut", [
        "................",
        "................",
        "................",
        ".....oooooo.....",
        "....obhhhhso....",
        "....ohmmmmso....",
        "....ohmmmmso....",
        "....otttgtto....",
        "..ooohmmmmhooo..",
        ".obhhmmmmmmhhso.",
        ".osssssssssssdo.",
        "..oooooooooooo..",
        "................",
        "................",
        "................",
        "................",
    ]),
    "cap": ("Cap", "Mütze", [
        "................",
        "................",
        "................",
        "................",
        "....oooooooo....",
        "...obhhhhmmso...",
        "..obhhhmmmmmso..",
        "..ohhhmmmmmmso..",
        "..ottttttttttoo.",
        "..ossssssddtddo.",
        "...ooooooooooo..",
        "................",
        "................",
        "................",
        "................",
        "................",
    ]),
}

BOLT_ART = [
    "................",
    "................",
    "....oooooooo....",
    "...obhhhhhhso...",
    "..obhmmmmmmhso..",
    "..ohmmttttmmso..",
    "..ohmmTggTmmso..",
    "..ohmmmmmmmmso..",
    "..osmmttttmmso..",
    "..osmmTggTmmso..",
    "..osmmmmmmmmso..",
    "..odssssssssdo..",
    "...oooooooooo...",
    "................",
    "................",
    "................",
]

PRISONER_TUNIC_ART = [
    "................",
    "................",
    "..oooo....oooo..",
    ".obhhhoooohhhto.",
    ".offffmkkmmfffo.",
    ".ohmmmsTTsmmmso.",
    ".oFFffhFFhffFFo.",
    "..ooohmmmmhooo..",
    "...ofFffffFfo...",
    "...omhmmmmhso...",
    "...ofFffffFfo...",
    "...odsmmmssdo...",
    "...otttttttto...",
    "....oooooooo....",
    "................",
    "................",
]

PRISONER_TROUSERS_ART = [
    "................",
    "....oooooooo....",
    "...otttttttto...",
    "...ohmmhhmmso...",
    "...ofFffffFfo...",
    "...ommsddsmso...",
    "...oFFooomFFo...",
    "...ohmo..omso...",
    "...oFfo..ofFo...",
    "...omso..osdo...",
    "...oFfo..ofFo...",
    "...omso..osdo...",
    "...otto..otto...",
    "....oo....oo....",
    "................",
    "................",
]


def draw_sprite(art, pal):
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    px = img.load()
    for y, row in enumerate(art):
        for x, ch in enumerate(row):
            if ch in pal:
                px[x, y] = pal[ch]
    return img


def write_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    newline = "\n"
    if os.path.exists(path):
        with open(path, "rb") as f:
            if b"\r\n" in f.read():
                newline = "\r\n"
    with open(path, "w", encoding="utf8", newline=newline) as f:
        json.dump(data, f, indent=2, ensure_ascii=False)
        f.write("\n")


def add_lines(path, lines):
    with open(path, encoding="utf8") as f:
        text = f.read()
    have = json.loads(text)
    missing = {k: v for k, v in lines.items() if k not in have}
    if not missing:
        return
    newline = "\r\n" if "\r\n" in text else "\n"
    body = text.rstrip()
    assert body.endswith("}")
    body = body[:-1].rstrip()
    extra = f",{newline}".join(f"  {json.dumps(k, ensure_ascii=False)}: {json.dumps(v, ensure_ascii=False)}" for k, v in missing.items())
    with open(path, "w", encoding="utf8", newline="") as f:
        f.write(body + f",{newline}" + extra + f"{newline}}}{newline}")


EXTRA_EN = {
    "status.foundry_settlements.dressing": "Changing clothes",
    "screen.foundry_settlements.click_next": "Click: next",
    "screen.foundry_settlements.garment_state": "Condition %s%%, %s",
    "screen.foundry_settlements.garment_worn_out": "Worn out",
    "screen.foundry_settlements.garment_tainted": "Tainted: worn by someone who died",
    "message.foundry_settlements.outfit_help": "Outfits: anything, worker or soldier.",
    "message.foundry_settlements.outfit_set": "%s wears %s clothes now.",
}
EXTRA_DE = {
    "status.foundry_settlements.dressing": "Zieht sich um",
    "screen.foundry_settlements.click_next": "Klick: weiter",
    "screen.foundry_settlements.garment_state": "Zustand %s%%, %s",
    "screen.foundry_settlements.garment_worn_out": "Abgetragen",
    "screen.foundry_settlements.garment_tainted": "Befleckt: von einem Toten getragen",
    "message.foundry_settlements.outfit_help": "Kleidung: anything, worker oder soldier.",
    "message.foundry_settlements.outfit_set": "%s trägt jetzt %s-Kleidung.",
}

PATTERNS = {
    "thermals": (["M", "M", "M"], {}),
    "shirt": (["M", "M"], {}),
    "trousers": (["M", "S"], {"S": "minecraft:string"}),
    "jacket": (["MMM"], {}),
    "duster": (["MM", "MM"], {}),
    "parka": (["MM", "M ", "M "], {}),
    "hat": (["F", "M"], {"F": "minecraft:feather"}),
    "cap": (["P", "M"], {"P": "minecraft:paper"}),
}
MATERIAL_ITEM = {"cloth": "foundry_settlements:cloth_bolt", "wool": "minecraft:white_wool", "leather": "minecraft:leather"}


def recipes(ids):
    rdir = os.path.join(DATA, "recipe")
    for mid in MATERIALS:
        for kid, (pattern, extra) in PATTERNS.items():
            key = {"M": MATERIAL_ITEM[mid]}
            key.update(extra)
            name = f"{mid}_{kid}"
            write_json(os.path.join(rdir, f"{name}.json"), {
                "type": "minecraft:crafting_shaped",
                "category": "equipment",
                "pattern": pattern,
                "key": key,
                "result": {"id": f"foundry_settlements:{name}", "count": 1},
            })
    write_json(os.path.join(rdir, "cloth_bolt.json"), {
        "type": "minecraft:crafting_shaped",
        "category": "misc",
        "pattern": ["SSS"],
        "key": {"S": "minecraft:string"},
        "result": {"id": "foundry_settlements:cloth_bolt", "count": 1},
    })
    name = "cloth_bolt"
    ids.append(f"foundry_settlements:{name}")
    tex = os.path.join(ASSETS, "textures", "item", f"{name}.png")
    draw_sprite(BOLT_ART, ramp((212, 202, 178), (138, 108, 72))).save(tex)
    write_json(os.path.join(ASSETS, "models", "item", f"{name}.json"), {"parent": "minecraft:item/generated", "textures": {"layer0": f"foundry_settlements:item/{name}"}})
    write_json(os.path.join(ASSETS, "items", f"{name}.json"), {"model": {"type": "minecraft:model", "model": f"foundry_settlements:item/{name}"}})
    write_json(os.path.join(DATA, "sunrise", "item", f"{name}.json"), {"template": "minecraft:paper", "max_stack_size": 64})


def prisoner_items():
    pal = ramp((194, 106, 52), (124, 68, 36), fur_rgb=(224, 216, 198))
    draw_sprite(PRISONER_TUNIC_ART, pal).save(os.path.join(ASSETS, "textures", "item", "prisoner_tunic.png"))
    draw_sprite(PRISONER_TROUSERS_ART, pal).save(os.path.join(ASSETS, "textures", "item", "prisoner_trousers.png"))


def main():
    en, de, ids = dict(EXTRA_EN), dict(EXTRA_DE), []
    for mid, (m_en, m_de) in MATERIALS.items():
        for kid, (k_en, k_de, art) in KINDS.items():
            name = f"{mid}_{kid}"
            ids.append(f"foundry_settlements:{name}")
            tex = os.path.join(ASSETS, "textures", "item", f"{name}.png")
            os.makedirs(os.path.dirname(tex), exist_ok=True)
            base, trim = KIND_BASES[mid][kid]
            draw_sprite(art, ramp(base, trim)).save(tex)
            write_json(os.path.join(ASSETS, "models", "item", f"{name}.json"), {"parent": "minecraft:item/generated", "textures": {"layer0": f"foundry_settlements:item/{name}"}})
            write_json(os.path.join(ASSETS, "items", f"{name}.json"), {"model": {"type": "minecraft:model", "model": f"foundry_settlements:item/{name}"}})
            write_json(os.path.join(DATA, "sunrise", "item", f"{name}.json"), {
                "template": "minecraft:paper",
                "max_stack_size": 16,
                "components": {"foundry_settlements:quality": 2},
            })
            en[f"item.foundry_settlements.{name}"] = f"{m_en} {k_en}"
            de[f"item.foundry_settlements.{name}"] = f"{m_de}{k_de.lower()}"
    recipes(ids)
    prisoner_items()
    en["item.foundry_settlements.cloth_bolt"] = "Bolt of Cloth"
    de["item.foundry_settlements.cloth_bolt"] = "Stoffballen"
    add_lines(os.path.join(ASSETS, "lang", "en_us.json"), en)
    add_lines(os.path.join(ASSETS, "lang", "de_de.json"), de)
    tab = os.path.join(DATA, "sunrise", "creative_tab", "main.json")
    with open(tab, encoding="utf8") as f:
        t = json.load(f)
    missing_tab = [i for i in ids if i not in t["items"]]
    if missing_tab:
        t["items"] += missing_tab
        write_json(tab, t)
    print("Generated 24 garment icons, cloth_bolt, and prisoner uniform icons.")


if __name__ == "__main__":
    main()
