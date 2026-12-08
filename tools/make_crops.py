"""FOOD3: procedural 16x16 crop stage textures, item icons, blockstates, models, client item defs,
Sunrise block/item data, block loot tables, and cooking/seed recipes for the four new survival crops:
  - rice (rice_seeds, rice, rice_bowl)
  - corn (corn_seeds, corn, roasted_corn)
  - strawberry (strawberry_seeds, strawberry)
  - soybean (soybean_seeds, soybean, soybean_stew)

Run from the repository root.
"""
import json
import os

from PIL import Image

ASSETS = os.path.join("assets", "foundry_settlements")
DATA = os.path.join("data", "foundry_settlements")

# --------------------------------------------------------------------------- crop stage art (16x16)

STAGE_SHAPES = {
    "rice": [
        [
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "...g.......g....",
            "..gg..g...gg..g.",
            "..sg.sg...sg.sg.",
            "..s..s....s..s..",
        ],
        [
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "....g......g....",
            "...lg..g..lg..g.",
            "..gsg.lg.gsg.lg.",
            "...s..sg..s..sg.",
            "..gs..gs..gs..s.",
            "..sg..sg..sg.gs.",
            "..s...s...s..s..",
            "..s...s...s..s..",
        ],
        [
            "................",
            "................",
            "................",
            "................",
            "....l......l....",
            "...gl..l..gl..l.",
            "..lgg.gl.lgg.gl.",
            "...sg.gg..sg.gg.",
            "..gsg.sg.gsg.sg.",
            "..gs..gs..gs..s.",
            "..sg..sg..sg.gs.",
            "..s...s...s..s..",
            "..gs..gs..gs..s.",
            "..sg..sg..sg.gs.",
            "..s...s...s..s..",
            "..s...s...s..s..",
        ],
        [
            "................",
            "...kk......kk...",
            "..khhk.kk.khhk..",
            "..khk.khhk.khk..",
            "...gk..khk..gk..",
            "..lgg..gk..lgg..",
            "...sg.lgg...sg..",
            "..gsg..sg..gsg..",
            "..gs..gsg...gs..",
            "..sg...gs...sg..",
            "..s....sg...s...",
            "..gs...s...gs...",
            "..sg..gs...sg...",
            "..s...sg...s....",
            "..s...s....s....",
            "..s...s....s....",
        ],
    ],
    "corn": [
        [
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "....g......g....",
            "...lg.....lg....",
            "...sg.....sg....",
            "...s......s.....",
            "...s......s.....",
        ],
        [
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "....g......g....",
            "...lgg....lgg...",
            "..g.sg...g.sg...",
            "...gsg....gsg...",
            "...ssg....ssg...",
            "..g.ss...g.ss...",
            "....s......s....",
            "....s......s....",
            "....s......s....",
        ],
        [
            "................",
            "................",
            "................",
            "....l......l....",
            "...lgl....lgl...",
            "..g.sg...g.sg...",
            "...gsgg...gsgg..",
            "..lgss...lgss...",
            "...gssg...gssg..",
            "..g.ss...g.ss...",
            "...gss....gss...",
            "...ssg....ssg...",
            "...ss.....ss....",
            "....s......s....",
            "....s......s....",
            "....s......s....",
        ],
        [
            "...kk......kk...",
            "....k......k....",
            "...lgl....lgl...",
            "..g.sg...g.sg...",
            "...gshk...gshk..",
            "..lgshk..lgshk..",
            "...gshk...gshk..",
            "..g.ssg..g.ssg..",
            "...gssg...gssg..",
            "..lgss...lgss...",
            "...gss....gss...",
            "...ssg....ssg...",
            "...ss.....ss....",
            "....s......s....",
            "....s......s....",
            "....s......s....",
        ],
    ],
    "strawberry": [
        [
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "....g.....g.....",
            "...lgl...lgl....",
            "...sss...sss....",
            "....s.....s.....",
        ],
        [
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "....gg...gg.....",
            "..glggl.lgglg...",
            "..ggggs.sgggg...",
            "...sggg.gggs....",
            "...ssss.ssss....",
            "....ss...ss.....",
            "................",
        ],
        [
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "...lgg...ggl....",
            "..gwwgg.ggwwg...",
            ".lggwgggggwggl..",
            ".gggggsgsggggg..",
            "..sgggggggggs...",
            "..ssgggsgggss...",
            "...ssss.ssss....",
            "....ss...ss.....",
            "................",
        ],
        [
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "...lgg...ggl....",
            "..ggggg.ggggg...",
            ".lggrrgggrrggl..",
            ".gggrhrggrhrgg..",
            ".gggggrggrgggg..",
            "..sgggggggggs...",
            "..srrggsgggrs...",
            "...rhrsssrrhs...",
            "....s.....ss....",
            "................",
        ],
    ],
    "soybean": [
        [
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "...gg.....gg....",
            "..lgg....lgg....",
            "...ss.....ss....",
            "...s......s.....",
        ],
        [
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "................",
            "...gg.....gg....",
            "..lggl...lggl...",
            "..gggg...gggg...",
            "...sgs....sgs...",
            "..gsgs...gsgs...",
            "...ss.....ss....",
            "...s......s.....",
            "...s......s.....",
        ],
        [
            "................",
            "................",
            "................",
            "................",
            "................",
            "...lgl...lgl....",
            "..ggggg.ggggg...",
            ".lgggggsgggggl..",
            "..sgggggggggs...",
            "..gsgggsgggsg...",
            "..sgggggggggs...",
            "...ssgs.sgss....",
            "...sgs...sgs....",
            "...ss.....ss....",
            "...s......s.....",
            "...s......s.....",
        ],
        [
            "................",
            "................",
            "................",
            "................",
            "...lgl...lgl....",
            "..ggggg.ggggg...",
            ".lgppggsggppgl..",
            ".ggpphgggpphgg..",
            "..sgggggggggs...",
            "..gppggsggppg...",
            "..spphgggpphs...",
            "...ssgs.sgss....",
            "...sgs...sgs....",
            "...ss.....ss....",
            "...s......s.....",
            "...s......s.....",
        ],
    ],
}

