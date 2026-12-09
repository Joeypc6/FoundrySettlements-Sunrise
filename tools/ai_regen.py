"""Cuts the Higgsfield regen sheets (art/higgsfield/regen-<job>.png, 4x4 grids) into the textures that were
procedural or script-drawn before (art/higgsfield/REGEN-INVENTORY.md). Every target keeps its file name and
size. Modes: `face` fills the tile; `mask` keeps the original alpha (decals, so the stage shapes stay);
`icon` keys the cell's flat grey background out. Each tile is nudged toward the mean colour of the texture it
replaces (art/higgsfield/regen-ref.json) so tiers, dyes and materials stay recognisable.

python -I tools/ai_regen.py --prompts       print every job's prompt (logged in art/higgsfield/PROMPTS.md)
python -I tools/ai_regen.py --snapshot      record the reference colours of the current textures (once)
python -I tools/ai_regen.py [job ...]       cut the sheets that exist into the textures
Run after the make_*.py tools, which write the drawn originals of these files.
"""

import json
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageEnhance

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ai_textures import cells  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TEX = os.path.join(ROOT, "assets", "foundry_settlements", "textures")
ART = os.path.join(ROOT, "art", "higgsfield")
REF = os.path.join(ART, "regen-ref.json")

BLOCK = ("Exact 4x4 grid sprite sheet of Minecraft-style 16x16 pixel-art block textures, each cell a perfect square "
         "separated by a thin dark gutter, every texture fills its whole cell edge to edge, flat front view, no "
         "perspective, no text, no labels, limited palette, crisp chunky pixels, vanilla Minecraft look, "
         "muted colours, soft low-contrast shading, {theme}.")
ICON = ("Exact 4x4 grid sprite sheet of Minecraft-style 16x16 pixel-art item icons, each cell a perfect square "
        "separated by a thin dark gutter, every cell a flat plain light grey background, one centred object per cell "
        "with a dark outline and soft top-left light, no text, no letters, no labels, limited palette, crisp chunky "
        "pixels, vanilla Minecraft look, muted colours, {theme}.")
ON_GREY = " centred on a flat plain light grey background"
# Cells whose 16x16 cut read worse than the drawn original (smeared slot grids, lost grills): left as they were.
KEEP = {
    "block/battery_buffer_lv_16_front", "block/battery_buffer_mv_16_front", "block/battery_buffer_hv_16_front",
    "block/battery_buffer_ulv_16_front", "block/combustion_generator_lv_front", "block/combustion_generator_lv_top",
    "block/combustion_generator_mv_front", "block/combustion_generator_mv_top", "block/steam_turbine_lv_front",
    "block/electric_workshop_front", "block/electric_workshop_side", "block/raid_alarm_light_on",
    "block/dining_table_leg", "block/timber_frame",
    *(f"block/{n}" for n in (
        "animal_bed_bottom", "animal_bed_cushion", "animal_bed_side", "butcher_table_iron", "butcher_table_leg", "butcher_table_side",
        "butcher_table_top", "chair_seat", "chair_wood", "corpse_cloth", "corpse_skin", "dining_table_top", "fireplace_soot")),
}

STEEL = "grey steel casing"
LV = "grey steel casing"
MV = "steel-blue casing"
HV = "pale gold casing"
ULV = "bronze riveted casing"

