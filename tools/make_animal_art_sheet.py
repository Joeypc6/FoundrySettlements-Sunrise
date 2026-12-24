"""Contact sheet for #360: volatile oil and the animal blocks, drawn from the shipped models and textures."""
import json
import os

from PIL import Image, ImageDraw

from make_prisoner_cot import render_iso

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS = os.path.join(ROOT, "assets", "foundry_settlements")
SHEET = os.path.join(ROOT, "docs", "art", "animal-art-360.png")

BLOCKS = ["animal_bed", "feed_trough", "feeding_spot", "animal_sleeping_spot"]
ITEMS = ["volatile_oil", "guano", "part_finger", "medicine"]
CELL = 240


def texture(ref):
    path = ref.split(":", 1)[1]
    return Image.open(os.path.join(ASSETS, "textures", *path.split("/")) + ".png").convert("RGBA")


def load_model(name):
    with open(os.path.join(ASSETS, "models", "block", name + ".json"), encoding="utf-8") as f:
        return json.load(f)


def main():
    models = {name: load_model(name) for name in BLOCKS}
    used = sorted({ref for m in models.values() for ref in m["textures"].values()})
    width = CELL * len(BLOCKS)
    per_row = width // 150
    texture_rows = (len(used) + per_row - 1) // per_row
    canvas = Image.new("RGBA", (width, CELL * 2 + texture_rows * 156), (139, 139, 139, 255))
    draw = ImageDraw.Draw(canvas)

    for col, name in enumerate(BLOCKS):
        tex = {key: texture(ref) for key, ref in models[name]["textures"].items()}
        view = render_iso(models[name]["elements"], tex, size=CELL, scale=8.0)
        canvas.alpha_composite(view, (col * CELL, 0))
        draw.text((col * CELL + 8, 8), name, fill=(20, 20, 20, 255))

    for col, name in enumerate(ITEMS):
        icon = texture(f"foundry_settlements:item/{name}").resize((128, 128), Image.Resampling.NEAREST)
        canvas.alpha_composite(icon, (col * CELL + 56, CELL + 48))
        draw.text((col * CELL + 8, CELL + 8), name, fill=(20, 20, 20, 255))

    for index, ref in enumerate(used):
        x = index % per_row * 150 + 8
        y = CELL * 2 + index // per_row * 156
        canvas.alpha_composite(texture(ref).resize((128, 128), Image.Resampling.NEAREST), (x, y + 4))
        draw.text((x, y + 136), ref.rsplit("/", 1)[1], fill=(20, 20, 20, 255))

    canvas.convert("RGB").save(SHEET, optimize=True)
    print(f"Wrote {SHEET}")


if __name__ == "__main__":
    main()