CROP_PALETTES = {
    "rice": {
        "g": (106, 174, 76),
        "l": (146, 206, 102),
        "s": (64, 118, 48),
        "k": (212, 186, 104),
        "h": (240, 220, 146),
    },
    "corn": {
        "g": (74, 152, 58),
        "l": (118, 192, 86),
        "s": (44, 98, 38),
        "k": (228, 186, 46),
        "h": (250, 224, 98),
    },
    "strawberry": {
        "g": (58, 140, 56),
        "l": (96, 178, 82),
        "s": (34, 88, 36),
        "w": (244, 244, 236),
        "r": (208, 38, 52),
        "h": (244, 96, 104),
    },
    "soybean": {
        "g": (52, 128, 62),
        "l": (88, 168, 90),
        "s": (32, 82, 40),
        "p": (152, 198, 86),
        "h": (196, 228, 128),
    },
}

# --------------------------------------------------------------------------- item icons (16x16)

SEED_SHAPE = [
    "................",
    "................",
    "................",
    "......oo........",
    ".....ollo.......",
    ".....o##o..oo...",
    "......oo..ollo..",
    "..........o##o..",
    "...oo......oo...",
    "..ollo..........",
    "..o##so...oo....",
    "...ooo...ollo...",
    ".........o##so..",
    "..........ooo...",
    "................",
    "................",
]

RICE_SHAPE = [
    "................",
    "..........oo....",
    "........oollo...",
    ".......ol##lo...",
    "......ol###so...",
    ".....ol###so....",
    "....ol###so.....",
    "....o###so......",
    "...ol##so.......",
    "...o##so........",
    "..o#ggo.........",
    "..oggo..........",
    ".ogso...........",
    ".oso............",
    "..o.............",
    "................",
]