JOBS = {
    "power-1": (BLOCK, "industrial machine faces in a clean GregTech style, each a bevelled casing frame around a dark inset", 0.6, [
        ("block/battery_buffer_lv_1_front", "face", f"{LV}: one big green glowing slot"),
        ("block/battery_buffer_lv_4_front", "face", f"{LV}: 2x2 green glowing slots"),
        ("block/battery_buffer_lv_9_front", "face", f"{LV}: 3x3 small green glowing slots"),
        ("block/battery_buffer_lv_16_front", "face", f"{LV}: 4x4 tiny green glowing slots"),
        ("block/battery_buffer_lv_side", "face", f"{STEEL}: three horizontal vent slats and a thin red line near the top"),
        ("block/battery_buffer_lv_top", "face", f"{STEEL}: vertical vent slits and one small green status light"),
        ("block/battery_buffer_mv_1_front", "face", f"{MV}: one big cyan glowing slot"),
        ("block/battery_buffer_mv_4_front", "face", f"{MV}: 2x2 cyan glowing slots"),
        ("block/battery_buffer_mv_9_front", "face", f"{MV}: 3x3 small cyan glowing slots"),
        ("block/battery_buffer_mv_16_front", "face", f"{MV}: 4x4 tiny cyan glowing slots"),
        ("block/battery_buffer_mv_side", "face", f"{MV}: a dark inset with one horizontal cyan light bar"),
        ("block/battery_buffer_mv_top", "face", f"{MV}: vertical vent slits and one small cyan status light"),
        ("block/battery_buffer_hv_1_front", "face", f"{HV}: one big amber glowing slot"),
        ("block/battery_buffer_hv_4_front", "face", f"{HV}: 2x2 amber glowing slots"),
        ("block/battery_buffer_hv_9_front", "face", f"{HV}: 3x3 small amber glowing slots"),
        ("block/battery_buffer_hv_16_front", "face", f"{HV}: 4x4 tiny amber glowing slots"),
    ]),
    "power-2": (BLOCK, "industrial machine faces in a clean GregTech style", 0.6, [
        ("block/battery_buffer_hv_side", "face", f"{HV}: a dark recess with one horizontal violet light strip"),
        ("block/battery_buffer_hv_top", "face", f"{HV}: vertical vent slits and one small amber status light"),
        ("block/battery_buffer_ulv_1_front", "face", f"{ULV}: one big orange glowing slot"),
        ("block/battery_buffer_ulv_4_front", "face", f"{ULV}: 2x2 orange glowing slots"),
        ("block/battery_buffer_ulv_9_front", "face", f"{ULV}: 3x3 small orange glowing slots"),
        ("block/battery_buffer_ulv_16_front", "face", f"{ULV}: 4x4 tiny orange glowing slots"),
        ("block/battery_buffer_ulv_side", "face", f"{ULV}: three horizontal wooden-brown slats"),
        ("block/battery_buffer_ulv_top", "face", f"{ULV}: vertical slits and one small orange status light"),
        ("block/transformer_ulv_lv_front", "face", "bronze-red bevelled machine casing, dark inset with one square green glowing gem in the centre"),
        ("block/transformer_ulv_lv_side", "face", "bronze bevelled machine casing, dark inset with two rows of orange copper coil windings"),
        ("block/transformer_lv_mv_front", "face", "steel-blue bevelled machine casing, dark inset with one square cyan glowing gem in the centre"),
        ("block/transformer_lv_mv_side", "face", f"{STEEL}, dark inset with a green and a red horizontal coil stripe"),
        ("block/transformer_mv_hv_front", "face", "pale gold bevelled casing with a violet inner border, dark inset with one square amber glowing gem"),
        ("block/transformer_mv_hv_side", "face", "steel-blue bevelled casing, dark inset with cyan contact pins and a pink stripe"),
        ("block/transformer_top", "face", f"{STEEL}, dark inset with two vertical orange copper coil columns"),
        ("block/rf_converter_front", "face", f"{STEEL}, dark inset with a yellow lightning bolt sign"),
    ]),
    "power-3": (BLOCK, "industrial machine faces in a clean GregTech style", 0.6, [
        ("block/rf_converter_side", "face", f"{STEEL}, dark inset with a vertical orange copper coil"),
        ("block/rf_converter_top", "face", f"{STEEL}, dark inset with horizontal slots and one vertical copper bar"),
        ("block/combustion_generator_lv_front", "face", f"{STEEL}, dark firebox with a glowing orange horizontal grill"),
        ("block/combustion_generator_lv_side", "face", f"{STEEL}, dark recess with two vertical amber bars"),
        ("block/combustion_generator_lv_top", "face", f"{STEEL}, dark recess with four amber corner brackets"),
        ("block/combustion_generator_mv_front", "face", "darker blue-grey bevelled steel casing, dark firebox with a glowing orange horizontal grill"),
        ("block/combustion_generator_mv_side", "face", "darker blue-grey bevelled steel casing, dark recess with two vertical amber bars"),
        ("block/combustion_generator_mv_top", "face", "darker blue-grey bevelled steel casing, dark recess with four amber corner brackets"),
        ("block/steam_turbine_lv_front", "face", f"{STEEL}, dark recess with a round brass turbine fan"),
        ("block/steam_turbine_lv_side", "face", f"{STEEL}, dark recess with brass horizontal slats"),
        ("block/steam_turbine_lv_top", "face", f"{STEEL}, dark recess with a brass square outline"),
        ("block/solar_panel_ulv_top", "face", "deep blue photovoltaic panel of 3x3 cells with thin silver lines in a steel rim"),
        ("block/solar_panel_ulv_side", "face", f"{STEEL} with a dark blue band along the top and a dark square window"),
        ("block/electric_furnace_front", "face", f"{STEEL}, dark recess with glowing orange heating coils"),
        ("block/electric_furnace_side", "face", f"{STEEL}, dark recess with three dull orange horizontal stripes"),
        ("block/electric_furnace_top", "face", f"{STEEL}, dark centre framed by a copper square ring"),
    ]),
    "power-4": (BLOCK, "industrial machine faces and electric lights in a clean GregTech style", 0.6, [
        ("block/electric_freezer_front", "face", f"{STEEL}, pale icy blue glass window with a frosty white centre"),
        ("block/electric_freezer_side", "face", f"{STEEL}, dark inset with one horizontal cyan light bar"),
        ("block/electric_freezer_top", "face", f"{STEEL}, light blue checkered frost grate in the centre"),
        ("block/electric_workshop_front", "face", f"{STEEL}, dark recess with a brass gear and a small green light"),
        ("block/electric_workshop_side", "face", f"{STEEL}, dark recess with one horizontal brass bar"),
        ("block/electric_workshop_top", "face", f"{STEEL}, dark recess with a brass plus-shaped cross"),
        ("block/electric_light_off", "face", f"{STEEL} rim around an unlit dark grey glass lamp face"),
        ("block/electric_light_on", "face", f"{STEEL} rim around a warm glowing cream yellow lamp face brightest in the middle"),
        ("block/raid_alarm_light_off", "face", "black and yellow hazard-striped rim around an unlit dark red square lamp"),
        ("block/raid_alarm_light_on", "face", "black and yellow hazard-striped rim around a bright glowing red square lamp with a white hot centre"),
        ("block/colored_lamp_off", "face", "dark grey bevelled lamp casing around an unlit dark round lamp glass"),
        ("block/burnt_cable", "face", "charred black cable insulation with cracks and small glowing orange embers"),
        ("block/copper_cable_1x", "face", "end of a black rubber insulated cable: dark rubber face with one round copper core in the centre"),
        ("block/copper_cable_2x", "face", "dark rubber cable face with two round copper cores side by side"),
        ("block/copper_cable_4x", "face", "dark rubber cable face with four round copper cores in a 2x2 square"),
        ("block/sterile_tile", "face", "clean white ceramic floor tiles in a 2x2 layout with light grey grout lines"),
    ]),
    "lamps": (BLOCK, "glowing coloured lamps, each a dark grey bevelled casing around a glowing round lamp glass brightest in the middle", 0.8, [
        (f"block/colored_lamp_{c}", "face", f"{w} glowing lamp") for c, w in (
            ("white", "white"), ("light_gray", "light grey"), ("gray", "grey"), ("black", "very dark grey dim"),
            ("brown", "brown"), ("red", "red"), ("orange", "orange"), ("yellow", "yellow"),
            ("lime", "lime green"), ("green", "green"), ("cyan", "cyan"), ("light_blue", "light blue"),
            ("blue", "blue"), ("purple", "purple"), ("magenta", "magenta"), ("pink", "pink"))
    ]),
    "furniture-1": (BLOCK, "rustic medieval furniture and village materials", 0.5, [
        ("block/animal_bed_bottom", "face", "dark brown wooden planks laid horizontally"),
        ("block/animal_bed_cushion", "face", "soft cream wool cushion with a darker rim and a few tufts"),
        ("block/animal_bed_side", "face", "light brown wooden planks laid horizontally with dark seams"),
        ("block/butcher_table_iron", "face", "worn light grey iron sheet with a few dark scratches"),
        ("block/butcher_table_leg", "face", "dark brown wood of vertical boards with grain"),
        ("block/butcher_table_side", "face", "brown wooden planks laid horizontally with dark nails"),
        ("block/butcher_table_top", "face", "pale scrubbed wooden chopping board with a few dark red stains"),
        ("block/chair_seat", "face", "woven tan straw seat in a herringbone basket weave"),
        ("block/chair_wood", "face", "medium brown chair wood of vertical boards with grain"),
        ("block/corpse_cloth", "face", "coarse greyish beige burial linen with a faint weave"),
        ("block/corpse_skin", "face", "pale dull tan skin texture, smooth with faint blotches"),
        ("block/grave_earth", "face", "freshly dug dark brown earth with small pebbles"),
        ("block/dining_table_leg", "face", "dark brown table leg wood with vertical grain"),
        ("block/dining_table_top", "face", "smooth medium brown tabletop wood with fine horizontal grain"),
        ("block/timber_frame", "face", "cream plaster wall with one dark oak timber beam running diagonally corner to corner"),
        ("block/fireplace_soot", "face", "blackened sooty brick with faint dark grey streaks"),
    ]),
    "furniture-2": (BLOCK, "rustic medieval workshop, stable and hearth materials", 0.5, [
        ("block/fabrication_bench_iron", "face", "dark grey cast iron with rivets and hammer marks"),
        ("block/fabrication_bench_lamp", "face", "soft glowing pale yellow lamp glass filling the tile"),
        ("block/fabrication_bench_light", "face", "bright blue glowing screen panel with a darker blue rim"),
        ("block/fabrication_bench_steel", "face", "brushed light grey steel plate with two horizontal ridges"),
        ("block/fabrication_bench_top", "face", "steel frame around a dark green circuit mesh panel"),
        ("block/feed_trough_feed", "face", "loose golden hay and grain feed seen from above"),
        ("block/feed_trough_inside", "face", "dark wooden planks inside a trough, horizontal boards"),
        ("block/feed_trough_side", "face", "wooden planks bound by two dark iron bands"),
        ("block/feeding_spot_side", "face", "stacked golden hay bale side with horizontal straw bands"),
        ("block/feeding_spot_top", "face", "round golden hay bale top with a spiral of straw"),
        ("block/fireplace_ash_log", "face", "charred grey ash and burnt log pieces with a few embers"),
        ("block/fireplace_front", "face", "grey stone brick hearth with a dark arched firebox opening in the middle"),
        ("block/fireplace_side", "face", "grey stone bricks with light mortar lines"),
        ("block/fireplace_top", "face", "grey stone bricks with a dark square chimney hole in the centre"),
        ("block/hut_gatehouse_bell", "face", "polished golden brass bell metal with vertical highlights"),
        ("block/hut_stable_saddle", "face", "reddish brown saddle leather with stitching and one small brass rivet"),
    ]),
    "decor-items": (BLOCK, "stone sculpture, ice box and farm food; item cells are single icons with a dark outline", 0.5, [
        ("block/ice_box_frost", "face", "pale icy blue frosted glass with white frost crystals and a steel rim"),
        ("block/ice_box_metal", "face", "plain dark grey iron plate with a small rivet in each corner"),
        ("block/ice_box_wood", "face", "light brown vertical wooden boards bound by dark iron bands top and bottom"),
        ("block/sculptors_table_block", "face", "rough pale grey marble block with chisel marks"),
        ("block/sculptors_table_tool", "face", "dark grey iron with fine scratches"),
        ("block/sculptors_table_top", "face", "light brown wooden workbench top with scattered stone dust"),
        ("block/sculptors_table_wood", "face", "dark brown wood of vertical boards"),
        ("block/sculpture_dark", "face", "dark grey basalt stone, smooth with faint speckles"),
        ("block/sculpture_figure", "face", "pale cream marble, smooth with faint grey veins"),
        ("block/sculpture_plinth", "face", "light grey smooth stone with faint speckles"),
        ("item/rice", "icon", "item icon of a pale bundle of harvested rice stalks with grain heads" + ON_GREY),
        ("item/rice_bowl", "icon", "item icon of a small wooden bowl heaped with white cooked rice" + ON_GREY),
        ("item/rice_seeds", "icon", "item icon of three small pale rice grains" + ON_GREY),
        ("item/roasted_corn", "icon", "item icon of a roasted golden-brown corn cob with charred spots" + ON_GREY),
        ("item/soybean", "icon", "item icon of a fuzzy green soybean pod" + ON_GREY),
        ("item/soybean_seeds", "icon", "item icon of three small green soybeans" + ON_GREY),
    ]),
    "crops": (ICON, "farm crops growing in stages, each plant rooted at the bottom edge of its cell", 0.4, [
        ("block/corn_stage0", "icon", "two tiny green corn sprouts at the bottom, a quarter of the cell tall"),
        ("block/corn_stage1", "icon", "two young green corn plants, half the cell tall"),
        ("block/corn_stage2", "icon", "two tall green corn stalks with long leaves, three quarters of the cell tall"),
        ("block/corn_stage3", "icon", "two full height green corn stalks with yellow cobs and tassels"),
        ("block/rice_stage0", "icon", "a few tiny green rice shoots at the bottom, a quarter of the cell tall"),
        ("block/rice_stage1", "icon", "a clump of thin green rice blades, half the cell tall"),
        ("block/rice_stage2", "icon", "a tall clump of thin green rice blades, three quarters of the cell tall"),
        ("block/rice_stage3", "icon", "full height rice plants with drooping pale golden grain heads"),
        ("block/soybean_stage0", "icon", "two tiny green soybean seedlings at the bottom, a quarter of the cell tall"),
        ("block/soybean_stage1", "icon", "two small leafy green soybean plants, a third of the cell tall"),
        ("block/soybean_stage2", "icon", "two bushy dark green soybean plants, half the cell tall"),
        ("block/soybean_stage3", "icon", "two bushy soybean plants with pale green pods, half the cell tall"),
        ("block/strawberry_stage0", "icon", "two tiny green strawberry seedlings at the bottom, a quarter of the cell tall"),
        ("block/strawberry_stage1", "icon", "two small leafy strawberry plants, a third of the cell tall"),
        ("block/strawberry_stage2", "icon", "two leafy strawberry plants with small white flowers, half the cell tall"),
        ("block/strawberry_stage3", "icon", "two leafy strawberry plants with ripe red strawberries, half the cell tall"),
    ]),
    "filth": (BLOCK, "floor mess materials seen from above, each filling the whole cell as a flat material texture", 0.9, [
        ("filth_animal_filth", "material", "brown animal dung and straw"),
        ("filth_ash", "material", "grey ash with darker flecks"),
        ("filth_bile", "material", "pale whitish grey glossy liquid splatter"),
        ("filth_dirt", "material", "brown tracked-in dirt and crumbs"),
        ("filth_fuel", "material", "golden amber oily fuel puddle"),
        ("filth_insect_blood", "material", "pale whitish grey glossy goo"),
        ("filth_rock_rubble", "material", "small grey rock chips and gravel"),
        ("filth_rubble", "material", "broken brown brick bits and grey stone chips"),
        ("filth_sand", "material", "pale cream sand"),
        ("filth_slime", "material", "bright green glossy slime"),
        ("filth_trash", "material", "scattered litter of paper scraps, blue cloth bits and olive rinds"),
        ("filth_vomit", "material", "olive yellow-green lumpy vomit"),
        ("filth_blood", "material", "pale whitish grey glossy splatter"),
        ("block/blood", "mask", "dark red blood splatter material filling the cell"),
        ("block/blood_clean", "mask", "pale grey dusty smear material filling the cell"),
        ("block/vomit", "mask", "olive yellow-green lumpy vomit material filling the cell"),
    ]),
    "items": (ICON, "colony tools, medicine, batteries and farm food", 0.4, [
        ("item/battery_ulv", "icon", "small brown copper battery cell with an orange band"),
        ("item/battery_lv", "icon", "small grey battery cell with a green glowing window"),
        ("item/battery_mv", "icon", "chunky steel-blue battery with a cyan glowing window and two terminals"),
        ("item/battery_hv", "icon", "large golden battery with an amber band and a violet top"),
        ("item/multimeter", "icon", "handheld yellow and black multimeter with a green screen and two probe leads"),
        ("item/lighting_tool", "icon", "thin metal wand held diagonally with a small rainbow light at its tip"),
        ("item/revival_serum", "icon", "glass flask of glowing cyan liquid with a cork and a gold band"),
        ("item/medicine", "icon", "white first-aid box with a red cross"),
        ("item/advanced_medicine", "icon", "teal medical case with a yellow cross"),
        ("item/herbal_medicine", "icon", "green herb bundle tied with a brown cord"),
        ("item/colonist_body", "icon", "tied tan cloth body bag sack"),
        ("item/stranger_body", "icon", "tied grey cloth body bag sack"),
        ("item/hut_remove", "icon", "small grey stone hut with a red X beside it"),
        ("item/hut_repair", "icon", "iron hammer held diagonally with a wooden handle"),
        ("item/corn", "icon", "yellow corn cob in green husk leaves"),
        ("item/corn_seeds", "icon", "four small golden corn kernels"),
    ]),
    "items-2": (ICON, "farm food", 0.4, [
        ("item/soybean_stew", "icon", "wooden bowl of brown soybean stew"),
        ("item/strawberry", "icon", "ripe red strawberry with green leaves and tiny seeds"),
        ("item/strawberry_seeds", "icon", "four tiny brown strawberry seeds"),
        ("block/shingles", "face", "a full square tile of overlapping red-brown clay roof shingles in staggered rows filling the whole cell edge to edge"),
    ]),
    "icons-261": (ICON, "colony GUI wax seal, ore ingots and natural resources", 0.4, [
        ("gui/window/red_wax_work", "icon", "round red wax seal stamp with a small dark grey pickaxe and hammer emblem in the centre"),
        ("item/guano", "icon", "small lumpy pile of dark brown bat guano droppings"),
        ("item/hive_jelly", "icon", "glossy golden-amber glob of thick insect hive jelly"),
        ("item/volatile_oil", "icon", "round glass flask filled with bright orange-amber volatile oil and a dark cork"),
        ("item/jade", "icon", "cut smooth green jade gemstone chunk"),
        ("item/plasteel", "icon", "sleek pale silver-blue metallic plasteel ingot bar"),
        ("item/silver", "icon", "shiny light grey-white silver metal ingot bar"),
        ("item/steel", "icon", "sturdy medium-dark grey steel metal ingot bar"),
        ("item/uranium", "icon", "heavy dull olive-green uranium metal ingot bar with a faint pale green edge"),
    ]),
    "room-stats-269": (ICON, "small 16x16 UI stat icons for a medieval colony room panel, bold readable silhouettes", 0.0, [
        ("gui/window/room_stat_impressiveness", "icon", "a golden laurel crown emblem with a small ruby gem at the front"),
        ("gui/window/room_stat_beauty", "icon", "a blooming pink rose blossom with two small green leaves"),
        ("gui/window/room_stat_space", "icon", "four outward-pointing wooden and brass compass arrows forming an open square"),
        ("gui/window/room_stat_clean", "icon", "three crisp pale cyan and white four-pointed cleanliness sparkles"),
    ]),
}


