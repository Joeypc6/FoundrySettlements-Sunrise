"""Render the 474–476 models with cot-style 3D previews and 1x/enlarged neighbors."""
import importlib.util
import json
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[1]
NS = "foundry_settlements"
ASSETS = ROOT / "assets" / NS
spec = importlib.util.spec_from_file_location("prisoner_cot", ROOT / "tools" / "make_prisoner_cot.py")
cot = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cot)


def load_model(name):
    data = json.loads((ASSETS / "models" / "block" / f"{name}.json").read_text(encoding="utf-8"))
    textures = {}
    for key, ref in data.get("textures", {}).items():
        while ref.startswith("#"):
            ref = data["textures"][ref[1:]]
        rel = ref.split(":", 1)[-1]
        path = ASSETS / "textures" / f"{rel}.png"
        if path.exists():
            textures[key] = Image.open(path).convert("RGBA")
        elif "wood" in ref or "log" in ref or "plank" in ref:
            textures[key] = cot.draw_prison_wood().convert("RGBA")
        elif "book" in ref or "flag" in ref:
            textures[key] = cot.draw_blanket().convert("RGBA")
        else:
            textures[key] = cot.draw_prison_iron().convert("RGBA")
    elements = data.get("elements", [])
    if not elements:
        all_face = next((key for key in ("all", "side", "front") if key in textures), None)
        if all_face:
            side = "side" if "side" in textures else all_face
            top = "top" if "top" in textures else side
            bottom = "bottom" if "bottom" in textures else side
            elements = [{"from": [0, 0, 0], "to": [16, 16, 16], "faces": {"north": {"texture": f"#{side}"}, "south": {"texture": f"#{side}"}, "east": {"texture": f"#{side}"}, "west": {"texture": f"#{side}"}, "up": {"texture": f"#{top}"}, "down": {"texture": f"#{bottom}"}}}]
    return elements, textures


def cot_model():
    textures = {"wood": cot.draw_prison_wood(), "iron": cot.draw_prison_iron(), "mattress": cot.draw_mattress(), "blanket": cot.draw_blanket(), "pillow": cot.draw_pillow()}
    elements = cot.head_elements(z_off=-8, allow_cull=False) + cot.foot_elements(z_off=8, allow_cull=False)
    return elements, {k: v.convert("RGBA") for k, v in textures.items()}


def main():
    names = sorted(p.stem for p in (ASSETS / "models" / "block").glob("battery_buffer_*.json"))
    names += sorted(p.stem for p in (ASSETS / "models" / "block").glob("colored_lamp_*.json"))
    names += ["electric_light_off", "electric_light_on", "raid_alarm_light_off", "raid_alarm_light_on", "hut_barracks", "hut_smith"]
    existing = {
        "cot": ("Prisoner's Cot", *cot_model(), 2.8),
        "bench": ("Fabrication Bench", *load_model("fabrication_bench"), 5.3),
        "butcher": ("Butcher Table", *load_model("butcher_table"), 5.3),
        "furnace": ("Electric Furnace", *load_model("electric_furnace"), 5.3),
        "generator": ("Combustion Generator", *load_model("combustion_generator_lv"), 5.3),
        "stable": ("Stable Hut", *load_model("hut_stable"), 4.1),
        "gatehouse": ("Gatehouse", *load_model("hut_gatehouse"), 4.1),
    }
    top = Image.new("RGBA", (1070, 380), (38, 40, 44, 255))
    draw = ImageDraw.Draw(top)
    draw.text((20, 14), "3D style check · same cot renderer and material scale", fill=(238, 236, 228, 255))
    peers = [("New · LV 4-slot buffer", *load_model("battery_buffer_lv_4"), 8.0), existing["cot"], existing["bench"], existing["furnace"], existing["generator"]]
    for i, (label, elements, tex, scale) in enumerate(peers):
        x = 12 + i * 211
        draw.rounded_rectangle((x, 45, x + 198, 358), radius=6, fill=(51, 54, 59, 255), outline=(102, 106, 110, 255), width=2)
        preview = cot.render_iso(elements, tex, size=194, yaw_deg=225, pitch_deg=28, scale=scale, center=(8, 8, 8))
        top.alpha_composite(preview, (x + 2, 49))
        draw.text((x + 10, 338), label, fill=(225, 222, 212, 255))

    row_h = 174
    sheet = Image.new("RGBA", (1070, 380 + len(names) * row_h + 20), (38, 40, 44, 255))
    sheet.alpha_composite(top, (0, 0))
    d = ImageDraw.Draw(sheet)
    y0 = 392
    d.text((20, y0 - 20), "Each new model at 1x and enlarged beside its nearest existing style peer", fill=(238, 236, 228, 255))
    for i, name in enumerate(names):
        y = y0 + i * row_h
        d.rounded_rectangle((16, y, 1024, y + row_h - 8), radius=5, fill=(47, 50, 55, 255), outline=(77, 81, 87, 255))
        d.text((26, y + 12), name, fill=(229, 226, 216, 255))
        elements, tex = load_model(name)
        if name.startswith("battery_buffer_"):
            peer = existing["bench"]
        elif name.startswith("hut_"):
            peer = existing["stable"] if name == "hut_barracks" else existing["gatehouse"]
        else:
            peer = existing["cot"]
        one = cot.render_iso(elements, tex, size=148, yaw_deg=225, pitch_deg=28, scale=3.0, center=(8, 8, 8))
        enlarged = cot.render_iso(elements, tex, size=148, yaw_deg=225, pitch_deg=28, scale=6.0, center=(8, 8, 8))
        p1 = cot.render_iso(peer[1], peer[2], size=148, yaw_deg=225, pitch_deg=28, scale=peer[3], center=(8, 8, 8))
        sheet.alpha_composite(one, (230, y + 4))
        sheet.alpha_composite(enlarged, (410, y + 4))
        sheet.alpha_composite(p1, (650, y + 4))
        d.text((240, y + 150), "1x", fill=(182, 185, 190, 255))
        d.text((420, y + 150), "enlarged", fill=(182, 185, 190, 255))
        d.text((665, y + 150), peer[0], fill=(182, 185, 190, 255))
    output = Path("Z:/AE2Converter-build/tmp/art-sheets/buffer-lamps-huts.png")
    output.parent.mkdir(parents=True, exist_ok=True)
    sheet.convert("RGB").save(output)
    print(f"{output} · {len(names)} new models")


if __name__ == "__main__":
    main()