CORN_SHAPE = [
    "................",
    ".........ooo....",
    "........oll#o...",
    ".......ol#l#o...",
    "......ol#l##o...",
    ".....ol#l##so...",
    "....ol#l##so....",
    "...og#l##sgo....",
    "...ogg##sggo....",
    "..ogg###ggo.....",
    "..ogsggggo......",
    "..osggggo.......",
    "...osggo........",
    "....oso.........",
    "................",
    "................",
]

STRAWBERRY_SHAPE = [
    "................",
    ".......oo.......",
    ".....ooggoo.....",
    "....ogllllgo....",
    "....ooggggoo....",
    "...oor#rr#roo...",
    "..or#rrrrrr#ro..",
    "..orrr#rr#rrso..",
    "..orrrrrrrrrso..",
    "...or#rrrr#so...",
    "...orrrrrr#so...",
    "....or#rrrso....",
    ".....orrrso.....",
    "......orro......",
    ".......oo.......",
    "................",
]

SOYBEAN_SHAPE = [
    "................",
    "................",
    "..........oo....",
    "........oollo...",
    ".......ol###o...",
    "......ol#ll#so..",
    ".....ol###llso..",
    "....ol#ll###so..",
    "...ol###ll#so...",
    "...ol#ll##so....",
    "...o#####so.....",
    "....osssso......",
    ".....oooo.......",
    "................",
    "................",
    "................",
]

BOWL_SHAPE = [
    "................",
    "................",
    "......oooo......",
    "....oolllloo....",
    "...ol######so...",
    "..ol##cccc##so..",
    "..o##########o..",
    ".oobb######bboo.",
    ".obbbbbbbbbbbbo.",
    ".obbbllllllbbbo.",
    "..obbbbbbbbbbo..",
    "..obssssssssbo..",
    "...obbbbbbbbo...",
    "....oooooooo....",
    "................",
    "................",
]

ITEM_SPECS = {
    "rice_seeds": (
        SEED_SHAPE,
        {"#": (222, 206, 152), "l": (244, 234, 192), "s": (166, 148, 98), "o": (84, 72, 44)},
    ),
    "corn_seeds": (
        SEED_SHAPE,
        {"#": (232, 188, 48), "l": (252, 224, 102), "s": (176, 132, 24), "o": (94, 68, 16)},
    ),
    "strawberry_seeds": (
        SEED_SHAPE,
        {"#": (196, 114, 76), "l": (232, 156, 112), "s": (138, 70, 46), "o": (76, 36, 26)},
    ),
    "soybean_seeds": (
        SEED_SHAPE,
        {"#": (168, 198, 92), "l": (208, 232, 138), "s": (112, 142, 56), "o": (54, 74, 28)},
    ),
    "rice": (
        RICE_SHAPE,
        {
            "#": (232, 214, 146),
            "l": (250, 240, 194),
            "s": (182, 158, 92),
            "g": (110, 166, 72),
            "o": (76, 66, 38),
        },
    ),
    "corn": (
        CORN_SHAPE,
        {
            "#": (236, 192, 44),
            "l": (252, 228, 108),
            "s": (188, 136, 22),
            "g": (82, 156, 62),
            "o": (56, 78, 32),
        },
    ),
    "strawberry": (
        STRAWBERRY_SHAPE,
        {
            "r": (212, 40, 56),
            "#": (248, 210, 146),
            "s": (152, 22, 36),
            "g": (58, 142, 56),
            "l": (104, 186, 88),
            "o": (64, 20, 24),
        },
    ),
    "soybean": (
        SOYBEAN_SHAPE,
        {"#": (146, 196, 82), "l": (194, 230, 128), "s": (94, 142, 50), "o": (46, 76, 28)},
    ),
    "rice_bowl": (
        BOWL_SHAPE,
        {
            "#": (242, 238, 224),
            "l": (255, 255, 250),
            "s": (196, 190, 174),
            "c": (104, 166, 76),
            "b": (142, 96, 56),
            "o": (62, 42, 24),
        },
    ),
    "roasted_corn": (
        CORN_SHAPE,
        {
            "#": (218, 152, 34),
            "l": (246, 198, 72),
            "s": (144, 78, 20),
            "g": (106, 98, 52),
            "o": (64, 40, 18),
        },
    ),
    "soybean_stew": (
        BOWL_SHAPE,
        {
            "#": (176, 124, 62),
            "l": (214, 168, 96),
            "s": (118, 76, 36),
            "c": (132, 184, 74),
            "b": (132, 88, 50),
            "o": (58, 38, 22),
        },
    ),
}