def tile(cell):
    """Box downscale with the contrast and colour the averaging takes out (keeps slots and bars readable)."""
    small = cell.convert("RGB").resize((16, 16), Image.BOX)
    return ImageEnhance.Color(ImageEnhance.Contrast(small).enhance(1.25)).enhance(1.2)


def quant(img, colors):
    rgb = img.convert("RGB").quantize(colors, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).convert("RGB")
    out = rgb.convert("RGBA")
    out.putalpha(img.getchannel("A") if img.mode == "RGBA" else 255)
    return out


def keyed(cell, colors=12, size=(16, 16)):
    """The object on its flat grey background, alpha 0 or 255."""
    w, h = cell.size
    m = int(w * 0.03)
    cell = cell.convert("RGB").crop((m, m, w - m, h - m))
    a = np.asarray(cell).astype(float)
    border = np.concatenate([a[:4].reshape(-1, 3), a[-4:].reshape(-1, 3), a[:, :4].reshape(-1, 3), a[:, -4:].reshape(-1, 3)])
    bg = np.median(border, axis=0)
    bg_mask = Image.new("L", (a.shape[1] + 2, a.shape[0] + 2), 255)
    bg_mask.paste(Image.fromarray(((np.abs(a - bg).sum(axis=2) <= 45) * 255).astype("uint8")), (1, 1))
    ImageDraw.floodfill(bg_mask, (0, 0), 128)
    fg = (np.asarray(bg_mask)[1:-1, 1:-1] != 128).astype(float)
    big = Image.fromarray((a * fg[..., None]).astype("uint8"))
    cov = np.asarray(Image.fromarray((fg * 255).astype("uint8")).resize(size, Image.BOX)).astype(float) / 255
    rgb = np.asarray(big.resize(size, Image.BOX)).astype(float) / np.maximum(cov[..., None], 1e-3)
    out = Image.fromarray(np.clip(rgb, 0, 255).astype("uint8")).convert("RGBA")
    out.putalpha(Image.fromarray(((cov >= 0.45) * 255).astype("uint8")))
    return quant(out, colors)


