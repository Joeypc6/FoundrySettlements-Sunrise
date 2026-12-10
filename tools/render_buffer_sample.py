"""Render the new battery buffer beside three existing multi-part block models."""
import importlib.util
import json
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[1]
NS = "foundry_settlements"
ART = ROOT / "assets" / NS
spec = importlib.util.spec_from_file_location("prisoner_cot", ROOT / "tools" / "make_prisoner_cot.py")
cot = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cot)


def load_model(name):
    data = json.loads((ART / "models" / "block" / f"{name}.json").read_text(encoding="utf-8"))
    textures = {}
    for key, ref in data["textures"].items():
        if ref.startswith("#"):
            ref = data["textures"][ref[1:]]
        if ref.startswith(NS + ":"):
            path = ART / "textures" / (ref.split(":", 1)[1] + ".png")
            if path.exists():
                textures[key] = Image.open(path).convert("RGBA")
    return data["elements"], textures


def main():
    wood = cot.draw_prison_wood()
    iron = cot.draw_prison_iron()
    cot_tex = {"wood": wood, "iron": iron, "mattress": cot.draw_mattress(), "blanket": cot.draw_blanket(), "pillow": cot.draw_pillow()}
    cot_els = cot.head_elements(z_off=-8.0, allow_cull=False) + cot.foot_elements(z_off=8.0, allow_cull=False)
    panels = [
        ("Battery Buffer LV · 4 slots", *load_model("battery_buffer_lv_4"), 9.0),
        ("Green Lamp", *load_model("colored_lamp_green"), 9.0),
        ("Prisoner's Cot", cot_els, cot_tex, 4.2),
        ("Fabrication Bench", *load_model("fabrication_bench"), 7.0),
    ]
    sheet = Image.new("RGBA", (920, 620), (38, 40, 44, 255))
    draw = ImageDraw.Draw(sheet)
    draw.text((24, 14), "Buffer + lamp sample · multipart models beside the cot and fabrication bench", fill=(238, 236, 228, 255))
    for i, (label, elements, tex_map, scale) in enumerate(panels):
        x = 20 + (i % 2) * 450
        y = 48 + (i // 2) * 280
        draw.rounded_rectangle((x, y, x + 430, y + 250), radius=7, fill=(51, 54, 59, 255), outline=(104, 108, 112, 255), width=2)
        image = cot.render_iso(elements, tex_map, size=230, yaw_deg=225, pitch_deg=28, scale=scale, center=(8, 8, 8))
        sheet.alpha_composite(image, (x + 100, y + 1))
        draw.text((x + 12, y + 222), label, fill=(224, 221, 210, 255))
    output = Path("Z:/AE2Converter-build/tmp/art-sheets/buffer-sample.png")
    output.parent.mkdir(parents=True, exist_ok=True)
    sheet.convert("RGB").save(output)
    print(output)


if __name__ == "__main__":
    main()