CROPS = ["rice", "corn", "strawberry", "soybean"]

SUNRISE_ITEMS = {
    "rice_seeds": {"template": "minecraft:wheat_seeds", "block": "foundry_settlements:rice"},
    "corn_seeds": {"template": "minecraft:wheat_seeds", "block": "foundry_settlements:corn"},
    "strawberry_seeds": {"template": "minecraft:wheat_seeds", "block": "foundry_settlements:strawberry"},
    "soybean_seeds": {"template": "minecraft:wheat_seeds", "block": "foundry_settlements:soybean"},
    "rice": {
        "template": "minecraft:potato",
        "components": {"minecraft:food": {"nutrition": 1, "saturation": 0.6}},
    },
    "corn": {
        "template": "minecraft:potato",
        "components": {"minecraft:food": {"nutrition": 2, "saturation": 1.2}},
    },
    "strawberry": {
        "template": "minecraft:sweet_berries",
        "components": {"minecraft:food": {"nutrition": 2, "saturation": 1.2}},
    },
    "soybean": {
        "template": "minecraft:potato",
        "components": {"minecraft:food": {"nutrition": 2, "saturation": 1.2}},
    },
    "rice_bowl": {
        "template": "minecraft:baked_potato",
        "components": {"minecraft:food": {"nutrition": 5, "saturation": 6.0}},
    },
    "roasted_corn": {
        "template": "minecraft:baked_potato",
        "components": {"minecraft:food": {"nutrition": 6, "saturation": 7.2}},
    },
    "soybean_stew": {
        "template": "minecraft:beetroot_soup",
        "components": {"minecraft:food": {"nutrition": 8, "saturation": 9.6}},
    },
}

COOK_RECIPES = [
    ("rice", "rice_bowl"),
    ("corn", "roasted_corn"),
    ("soybean", "soybean_stew"),
]


def draw(shape, palette):
    img = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    for y, row in enumerate(shape):
        for x, ch in enumerate(row):
            if ch in palette:
                img.putpixel((x, y), palette[ch] + (255,))
    return img


def write_json(path, obj):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(obj, f, indent=2)
        f.write("\n")