def match(img, ref, k):
    """Nudge the opaque pixels' mean colour toward ref by strength k."""
    a = np.asarray(img).astype(float)
    op = a[..., 3] > 0
    if not op.any():
        return img
    gain = (np.array(ref) + 1) / (a[op][:, :3].mean(axis=0) + 1)
    a[..., :3] = np.clip(a[..., :3] * (1 - k + k * gain), 0, 255)
    return Image.fromarray(a.astype("uint8"))


def targets():
    for job, (_hdr, _theme, _k, cellspec) in JOBS.items():
        for name, mode, _d in cellspec:
            if mode == "material":
                for s in range(1, 6):
                    p = os.path.join(TEX, "block", f"{name}_{s}.png")
                    if os.path.exists(p):
                        yield job, f"block/{name}_{s}"
            else:
                yield job, name


KEEP.update(n for job, n in targets() if job in ("lamps", "furniture-2", "decor-items"))


def snapshot():
    ref = {}
    for _job, name in targets():
        p = os.path.join(TEX, name + ".png")
        if not os.path.exists(p):
            continue
        a = np.asarray(Image.open(p).convert("RGBA")).astype(float)
        op = a[..., 3] > 0
        ref[name] = [round(v, 1) for v in a[op][:, :3].mean(axis=0)]
    with open(REF, "w", newline="\n") as f:
        json.dump(ref, f, indent=0, sort_keys=True)
    print(len(ref), "reference colours")


