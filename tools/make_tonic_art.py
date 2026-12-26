"""Draw the tonic items and their two crops at 16x16.

Run with python tools/make_tonic_art.py from the repository root.
"""
from make_healing_herb_art import CROP_PALETTE, SEEDS, SEED_PALETTE, STAGES, TEXTURES, draw

MUG = (
    "..wwwwww...",
    ".wWWWWWWw..",
    "owwwwwwwo..",
    "oggggggsoo.",
    "olgggggsooo",
    "olgbggbso.o",
    "olgbggbso.o",
    "olgbggbso.o",
    "olgbggbsooo",
    "oggggggsoo.",
    ".oooooooo..",
)
CUP = (
    "...w...w....",
    "..w...w.....",
    "...w...w....",
    "............",
    "oooooooooo..",
    "occcccccco..",
    "olgggggggsoo",
    "olgggggggs.o",
    "olggggggsooo",
    ".olggggso...",
    "..oooooo....",
    ".osssssso...",
)
ROLL = (
    "..........w.",
    ".........w..",
    "........ew..",
    ".......oew..",
    "......olgo..",
    ".....olgso..",
    "....olgso...",
    "...olgso....",
    "..obgso.....",
    ".obbso......",
    ".oboo.......",
    "..o.........",
)
FLOWER = (
    "....ooo.....",
    "..oolllooo..",
    ".olgloolglo.",
    ".olgoccogso.",
    "ollocCCcogso",
    "oglocCCcogso",
    ".ogsoccosso.",
    ".ogsgoogsso.",
    "..oosgssoo..",
    "....oooo....",
    ".....tt..t..",
    ".....tttt...",
    ".....tt.....",
)
PILE = (
    "......w.....",
    "...w........",
    ".....oo..w..",
    "....olgo....",
    "...olwggo...",
    "..olgggwso..",
    ".olgwggggso.",
    "olggggwggsso",
    "ogsgggggssso",
    ".oooooooooo.",
)
VIAL = (
    "....kkkk....",
    "....kKkk....",
    "...oooooo...",
    "....owwo....",
    "...owccwo...",
    "..owlggcwo..",
    ".owlgggggwo.",
    ".owlggggswo.",
    ".owlggggswo.",
    ".owgggggswo.",
    "..owssssoo..",
    "...oooooo...",
)
LEAF = (
    ".........oo.",
    ".......oolo.",
    ".....oollgo.",
    "....olllgso.",
    "...ollhggso.",
    "..olllhggo..",
    "..olhhggso..",
    "..olhgggso..",
    "..ohgggso...",
    ".osoosoo....",
    "os..........",
)
BUNDLE = (
    "..oo...oo...",
    ".olgo.olgo..",
    ".oggooolggo.",
    "..oggolggo..",
    "...oglgso...",
    "...occcco...",
    "...occcco...",
    "..olgogsgo..",
    ".olgo.ogso..",
    ".oso...oso..",
    "..o.....o...",
)
BOWL = (
    "...wggwg....",
    "..gwgggwgg..",
    ".oooooooooo.",
    "olbbbbbbbbso",
    "olbbbbbbbbso",
    ".olbbbbbbso.",
    "..olbbbbso..",
    "...oooooo...",
)


def tones(dark, shade, mid, light, bright):
    return {"o": dark, "s": shade, "g": mid, "l": light, "h": bright}


WOOD = tones((66, 44, 27), (108, 69, 36), (151, 103, 52), (190, 140, 75), (227, 182, 108))
GLASS = {"o": (62, 70, 84), "w": (198, 214, 224), "k": (108, 69, 36), "K": (151, 103, 52)}


def vial(shade, mid, light, bright):
    return {**GLASS, "s": shade, "g": mid, "l": bright, "c": light}


ITEMS = {
    "hearth_mash": (BOWL, {**WOOD, "b": (151, 103, 52), "g": (214, 176, 92), "w": (240, 214, 140)}),
    "hearth_ale": (MUG, {**WOOD, "b": (92, 60, 32), "w": (232, 222, 196), "W": (250, 244, 226)}),
    "brimleaf_tea": (CUP, {**tones((84, 58, 48), (160, 132, 112), (206, 182, 158), (232, 214, 192), (250, 240, 224)), "c": (146, 74, 34), "w": (214, 220, 224)}),
    "haze_roll": (ROLL, {**tones((92, 84, 70), (170, 160, 136), (214, 206, 182), (238, 232, 212), (250, 246, 232)), "b": (104, 140, 92), "e": (224, 102, 40), "w": (176, 182, 190)}),
    "sunpetal": (FLOWER, {**tones((140, 74, 16), (214, 126, 24), (242, 172, 40), (252, 212, 82), (255, 236, 150)), "c": (108, 56, 24), "C": (150, 84, 34), "t": (74, 128, 58)}),
    "glimmer_dust": (PILE, {**tones((92, 52, 110), (142, 88, 168), (186, 132, 208), (218, 178, 234), (240, 220, 248)), "w": (255, 246, 255)}),
    "spark_tonic": (VIAL, vial((190, 120, 20), (236, 176, 36), (250, 208, 84), (255, 238, 160))),
    "vigor_draught": (VIAL, vial((128, 26, 30), (184, 44, 44), (214, 78, 66), (242, 142, 122))),
    "feverbane": (VIAL, vial((28, 104, 104), (48, 150, 142), (92, 190, 176), (168, 230, 214))),
    "everflame_elixir": (VIAL, vial((176, 52, 12), (240, 112, 24), (252, 178, 48), (255, 240, 170))),
    "brimleaf": (LEAF, tones((92, 44, 22), (150, 74, 30), (198, 108, 40), (226, 148, 62), (246, 192, 104))),
    "calming_herb": (BUNDLE, {**tones((36, 74, 66), (58, 112, 98), (88, 150, 128), (132, 190, 160), (178, 220, 190)), "c": (151, 103, 52)}),
}
CROPS = {
    "brimleaf": tones((86, 48, 24), (142, 78, 32), (188, 108, 42), (214, 144, 62), (238, 186, 96)) | {"b": (150, 74, 30), "c": (246, 192, 104), "p": (252, 226, 150), "w": (238, 160, 70)},
    "calming_herb": tones((34, 70, 62), (54, 106, 92), (82, 142, 120), (122, 180, 150), (166, 210, 180)) | {"b": (84, 110, 150), "c": (150, 178, 210), "p": (226, 236, 246), "w": (190, 212, 234)},
}

if __name__ == "__main__":
    for name, (rows, palette) in ITEMS.items():
        draw(rows, palette, (16 + len(rows) + 1) // 2).save(TEXTURES / "item" / f"{name}.png")
    for name, colours in CROPS.items():
        for stage, rows in enumerate(STAGES):
            draw(rows, CROP_PALETTE | colours, 16).save(TEXTURES / "block" / f"{name}_stage{stage}.png")
        mix = {k: tuple((a + b) // 2 for a, b in zip(SEED_PALETTE[k], colours[k])) for k in SEED_PALETTE}
        draw(SEEDS, mix, 14).save(TEXTURES / "item" / f"{name}_seeds.png")
