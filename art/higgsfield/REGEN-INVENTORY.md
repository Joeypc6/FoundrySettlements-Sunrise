# Higgsfield regen inventory

Owner request: regenerate every Foundry Settlements texture that was not made with Higgsfield, with Higgsfield, in the
style of the existing Higgsfield textures. Tool: `tools/ai_regen.py` (job table, prompts, cutting); sheets:
`art/higgsfield/regen-<job>.png` (stored at 1024x1024, box-downscaled from the 2K originals); reference colours of the
replaced textures: `art/higgsfield/regen-ref.json`. Prompts: `PROMPTS.md` (section "Regen").

How the source was found: every `tools/make_*.py` and `tools/ai_textures.py` was run in a scratch copy and the PNGs it
wrote were recorded; `ai_textures.py`'s outputs (checked pixel-identical to main) are the Higgsfield set, except
`block/chair_seat.png`, which `make_art_batch.py` overwrites (the shipped file matches it). Files no tool writes were
classed by NOTICE (MineColonies copies) or git log (hand-made power and light textures, PWR1/BAT1/LIGHT2/PWR2/FL6).
Open PRs checked through the API on 2026-12-08: only #242 touches a texture (`gui/window/red_wax_work.png`, a
MineColonies copy). No texture under `textures/` has an `.mcmeta` except four MineColonies copies.

## Style rules (from the Higgsfield set)

References: `block/furniture_wood`, `block/prison_iron`, `block/warden_desk_front`, `block/hoopstone`,
`block/prisoner_blanket`, `item/prisoner_tunic`.

- Palette: 8 to 14 colours per 16x16 face (procedural faces had 48 to 130); muted, slightly desaturated hues; one
  material per face.
- Shading: soft and low-contrast inside a face (luminance spread 0.08 to 0.23 between the 5th and 95th percentile),
  gentle grain from box-downscaling, no dithering, light from the top left.
- Outline: block faces have no outline, only a darker bevel or seam where the object has one; item icons have a dark
  brown/black one-pixel outline on a transparent background.
- Pixel density: one sprite pixel per texel, 16x16; detail smaller than two texels is dropped rather than drawn.
- Cutting: box downscale of the cell, contrast x1.25 and colour x1.2 to win back what the averaging removes,
  median-cut to 10 colours, then the mean colour is pulled toward the replaced texture's (strength 0.4 to 0.9 per
  job) so tiers, dyes and materials stay recognisable. Decals keep the original alpha mask; icons are keyed off a
  flat grey background.

## Counts