def prompt(job):
    hdr, theme, _k, cellspec = JOBS[job]
    text = hdr.format(theme=theme)
    descs = [d for _n, _m, d in cellspec] + ["one empty cell, only the flat light grey background"] * (16 - len(cellspec))
    for r in range(4):
        text += f" Row {r + 1}: " + "; ".join(descs[r * 4:r * 4 + 4]) + "."
    return text


def cut(job, ref):
    _hdr, _theme, k, cellspec = JOBS[job]
    c = cells(Image.open(os.path.join(ART, f"regen-{job}.png")).convert("RGB"))
    done = []
    for i, (name, mode, _d) in enumerate(cellspec):
        names = [n for j, n in targets() if j == job and (n == name or n.startswith(f"block/{name}_"))]
        for n in names:
            if n in KEEP:
                continue
            path = os.path.join(TEX, n + ".png")
            orig = Image.open(path).convert("RGBA") if os.path.exists(path) else None
            if mode == "icon":
                img = keyed(c[i], size=orig.size if orig else (16, 16))
            else:
                img = quant(tile(c[i]).convert("RGBA"), 10)
                if mode in ("mask", "material") and orig is not None:
                    img.putalpha(orig.getchannel("A"))
            if k > 0 and n in ref:
                img = match(img, ref[n], k)
            img.save(path)
            done.append(n)
    return done


def main(argv):
    if "--prompts" in argv:
        for job in JOBS:
            print(f"## regen-{job}.png\n\n{prompt(job)}\n")
        return
    if "--snapshot" in argv:
        snapshot()
        return
    ref = json.load(open(REF))
    for job in argv or JOBS:
        if os.path.exists(os.path.join(ART, f"regen-{job}.png")):
            print(job, len(cut(job, ref)))


if __name__ == "__main__":
    main(sys.argv[1:])