def main():
    # 1. Crop blocks, stage textures, block models, blockstates, loot tables
    for crop in CROPS:
        palette = CROP_PALETTES[crop]
        for stage_idx, shape in enumerate(STAGE_SHAPES[crop]):
            tex = os.path.join(ASSETS, "textures", "block", f"{crop}_stage{stage_idx}.png")
            os.makedirs(os.path.dirname(tex), exist_ok=True)
            draw(shape, palette).save(tex)

            write_json(
                os.path.join(ASSETS, "models", "block", f"{crop}_stage{stage_idx}.json"),
                {
                    "parent": "minecraft:block/crop",
                    "textures": {"crop": f"foundry_settlements:block/{crop}_stage{stage_idx}"},
                },
            )

        # Map 8 ages (0..=7) across 4 visual stages: 0-1 -> 0, 2-3 -> 1, 4-6 -> 2, 7 -> 3
        stage_for_age = [0, 0, 1, 1, 2, 2, 2, 3]
        variants = {
            f"age={age}": {"model": f"foundry_settlements:block/{crop}_stage{stage_for_age[age]}"}
            for age in range(8)
        }
        write_json(os.path.join(ASSETS, "blockstates", f"{crop}.json"), {"variants": variants})

        write_json(
            os.path.join(DATA, "sunrise", "block", f"{crop}.json"),
            {
                "template": "minecraft:wheat",
                "item": False,
                "pick_item": f"foundry_settlements:{crop}_seeds",
            },
        )

        write_json(
            os.path.join(DATA, "loot_table", "blocks", f"{crop}.json"),
            {
                "type": "minecraft:block",
                "modifier": {"type": "minecraft:explosion_decay"},
                "pools": [
                    {
                        "rolls": 1,
                        "entries": [
                            {
                                "type": "minecraft:alternatives",
                                "children": [
                                    {
                                        "type": "minecraft:item",
                                        "condition": {
                                            "type": "minecraft:match_block",
                                            "blocks": f"foundry_settlements:{crop}",
                                            "state": {"age": "7"},
                                        },
                                        "name": f"foundry_settlements:{crop}",
                                    },
                                    {
                                        "type": "minecraft:item",
                                        "name": f"foundry_settlements:{crop}_seeds",
                                    },
                                ],
                            }
                        ],
                    },
                    {
                        "rolls": 1,
                        "condition": {
                            "type": "minecraft:match_block",
                            "blocks": f"foundry_settlements:{crop}",
                            "state": {"age": "7"},
                        },
                        "entries": [
                            {
                                "type": "minecraft:item",
                                "name": f"foundry_settlements:{crop}_seeds",
                            }
                        ],
                    },
                ],
                "random_sequence": f"foundry_settlements:blocks/{crop}",
            },
        )

    # 2. Item icons, models, client items, Sunrise item data
    for name, (shape, palette) in ITEM_SPECS.items():
        tex = os.path.join(ASSETS, "textures", "item", f"{name}.png")
        os.makedirs(os.path.dirname(tex), exist_ok=True)
        draw(shape, palette).save(tex)

        write_json(
            os.path.join(ASSETS, "models", "item", f"{name}.json"),
            {"parent": "minecraft:item/generated", "textures": {"layer0": f"foundry_settlements:item/{name}"}},
        )
        write_json(
            os.path.join(ASSETS, "items", f"{name}.json"),
            {"model": {"type": "minecraft:model", "model": f"foundry_settlements:item/{name}"}},
        )
        write_json(os.path.join(DATA, "sunrise", "item", f"{name}.json"), SUNRISE_ITEMS[name])

    # 3. Cooking recipes (smelting, smoking, campfire) + soybean stew craft + seed extraction
    for raw, cooked in COOK_RECIPES:
        for kind, suffix, time in [
            ("minecraft:smelting", "smelting", 200),
            ("minecraft:smoking", "smoking", 100),
            ("minecraft:campfire_cooking", "campfire", 600),
        ]:
            write_json(
                os.path.join(DATA, "recipe", f"{cooked}_{suffix}.json"),
                {
                    "type": kind,
                    "category": "food",
                    "cookingtime": time,
                    "experience": 0.35,
                    "ingredient": f"foundry_settlements:{raw}",
                    "result": {"id": f"foundry_settlements:{cooked}"},
                },
            )

    write_json(
        os.path.join(DATA, "recipe", "soybean_stew_craft.json"),
        {
            "type": "minecraft:crafting_shapeless",
            "category": "misc",
            "ingredients": [
                "minecraft:bowl",
                "foundry_settlements:soybean",
                "foundry_settlements:soybean",
            ],
            "result": {"id": "foundry_settlements:soybean_stew", "count": 1},
        },
    )

    for crop in CROPS:
        write_json(
            os.path.join(DATA, "recipe", f"{crop}_seeds.json"),
            {
                "type": "minecraft:crafting_shapeless",
                "category": "misc",
                "ingredients": [f"foundry_settlements:{crop}"],
                "result": {"id": f"foundry_settlements:{crop}_seeds", "count": 1},
            },
        )

    print(f"Generated {len(CROPS)} crops, {len(ITEM_SPECS)} items, and recipes.")


if __name__ == "__main__":
    main()