- PNGs under textures/: 1044 (plus 3 items currently using vanilla placeholders: `guano`, `hive_jelly`, `volatile_oil`)
- In scope: 236; done: 53; kept original after review (cut read worse): 75; pending: 108
- Out of scope: 811 (power: provided by other mods 15; already Higgsfield 51; MineColonies and style-pack copies 393; part blocks 270; part icons 35; clothing #200 41; model UV sheets 3; UV-sampled feature textures 3)

## Inventory

| path | size | current source | in scope | reason if not / status |
|---|---|---|---|---|
| block/animal_bed_bottom.png | 16x16 | procedural (make_animal_bed.py) | yes | kept original (cut read worse; furniture-1) |
| block/animal_bed_cushion.png | 16x16 | procedural (make_animal_bed.py) | yes | kept original (cut read worse; furniture-1) |
| block/animal_bed_side.png | 16x16 | procedural (make_animal_bed.py) | yes | kept original (cut read worse; furniture-1) |
| block/battery_buffer_hv_16_front.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-1) |
| block/battery_buffer_hv_1_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_hv_4_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_hv_9_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_hv_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/battery_buffer_hv_top.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/battery_buffer_lv_16_front.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-1) |
| block/battery_buffer_lv_1_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_lv_4_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_lv_9_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_lv_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_lv_top.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_mv_16_front.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-1) |
| block/battery_buffer_mv_1_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_mv_4_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_mv_9_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_mv_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_mv_top.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-1) |
| block/battery_buffer_ulv_16_front.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-2) |
| block/battery_buffer_ulv_1_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/battery_buffer_ulv_4_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/battery_buffer_ulv_9_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/battery_buffer_ulv_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/battery_buffer_ulv_top.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/billiards_table_side.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/billiards_table_top.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/blood.png | 16x16 | hand/script-made (no tool in repo) | yes | pending (filth) |
| block/blood_clean.png | 16x16 | hand/script-made (no tool in repo) | yes | pending (filth) |
| block/burnt_cable.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/butcher_table_iron.png | 16x16 | procedural (make_art_batch.py) | yes | kept original (cut read worse; furniture-1) |
| block/butcher_table_leg.png | 16x16 | procedural (make_art_batch.py) | yes | kept original (cut read worse; furniture-1) |
| block/butcher_table_side.png | 16x16 | procedural (make_art_batch.py) | yes | kept original (cut read worse; furniture-1) |
| block/butcher_table_top.png | 16x16 | procedural (make_art_batch.py) | yes | kept original (cut read worse; furniture-1) |
| block/chair_seat.png | 16x16 | procedural (make_art_batch.py) | yes | kept original (cut read worse; furniture-1) |
| block/chair_wood.png | 16x16 | procedural (make_art_batch.py) | yes | kept original (cut read worse; furniture-1) |
| block/chess_table_top.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/colored_lamp_black.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_blue.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_brown.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_cyan.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_gray.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_green.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_light_blue.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_light_gray.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_lime.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_magenta.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_off.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/colored_lamp_orange.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_pink.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_purple.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_red.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_white.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/colored_lamp_yellow.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; lamps) |
| block/combustion_generator_lv_front.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-3) |
| block/combustion_generator_lv_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-3) |
| block/combustion_generator_lv_top.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-3) |
| block/combustion_generator_mv_front.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-3) |
| block/combustion_generator_mv_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-3) |
| block/combustion_generator_mv_top.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-3) |
| block/copper_cable_1x.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/copper_cable_2x.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/copper_cable_4x.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/copper_wire_1x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/copper_wire_2x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/copper_wire_4x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/corn_stage0.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/corn_stage1.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/corn_stage2.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/corn_stage3.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/corpse_cloth.png | 16x16 | procedural (make_corpse_blocks.py) | yes | kept original (cut read worse; furniture-1) |
| block/corpse_skin.png | 16x16 | procedural (make_corpse_blocks.py) | yes | kept original (cut read worse; furniture-1) |
| block/dining_table_leg.png | 16x16 | procedural (make_dining.py) | yes | kept original (cut read worse; furniture-1) |
| block/dining_table_top.png | 16x16 | procedural (make_dining.py) | yes | kept original (cut read worse; furniture-1) |
| block/electric_freezer_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/electric_freezer_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/electric_freezer_top.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/electric_furnace_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-3) |
| block/electric_furnace_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-3) |
| block/electric_furnace_top.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-3) |
| block/electric_light_off.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/electric_light_on.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/electric_workshop_front.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-4) |
| block/electric_workshop_side.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-4) |
| block/electric_workshop_top.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/fabrication_bench_board.png | 16x16 | procedural (make_bench.py) | no | model UVs sample positioned features (swatches, tools, drawers) of this texture |
| block/fabrication_bench_drawers.png | 16x16 | procedural (make_bench.py) | no | model UVs sample positioned features (swatches, tools, drawers) of this texture |
| block/fabrication_bench_iron.png | 16x16 | procedural (make_bench.py) | yes | kept original (cut read worse; furniture-2) |
| block/fabrication_bench_lamp.png | 16x16 | procedural (make_bench.py) | yes | kept original (cut read worse; furniture-2) |
| block/fabrication_bench_light.png | 16x16 | procedural (make_bench.py) | yes | kept original (cut read worse; furniture-2) |
| block/fabrication_bench_steel.png | 16x16 | procedural (make_bench.py) | yes | kept original (cut read worse; furniture-2) |
| block/fabrication_bench_top.png | 16x16 | procedural (make_bench.py) | yes | kept original (cut read worse; furniture-2) |
| block/feed_trough_feed.png | 16x16 | procedural (make_feed_blocks.py) | yes | kept original (cut read worse; furniture-2) |
| block/feed_trough_inside.png | 16x16 | procedural (make_feed_blocks.py) | yes | kept original (cut read worse; furniture-2) |
| block/feed_trough_side.png | 16x16 | procedural (make_feed_blocks.py) | yes | kept original (cut read worse; furniture-2) |
| block/feeding_spot_side.png | 16x16 | procedural (make_feed_blocks.py) | yes | kept original (cut read worse; furniture-2) |
| block/feeding_spot_top.png | 16x16 | procedural (make_feed_blocks.py) | yes | kept original (cut read worse; furniture-2) |
| block/filth_animal_filth_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_animal_filth_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_animal_filth_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_animal_filth_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_animal_filth_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_ash_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_ash_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_ash_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_ash_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_ash_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_bile_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_bile_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_bile_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_bile_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_bile_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_blood_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_dirt_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_dirt_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_dirt_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_dirt_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_dirt_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_fuel_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_fuel_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_fuel_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_fuel_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_fuel_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_insect_blood_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_insect_blood_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_insect_blood_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_insect_blood_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_insect_blood_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_rock_rubble_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_rock_rubble_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_rock_rubble_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_rock_rubble_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_rock_rubble_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_rubble_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_rubble_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_rubble_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_rubble_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_rubble_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_sand_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_sand_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_sand_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_sand_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_sand_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_slime_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_slime_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_slime_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_slime_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_slime_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_trash_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_trash_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_trash_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_trash_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_trash_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_vomit_1.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_vomit_2.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_vomit_3.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_vomit_4.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/filth_vomit_5.png | 16x16 | procedural (make_filth.py) | yes | pending (filth) |
| block/fireplace_ash_log.png | 16x16 | procedural (make_fireplace.py) | yes | kept original (cut read worse; furniture-2) |
| block/fireplace_front.png | 16x16 | procedural (make_fireplace.py) | yes | kept original (cut read worse; furniture-2) |
| block/fireplace_side.png | 16x16 | procedural (make_fireplace.py) | yes | kept original (cut read worse; furniture-2) |
| block/fireplace_soot.png | 16x16 | procedural (make_fireplace.py) | yes | kept original (cut read worse; furniture-1) |
| block/fireplace_top.png | 16x16 | procedural (make_fireplace.py) | yes | kept original (cut read worse; furniture-2) |
| block/food_trough_gruel.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/food_trough_side.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/furniture_pieces.png | 16x16 | procedural (make_blocks.py) | no | model UVs sample positioned features (swatches, tools, drawers) of this texture |
| block/furniture_wood.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/game_of_ur_board.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/gold_cable_1x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/gold_cable_2x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/gold_cable_4x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/gold_wire_1x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/gold_wire_2x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/gold_wire_4x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/grave_earth.png | 16x16 | procedural (make_corpse_blocks.py) | yes | done (furniture-1) |
| block/hoopstone.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/horseshoe_pin.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/horseshoe_pit.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/hut_gatehouse_bell.png | 16x16 | procedural (make_art_batch.py) | yes | kept original (cut read worse; furniture-2) |
| block/hut_stable_saddle.png | 16x16 | procedural (make_art_batch.py) | yes | kept original (cut read worse; furniture-2) |
| block/ice_box_frost.png | 16x16 | procedural (make_icebox.py) | yes | kept original (cut read worse; decor-items) |
| block/ice_box_metal.png | 16x16 | procedural (make_icebox.py) | yes | kept original (cut read worse; decor-items) |
| block/ice_box_wood.png | 16x16 | procedural (make_icebox.py) | yes | kept original (cut read worse; decor-items) |
| block/minecolonies/block_dyer.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/block_fisher.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/blockalchemist.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/blockcook.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/blockcook_utensils.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/blockhutmixer.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/blockhutstorages.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/blockimplements.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/blockkitchen.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/blocklibraryparts.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/blockstonesmelter.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/blocktavern.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/barrackstextures.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/blockhuttownhallbook.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/booktexture_black.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/booktexture_blue.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/booktexture_brown.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/booktexture_green.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/booktexture_lime.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/booktexture_purple.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/booktexture_red.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/booktexture_warehouse.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/miners_hut_map.png | 16x16 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/paper_1.png | 16x16 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/books/paper_2.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/campfire_top_on.png | 16x48 | MineColonies copy | no | third-party MineColonies art; animated mcmeta strip |
| block/minecolonies/liquid/liq1.png | 16x512 | MineColonies copy | no | third-party MineColonies art; animated mcmeta strip |
| block/minecolonies/liquid/liq3.png | 16x512 | MineColonies copy | no | third-party MineColonies art; animated mcmeta strip |
| block/minecolonies/liquid/potionwater_still.png | 16x512 | MineColonies copy | no | third-party MineColonies art; animated mcmeta strip |
| block/minecolonies/mesh.png | 16x16 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/postbox.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/sack-small.png | 16x16 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/table_base02.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/table_cloth_black.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/table_cloth_green.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/table_cloth_purple.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/table_cloth_red.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/table_cloth_white.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/minecolonies/tables_herders.png | 32x32 | MineColonies copy | no | third-party MineColonies art |
| block/placed_part_arm_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_arm_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_ear_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_eye_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_finger_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_foot_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_hand_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_heart_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_jaw_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_kidney_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_leg_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_liver_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_lung_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_nose_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_stomach_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_fresh_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_fresh_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_fresh_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_fresh_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_raw_fresh.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_raw_fresh_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_raw_rotten.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_raw_rotten_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_raw_stale.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_raw_stale_f.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_rotten_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_rotten_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_rotten_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_rotten_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_stale_f_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_stale_f_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_stale_side.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/placed_part_toe_stale_top.png | 16x16 | procedural (make_part_blocks.py) | no | UV-packed composite of several model faces per 16x16, derived from the part colours; a sprite cell cannot keep the layout |
| block/poker_table_top.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/prison_iron.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/prison_wood.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/prisoner_blanket.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/prisoner_mattress.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/raid_alarm_light_off.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/raid_alarm_light_on.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-4) |
| block/rf_converter_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/rf_converter_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-3) |
| block/rf_converter_top.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-3) |
| block/rice_stage0.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/rice_stage1.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/rice_stage2.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/rice_stage3.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/sculptors_table_block.png | 16x16 | procedural (make_sculptures.py) | yes | kept original (cut read worse; decor-items) |
| block/sculptors_table_tool.png | 16x16 | procedural (make_sculptures.py) | yes | kept original (cut read worse; decor-items) |
| block/sculptors_table_top.png | 16x16 | procedural (make_sculptures.py) | yes | kept original (cut read worse; decor-items) |
| block/sculptors_table_wood.png | 16x16 | procedural (make_sculptures.py) | yes | kept original (cut read worse; decor-items) |
| block/sculpture_dark.png | 16x16 | procedural (make_sculptures.py) | yes | kept original (cut read worse; decor-items) |
| block/sculpture_figure.png | 16x16 | procedural (make_sculptures.py) | yes | kept original (cut read worse; decor-items) |
| block/sculpture_plinth.png | 16x16 | procedural (make_sculptures.py) | yes | kept original (cut read worse; decor-items) |
| block/shingles.png | 16x16 | procedural (make_blocks.py) | yes | pending (items-2) |
| block/solar_panel_ulv_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-3) |
| block/solar_panel_ulv_top.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-3) |
| block/soybean_stage0.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/soybean_stage1.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/soybean_stage2.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/soybean_stage3.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/steam_turbine_lv_front.png | 16x16 | hand/script-made (no tool in repo) | yes | kept original (cut read worse; power-3) |
| block/steam_turbine_lv_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-3) |
| block/steam_turbine_lv_top.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-3) |
| block/sterile_tile.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-4) |
| block/strawberry_stage0.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/strawberry_stage1.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/strawberry_stage2.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/strawberry_stage3.png | 16x16 | procedural (make_crops.py) | yes | pending (crops) |
| block/timber_frame.png | 16x16 | procedural (make_blocks.py) | yes | kept original (cut read worse; furniture-1) |
| block/tin_cable_1x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/tin_cable_2x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/tin_cable_4x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/tin_wire_1x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/tin_wire_2x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/tin_wire_4x.png | 16x16 | hand/script-made (no tool in repo) | no | power: provided by other mods |
| block/transformer_lv_mv_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/transformer_lv_mv_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/transformer_mv_hv_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/transformer_mv_hv_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/transformer_top.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/transformer_ulv_lv_front.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/transformer_ulv_lv_side.png | 16x16 | hand/script-made (no tool in repo) | yes | done (power-2) |
| block/vomit.png | 16x16 | hand/script-made (no tool in repo) | yes | pending (filth) |
| block/warden_desk_front.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/warden_desk_top.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| block/warden_ledger.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| entity/citizen/art_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/art_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/art_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/art_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/art_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/art_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/art_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/art_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/build_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/build_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/build_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/build_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/build_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/build_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/build_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/build_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/clean_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/clean_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/clean_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/clean_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/clean_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/clean_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/clean_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/clean_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/cook_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/cook_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/cook_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/cook_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/cook_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/cook_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/cook_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/cook_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/craft_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/craft_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/craft_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/craft_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/craft_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/craft_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/craft_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/craft_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/doctor_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/doctor_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/doctor_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/doctor_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/doctor_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/doctor_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/doctor_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/doctor_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/farm_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/farm_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/farm_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/farm_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/farm_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/farm_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/farm_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/farm_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/firefight_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/firefight_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/firefight_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/firefight_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/firefight_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/firefight_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/firefight_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/firefight_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/fish_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/fish_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/fish_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/fish_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/fish_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/fish_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/fish_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/fish_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/garment_cap.png | 64x64 | procedural (make_garment_layers.py) | no | clothing, redone in #200 |
| entity/citizen/garment_duster.png | 64x64 | procedural (make_garment_layers.py) | no | clothing, redone in #200 |
| entity/citizen/garment_hat.png | 64x64 | procedural (make_garment_layers.py) | no | clothing, redone in #200 |
| entity/citizen/garment_jacket.png | 64x64 | procedural (make_garment_layers.py) | no | clothing, redone in #200 |
| entity/citizen/garment_parka.png | 64x64 | procedural (make_garment_layers.py) | no | clothing, redone in #200 |
| entity/citizen/garment_shirt.png | 64x64 | procedural (make_garment_layers.py) | no | clothing, redone in #200 |
| entity/citizen/garment_thermals.png | 64x64 | procedural (make_garment_layers.py) | no | clothing, redone in #200 |
| entity/citizen/garment_trousers.png | 64x64 | procedural (make_garment_layers.py) | no | clothing, redone in #200 |
| entity/citizen/guard_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/guard_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/guard_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/guard_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/guard_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/guard_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/guard_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/guard_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/haul_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/haul_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/haul_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/haul_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/haul_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/haul_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/haul_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/haul_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/hunt_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/hunt_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/hunt_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/hunt_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/hunt_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/hunt_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/hunt_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/hunt_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/limbs.png | 64x64 | procedural (make_limbs.py) | no | entity UV sheet for the model, not a sprite |
| entity/citizen/limbs_glow.png | 64x64 | procedural (make_limbs.py) | no | entity UV sheet for the model, not a sprite |
| entity/citizen/limbs_gore.png | 64x64 | procedural (make_limbs.py) | no | entity UV sheet for the model, not a sprite |
| entity/citizen/lumber_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/lumber_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/lumber_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/lumber_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/lumber_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/lumber_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/lumber_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/lumber_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/mine_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/mine_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/mine_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/mine_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/mine_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/mine_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/mine_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/mine_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female2_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female2_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female2_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female2_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female3_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female3_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female3_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_female3_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male2_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male2_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male2_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male2_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male3_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male3_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male3_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/none_male3_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/operate_female1_a.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/operate_female1_b.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/operate_female1_d.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/operate_female1_w.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/operate_male1_a.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/operate_male1_b.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/operate_male1_d.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/operate_male1_w.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/rage_eyes.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/ranch_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/ranch_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/ranch_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/ranch_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/ranch_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/ranch_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/ranch_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/ranch_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female1_a.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female1_b.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female1_d.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female1_w.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female2_a.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female2_b.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female2_d.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female2_w.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female3_a.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female3_b.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female3_d.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_female3_w.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male1_a.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male1_b.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male1_d.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male1_w.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male2_a.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male2_b.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male2_d.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male2_w.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male3_a.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male3_b.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male3_d.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/research_male3_w.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/smith_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/smith_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/smith_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/smith_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/smith_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/smith_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/smith_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/smith_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/tailor_female1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/tailor_female1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/tailor_female1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/tailor_female1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/tailor_male1_a.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/tailor_male1_b.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/tailor_male1_d.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/tailor_male1_w.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/citizen/underwear_female_a.png | 128x64 | procedural (make_underwear.py) | no | clothing, redone in #200 |
| entity/citizen/underwear_female_b.png | 128x64 | procedural (make_underwear.py) | no | clothing, redone in #200 |
| entity/citizen/underwear_female_d.png | 128x64 | procedural (make_underwear.py) | no | clothing, redone in #200 |
| entity/citizen/underwear_female_w.png | 128x64 | procedural (make_underwear.py) | no | clothing, redone in #200 |
| entity/citizen/underwear_male_a.png | 128x64 | procedural (make_underwear.py) | no | clothing, redone in #200 |
| entity/citizen/underwear_male_b.png | 128x64 | procedural (make_underwear.py) | no | clothing, redone in #200 |
| entity/citizen/underwear_male_d.png | 128x64 | procedural (make_underwear.py) | no | clothing, redone in #200 |
| entity/citizen/underwear_male_w.png | 128x64 | procedural (make_underwear.py) | no | clothing, redone in #200 |
| entity/equipment/humanoid/pirate.png | 64x32 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| entity/equipment/humanoid/pirate2.png | 64x32 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| entity/equipment/humanoid/prisoner_uniform.png | 64x32 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| entity/equipment/humanoid_leggings/pirate.png | 64x32 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| entity/equipment/humanoid_leggings/pirate2.png | 64x32 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| entity/equipment/humanoid_leggings/prisoner_uniform.png | 64x32 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| entity/raiders/amazon.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/amazon_chief.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/amazon_spearman.png | 128x128 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/archer_mummy.png | 64x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/barbarian1.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/barbarianchief1.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/mummy.png | 64x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/norsemen_archer1.png | 124x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/norsemen_archer2.png | 124x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/norsemen_chief.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/norsemen_shieldmaiden1.png | 124x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/norsemen_shieldmaiden2.png | 124x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pharao.png | 128x64 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate1.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate2.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate3.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate4.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate5.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate6.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate7.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate8.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate_nude1.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate_nude2.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate_nude3.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| entity/raiders/pirate_nude4.png | 64x32 | MineColonies copy | no | third-party MineColonies art (UV skin) |
| gui/window/bookmark_medium_ribbon_01.png | 104x14 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/bookmark_medium_ribbon_02.png | 104x14 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/bookmark_medium_ribbon_03.png | 104x14 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/bookmark_medium_ribbon_04.png | 104x14 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/bookmark_medium_ribbon_05.png | 104x14 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/bookmark_medium_ribbon_06.png | 104x14 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/bookmark_short_ribbon_01.png | 31x14 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/bookmark_short_ribbon_02.png | 31x14 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/bookmark_short_ribbon_03.png | 31x15 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/bookmark_short_ribbon_04.png | 31x14 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/bookmark_short_ribbon_05.png | 31x14 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/bookmark_short_ribbon_06.png | 31x14 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_large.png | 169x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_large_disabled.png | 169x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_medium.png | 86x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_medium_disabled.png | 86x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_medium_large.png | 129x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_medium_large_disabled.png | 129x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_mini.png | 14x15 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_mini_disabled.png | 14x15 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_quite_small.png | 44x16 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_quite_small_disabled.png | 44x16 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_small.png | 64x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_small_disabled.png | 64x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_very_small.png | 29x16 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_button_very_small_disabled.png | 29x15 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_paper_wide2.png | 400x244 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_sketch_center.png | 154x15 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_sketch_left.png | 6x15 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/builder_sketch_right.png | 6x15 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/family.png | 20x20 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/green_icon.png | 24x24 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/happiness.png | 20x20 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/happy_icon.png | 16x16 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/icon_check.png | 16x16 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/icon_start.png | 16x16 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/info.png | 20x20 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/inventory.png | 20x20 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/locked_icon_light_gray.png | 32x32 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/main.png | 20x20 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/red_icon.png | 24x24 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/red_wax_actions.png | 17x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/red_wax_citizens.png | 17x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/red_wax_home.png | 17x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/red_wax_information.png | 17x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/red_wax_permissions.png | 17x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/red_wax_work.png | 17x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/red_wax_work_orders.png | 17x17 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/requests.png | 20x20 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/research_button_medium_blue.png | 175x21 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/research_button_medium_light_gray.png | 175x21 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/research_button_medium_light_green.png | 175x21 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/satisfied_icon.png | 16x16 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/settings.png | 20x20 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/stats.png | 20x20 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/tab_left_side1.png | 32x26 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/tab_left_side2.png | 32x26 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/tab_left_side3.png | 32x26 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/tab_left_side4.png | 32x26 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/townhall_book.png | 374x243 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/unhappy_icon.png | 16x16 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/unsatisfied_icon.png | 16x16 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| gui/window/workers.png | 20x20 | MineColonies copy (import_window_ui.py) | no | third-party MineColonies UI art |
| icons/research/childgrowth1.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/childgrowth2.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/childgrowth3.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/childgrowth4.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/childgrowth5.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/happy1.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/happy2.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/happy3.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/happy4.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/happy5.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/hp1.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/hp2.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/hp3.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/hp4.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/hp5.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/hp6.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/regeneration1.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/regeneration2.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/regeneration3.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/regeneration4.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/regeneration5.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/saturation1.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/saturation2.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/saturation3.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/saturation4.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/saturation5.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/speed1.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/speed2.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/speed3.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/speed4.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/xpgain1.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/xpgain2.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/xpgain3.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/xpgain4.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| icons/research/xpgain5.png | 32x32 | MineColonies copy (import_research.py) | no | third-party MineColonies art |
| item/advanced_bionic_arm.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/advanced_bionic_arm_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/advanced_bionic_eye.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/advanced_bionic_eye_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/advanced_bionic_leg.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/advanced_bionic_leg_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/advanced_medicine.png | 16x16 | procedural (make_medicine_items.py) | yes | pending (items) |
| item/battery_hv.png | 16x16 | hand/script-made (no tool in repo) | yes | pending (items) |
| item/battery_lv.png | 16x16 | hand/script-made (no tool in repo) | yes | pending (items) |
| item/battery_mv.png | 16x16 | hand/script-made (no tool in repo) | yes | pending (items) |
| item/battery_ulv.png | 16x16 | hand/script-made (no tool in repo) | yes | pending (items) |
| item/bionic_arm.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/bionic_arm_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/bionic_ear.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/bionic_ear_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/bionic_eye.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/bionic_eye_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/bionic_heart.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/bionic_heart_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/bionic_leg.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/bionic_leg_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/bionic_spine.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/bionic_spine_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/bionic_stomach.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/bionic_stomach_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/chief_sword.png | 16x16 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| item/cloth_bolt.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/cloth_cap.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/cloth_duster.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/cloth_hat.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/cloth_jacket.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/cloth_parka.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/cloth_shirt.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/cloth_thermals.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/cloth_trousers.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/cochlear_implant.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/cochlear_implant_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/colonist_body.png | 16x16 | procedural (make_body_items.py) | yes | pending (items) |
| item/corn.png | 16x16 | procedural (make_crops.py) | yes | pending (items) |
| item/corn_seeds.png | 16x16 | procedural (make_crops.py) | yes | pending (items) |
| item/guano.png | — | vanilla placeholder (minecraft:item/brown_dye) | yes | pending (items-2) |
| item/herbal_medicine.png | 16x16 | procedural (make_medicine_items.py) | yes | pending (items) |
| item/hive_jelly.png | — | vanilla placeholder (minecraft:item/honeycomb) | yes | pending (items-2) |
| item/hut_remove.png | 16x16 | procedural (make_hut_icons.py) | yes | pending (items) |
| item/hut_repair.png | 16x16 | procedural (make_hut_icons.py) | yes | pending (items) |
| item/jade.png | 16x16 | procedural (make_ores.py) | yes | pending (items-2) |
| item/leather_cap.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/leather_duster.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/leather_hat.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/leather_jacket.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/leather_parka.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/leather_shirt.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/leather_thermals.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/leather_trousers.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/lighting_tool.png | 16x16 | hand/script-made (no tool in repo) | yes | pending (items) |
| item/medicine.png | 16x16 | procedural (make_medicine_items.py) | yes | pending (items) |
| item/multimeter.png | 16x16 | hand/script-made (no tool in repo) | yes | pending (items) |
| item/part_arm.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_arm_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_ear.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_ear_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_eye.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_eye_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_finger.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_finger_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_foot.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_foot_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_hand.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_hand_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_heart.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_heart_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_jaw.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_jaw_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_kidney.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_kidney_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_leg.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_leg_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_liver.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_liver_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_lung.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_lung_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_nose.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_nose_clean.png | 16x16 | procedural (make_part_icons.py set) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_stomach.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_stomach_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/part_toe.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/part_toe_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/peg_leg.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/pharaoh_scepter.png | 16x16 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| item/pirate_boots.png | 16x16 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| item/pirate_cap.png | 16x16 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| item/pirate_chest.png | 16x16 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| item/pirate_hat.png | 16x16 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| item/pirate_leggins.png | 16x16 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| item/pirate_legs.png | 16x16 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| item/pirate_shoes.png | 16x16 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| item/pirate_top.png | 16x16 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| item/plasteel.png | 16x16 | procedural (make_ores.py) | yes | pending (items-2) |
| item/prisoner_trousers.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/prisoner_tunic.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/relic_arm.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/relic_arm_clean.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/relic_eye.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/relic_eye_clean.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/relic_leg.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/relic_leg_clean.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/revival_serum.png | 16x16 | hand/script-made (no tool in repo) | yes | pending (items) |
| item/rice.png | 16x16 | procedural (make_crops.py) | yes | kept original (cut read worse; decor-items) |
| item/rice_bowl.png | 16x16 | procedural (make_art_batch.py) | yes | kept original (cut read worse; decor-items) |
| item/rice_seeds.png | 16x16 | procedural (make_crops.py) | yes | kept original (cut read worse; decor-items) |
| item/roasted_corn.png | 16x16 | procedural (make_crops.py) | yes | kept original (cut read worse; decor-items) |
| item/scimitar.png | 16x16 | MineColonies copy (import_raiders.py) | no | third-party MineColonies art |
| item/silver.png | 16x16 | procedural (make_ores.py) | yes | pending (items-2) |
| item/simple_prosthetic_arm.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/simple_prosthetic_arm_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/simple_prosthetic_leg.png | 16x16 | procedural (make_part_icons.py) | no | owner rejected the Higgsfield part icons; hand-finished set gated by check_part_icons.py (specs/ART-part-icons.md) |
| item/simple_prosthetic_leg_clean.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/soybean.png | 16x16 | procedural (make_crops.py) | yes | kept original (cut read worse; decor-items) |
| item/soybean_seeds.png | 16x16 | procedural (make_crops.py) | yes | kept original (cut read worse; decor-items) |
| item/soybean_stew.png | 16x16 | procedural (make_crops.py) | yes | pending (items-2) |
| item/steel.png | 16x16 | procedural (make_ores.py) | yes | pending (items-2) |
| item/stranger_body.png | 16x16 | procedural (make_body_items.py) | yes | pending (items) |
| item/strawberry.png | 16x16 | procedural (make_crops.py) | yes | pending (items-2) |
| item/strawberry_seeds.png | 16x16 | procedural (make_crops.py) | yes | pending (items-2) |
| item/uranium.png | 16x16 | procedural (make_ores.py) | yes | pending (items-2) |
| item/volatile_oil.png | — | vanilla placeholder (minecraft:item/honey_bottle) | yes | pending (items-2) |
| item/wooden_hand.png | 16x16 | Higgsfield (ai_textures.py) | no | already Higgsfield |
| item/wool_cap.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/wool_duster.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/wool_hat.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/wool_jacket.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/wool_parka.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/wool_shirt.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/wool_thermals.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| item/wool_trousers.png | 16x16 | procedural (make_garments.py) | no | clothing, redone in #200 |
| style/acacia.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/ancientathens.png | 800x800 | style pack icon copy | no | third-party style pack icon |
| style/birch.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/caledonia.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/cavern.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/colonial.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/darkoak.png | 480x480 | style pack icon copy | no | third-party style pack icon |
| style/fortress.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/incan.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/jungle.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/lostcity.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/medievalbirch.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/medievaldarkoak.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/medievaloak.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/medievalspruce.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/nordic.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/original.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/pagoda.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/sandstone.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/shire.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/spacewars.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/truedwarven.png | 400x400 | style pack icon copy | no | third-party style pack icon |
| style/warped.png | 400x400 | style pack icon copy | no | third-party style pack icon |
