# ART-part-icons: item icons for the 14 natural body parts and the 15 prosthetics/bionics (gore set + censored set)

Rows: FEATURES 65 (visible parts) and BN2 art direction. Research: `specs/research/D-apparel-visuals.md` section 7. Rewritten 2026-12-06 on main 38dd0215 after the owner rejected the first set.

## Owner verdict and the new rule (supersedes the 2026-12-06 "no gore" icon direction)

Verdict on `art/higgsfield/parts-preview.png`, `parts-sheet-1.png`, `bionics-sheet-1.png`: all 27 case icons are the same sealed box; the only difference is a 1-3 px mark on the lid, unreadable in a hotbar or chest; at 16x16 the heart reads as a "Y", the triangle as a "T". The "no-gore art direction" was wrong: **GORE is ON by default** (`specs/GORE-setting.md`).

**Rule.**
a. **Gore ON (default): every part has its own clear silhouette in a vanilla item style** (like rotten flesh, raw beef, a spider eye). The silhouette is the identity; a mark on a lid is never the identity. Full list: table in "Part list".
b. **Bionics: the same silhouettes in steel**, with the blue power light, and gold trim for the top tier (advanced). The peg leg and the wooden hand stay as they are (one icon, both modes).
c. **Gore OFF: the current sealed cases become the censored set.** The GORE setting switches between the two sets, client-side (section "Switching").
d. **Final icons are exactly 16x16, crisp and readable, hand-finished wherever downscaling smears.** Pixel rows in a script (like `tools/make_limbs.py`) are the baseline and the last word on every pixel. Higgsfield (GPT Image 2) may be used for **references or per-part sheets wherever that gives a better result than pure hand-drawing**, within a **budget of up to 150 credits** (owner correction 2026-12-06: the earlier 42-credit cap was not real; 7 credits per GPT Image 2 High 2K job, so up to 21 jobs). Shrinking a whole AI sheet to 16x16 smeared the details, so an AI result is never shipped as a plain downscale: it is cut per part, reduced with the palette and outline rules below, and **every pixel is checked and hand-fixed** (a `fix_<id>()` helper per icon).
e. Acceptance is the contact sheet and the readability check at the end.

## What exists (checked on 38dd0215)

* 29 items registered: 14 natural from `body::NATURAL_KINDS` (`Kind::natural_item()`, ids `foundry_settlements:part_<kind>`), 15 from `bionics::DEFS`. Item definition `assets/foundry_settlements/items/<id>.json` = `minecraft:model`; model `models/item/<id>.json` = `minecraft:item/generated`, `layer0 = foundry_settlements:item/<id>`.
* `textures/item/*.png` exist for all 29 (the rejected sealed cases, from `tools/ai_textures.py`). They are **kept as the censored set** (renamed, see "Files"). `tools/check_part_icons.py` and `tests/part_icon_assets.rs` check them (colour families, blue light, gold).
* No `Kind::Nose` exists and `FEATURES.md` row 81 mentions a nose: there is **no nose item and no nose body part** in the code. Nose is a reserved row in the table (not counted); add it only if a `Kind::Nose` lands. Head, brain, torso and spine have no natural item (`natural_item()` is `None`); spine exists only as `bionic_spine`.

## Part list (29 items; every one hand-finished)

Palette names are in "Palette". Silhouette bounding boxes are the planned pixel extents (w x h) inside the 16x16; each must stay unique (readability check). Gore OFF column = the censored case (existing texture, today's design); `-` = same icon in both modes.

| # | id | Gore-ON shape (vanilla-item style, 1 px dark outline) | Colours | Gore-OFF case |
|---|---|---|---|---|
| 1 | part_heart | plump heart, two lobes on top, point down-left, one short vessel stub top-right, a lit highlight pixel pair top-left; 12x12 | muscle red `#B4443C`, dark `#7A1E1E`, vessel `#5A6AA8` stub, highlight `#D8786A` | sand case, heart glyph |
| 2 | part_lung | one tall teardrop lobe, wide at the bottom, a pale tube (trachea) on top that forks in two pixels; 9x14 | pink `#D88A8A`, dark `#A85A60`, tube `#E8D8B8` | sand case, two dots |
| 3 | part_kidney | horizontal bean, notch (hilum) on the lower edge, a thin tube tail down-right; 12x8 | maroon `#7A2E34`, dark `#4E1A22`, highlight `#A8505A` | sand case, two diagonal dots |
| 4 | part_liver | wide flat wedge, flat bottom, sloped top, one small green gallbladder nub bottom-right; 14x8 | liver brown `#6B2A24`, dark `#40160F`, nub `#5A7A3A` | sand case, triangle |
| 5 | part_stomach | curved J-shaped sack, short tube stub up-left, narrower tube right, folded dark line across the belly; 12x11 | pink-tan `#C9867A`, dark `#8E5048`, tube `#E8D8B8` | sand case, ring |
| 6 | part_eye | round eyeball: white sphere, blue-grey iris with a black pupil, red optic nerve stub bottom-right, two red vein pixels; 10x10 | white `#EFEFE6`, iris `#4A78B0`, pupil `#101018`, nerve `#B4443C` | sage case, ring and dot |
| 7 | part_ear | C-shaped ear with an inner curl, torn straight-cut base at the bottom with one dark red pixel; 8x12 | skin `#D9A07A`, dark `#A86A48`, cut `#8E2A2A` | sage case, arc |
| 8 | part_jaw | horseshoe lower jaw: bone-white teeth row on top, flesh-red gum line under it, a pale bone hinge at both ends; 14x8 | teeth `#EFE8D4`, gum `#B4443C`, bone `#CFC6A8`, skin `#D9A07A` | brown case, U |
| 9 | part_arm | diagonal whole arm, shoulder cut end bottom-left (flesh red with a bone-white dot), elbow bend, small fist at top-right; 14x14 | skin `#D9A07A`, dark `#A86A48`, cut `#B4443C`, bone `#EFE8D4` | brown case, L |
| 10 | part_hand | upright open hand, four finger bumps and a thumb, wrist cut at the bottom with a bone dot; 11x13 | skin as arm, cut and bone as arm | brown case, four dots |
| 11 | part_leg | thick vertical leg, knee bump on the right, foot sticking right at the bottom, hip cut end on top (red, bone dot); 9x15 | skin as arm | brown case, vertical bar |
| 12 | part_foot | side-view foot: heel left, five toe bumps right, ankle cut stub top-left (red, bone dot); 13x9 | skin as arm | brown case, horizontal bar |
| 13 | part_finger | one thin pale finger, a nail pixel pair at the tip, cut base red with a bone dot; 4x10 | skin as arm, nail `#EFD8C8` | brown case, dot |
| 14 | part_toe | one squat toe, nail at the front, cut base; 6x6 | skin as arm | brown case, square |
| - | (reserved) part_nose | triangular nose, two nostril pixels, cut base; 8x9. **Only if `Kind::Nose` is added**; not in the 29. | skin as arm | brown case, dot |
| 15 | peg_leg | **unchanged**: wooden rod, flat foot cap (existing icon, both modes) | wood `#A87B4A` / `#7A5632` | - |
| 16 | wooden_hand | **unchanged**: wooden rod with a square block end (both modes) | wood | - |
| 17 | simple_prosthetic_arm | arm silhouette (#9) in plain iron with two leather straps (elbow, wrist), fist as a block; no light | iron `#8E9096`, dark `#4A4F5A`, leather `#7A5230` | steel case, L |
| 18 | simple_prosthetic_leg | leg silhouette (#11) in iron, leather strap at the knee, boxy foot; no light | as #17 | steel case, vertical bar |
| 19 | cochlear_implant | ear silhouette (#7) in iron, a round steel plate on the inner curl, a copper wire pixel; no light | iron as #17, copper `#C77C48` | steel case, arc |
| 20 | bionic_arm | arm silhouette in steel, segment seams, a **blue light** pair at the wrist | steel `#8A929B` / `#B4BCC4`, dark `#3A3D45`, light `#4FA3FF` | steel case, L, blue light |
| 21 | bionic_leg | leg silhouette in steel, seams, blue light at the knee | as #20 | steel case, bar, blue light |
| 22 | bionic_eye | eyeball silhouette in steel: steel ring, **blue** lens with a black pupil pixel, cable stub bottom-right | as #20 | steel case, ring and dot, blue light |
| 23 | bionic_ear | ear silhouette in steel, a blue light dot in the curl | as #20 | steel case, arc, blue light |
| 24 | bionic_spine | vertical chain of five steel vertebra blocks with a slight S curve, one blue light on the middle block; 5x15 (the one silhouette without a natural twin) | as #20 | steel case, three dots, blue light |
| 25 | bionic_heart | heart silhouette in steel, two short pipe stubs on top, blue light in the lobe | as #20 | steel case, heart, blue light |
| 26 | bionic_stomach | stomach silhouette in steel with a rivet row, blue light | as #20 | steel case, ring, blue light |
| 27 | advanced_bionic_arm | bionic arm in darker steel, **gold trim** along the outline highlights and at the wrist, two blue lights | graphite `#4A4F5A` / `#6A707C`, gold `#D8B04A`, light `#4FA3FF` | gold-edged steel case, L, blue light |
| 28 | advanced_bionic_leg | bionic leg, same trim | as #27 | gold-edged case, bar |
| 29 | advanced_bionic_eye | bionic eye, gold ring, blue lens | as #27 | gold-edged case, ring and dot |

Rows 1-14 + 17-29 = 27 icons that differ per mode (the owner's "27"); rows 15-16 are shared. Totals: **29 items, 27 x 2 + 2 = 56 PNG files** (see "Files").

Class rules (so the sheet reads as a family): organs and senses are glossy (one `highlight` pixel pair top-left); limbs use the skin tone and always a red cut end with a bone-white dot where severed; bionics never show flesh red, skin or bone; blue light = exactly 2 px (`#4FA3FF`, plus its darker `#2A6FC0` shadow pixel); gold only on advanced.

## Art rules (exactly 16x16, crisp, hand-finished)

* Size **exactly 16x16 RGBA, alpha in {0, 255}** (no AA, no half-alpha), finished pixel by pixel in the generator (string grid or a per-icon fix helper); a bigger image is never just scaled down.
* **1 px dark outline** on every opaque edge: `#2a2018` for flesh and wood, `#23262c` for steel; an inner dark pixel line is allowed but the outline always wins.
* **Light from the top-left**: highlight on the top and left edges, shade on the bottom and right (1 darker band, 1 px); every fill has at most 3 tones (light, base, dark) plus the accents above.
* **Palette: <= 12 distinct colours per icon** (after any AI reduction: quantise to the master palette, then hand-fix) (outline, 3 body tones, up to 4 accents, cut red/bone for limbs); one shared master palette in the script (the colours in the table); no pixel outside it. Colours must stay inside the vanilla item range (muted, no neon; the only saturated pixel is the blue light).
* Silhouette first: the outline mask alone must say what it is at 1x; draw the mask, then fill. Keep >= 1 px transparent margin where possible; fill 70-90 percent of the 14x14 inner area for organs, thin parts (finger, toe, spine) may be smaller.
* Gore-ON gore is **vanilla-level**, like rotten flesh: raw red, a bone dot at a cut, no gore chunks, no drips, no text. (Do not exceed the look of `rotten_flesh`/`beef`.)
* Every icon must be told apart **at 1x in a hotbar mock-up** (see acceptance). If two icons are confusable, redraw the lesser one (change the silhouette, not the colour only).

## Switching (client-side) and where it hooks in

Two icon sets per item (`<id>` = gore ON, `<id>_clean` = gore OFF), chosen **on the client** from the GORE setting. The server never reads it; nothing is stored in the item or on the wire (multiplayer: each player sees their own set, same as `GORE-setting.md` section 2).

* **Setting.** `register_setting` key `gore` (default true), read with `ConfigClientHost::setting_bool("gore").unwrap_or(true)` through `engine/gore_client.rs::gore(host)` (spec `GORE-setting.md` sections 2 and 4; not yet in the code on 38dd0215).
* **Selection by a mod item-model property** (the same API AE2 uses for its meteorite compass in `ae2-fork/src/lib.rs`: `register_range_select_item_model_property` + `item_model_range_property(host: &dyn ClientHost, event)`; MISSING-APIS.md marks it Covered on ba1f24e and main). In `src/engine/mod.rs` `register`/handlers (marked block, shared with the GORE hunk): push property id `foundry_settlements:gore` in `register_range_select_item_model_property`; in `item_model_range_property`, when `event.property == "foundry_settlements:gore"` set `event.value = if gore_client::gore(host) == GoreMode::On { 1.0 } else { 0.0 }`.
* **Item definitions** (generated by `tools/make_part_icons.py`, for the 27 mode-split items): `assets/foundry_settlements/items/<id>.json` becomes
  `{"model": {"type": "minecraft:range_dispatch", "property": "foundry_settlements:gore", "fallback": {"type": "minecraft:model", "model": "foundry_settlements:item/<id>_clean"}, "entries": [{"threshold": 0.5, "model": {"type": "minecraft:model", "model": "foundry_settlements:item/<id>"}}]}}`.
  Value 1.0 (ON) takes the entry, 0.0 (OFF) the fallback. If the property cannot be read the host's default value is 0.0, which would show the censored set: the handler therefore returns 1.0 whenever the setting is missing (default ON).
* `models/item/<id>.json` (gore) and `models/item/<id>_clean.json` (censored), both `minecraft:item/generated` with `layer0` `foundry_settlements:item/<id>` / `..._clean`. `peg_leg` and `wooden_hand` keep their single `minecraft:model` definition.
* `setting_changed("foundry_settlements", "gore")` (client hook): clear the `gore_client` cache; the property is evaluated per item render so hotbar, chest, JEI and surgery screens update on the next frame. **PC test** (step I1) confirms no restart or resource reload is needed; if the host caches item model results, call the client reload listener (`client_reload.rs`) from the same handler.
* **Fallback if the property API is missing in the Foundry build:** `GORE-setting.md` section 3 texture swap: ship both textures and let the `setting_changed` handler overwrite the sprite `item/<id>` through `client/dynamic_texture.rs` with the `<id>_clean` pixels. **Last resort (owner decision):** ship the gore set only.

## Files

* Gore set (default): `assets/foundry_settlements/textures/item/<id>.png` for the 27 split items (the 29 ids minus the two wooden rods): hand-drawn, or AI-sourced per part and hand-finished (see `SOURCES`).
* Censored set: the **existing** PNGs are renamed to `textures/item/<id>_clean.png` (27 files, content unchanged; `tools/ai_textures.py` `parts()`/`bionics()` output paths change to `_clean`). `peg_leg.png` and `wooden_hand.png` stay.
* Models: 27 new `models/item/<id>_clean.json`; the 27 `models/item/<id>.json` keep their content; items JSON as above.
* Generator (new, owns the gore pixels and the `SOURCES` table): `tools/make_part_icons.py` (one string grid per icon, master palette, writes the 27 gore PNGs, the item definitions, the `_clean` models and the contact sheets). `tools/ai_textures.py`: only the output-path rename of its parts/bionics functions (kept so the censored set stays reproducible); its Higgsfield sheets stay in `art/higgsfield/` as the censored set's source.
* Higgsfield jobs (optional, **<= 150 credits in total**, GPT Image 2 High 2K 1:1, 7 credits per job): either reference sheets (`art/higgsfield/parts-gore-ref-*.png`, silhouettes and shading to copy) or **per-part sheets** (one big icon per cell, 3x3 or 4x4, flat grey background) that `make_part_icons.py` cuts, reduces to 16x16 with the master palette (`cutout`, `cells`, nearest/box reduction, outline pass) and then hand-finishes. Pick per icon whichever reads better at 1x; the source of each shipped icon (hand or AI-reduced + fixes) is listed in a `SOURCES` table in the script. Every job is logged in `art/higgsfield/PROMPTS.md` (date, sheet, credits, running total; stop at 150). The old rule "re-run only when 3 cells fail" is replaced by this budget; no job without a clear silhouette gap it fixes. Prompt wording for a gore reference or per-part job: "reference sketch sheet, 3x3, big chunky pixel-art silhouettes of vanilla-Minecraft-style item icons (like rotten flesh, raw beef), a raw severed human heart, lung, kidney, liver, stomach, eye, ear, jaw, hand ...; flat grey background; mild, not graphic" (the owner has set gore ON by default; the same jobs may be run again for bionic references).
* `NOTICE`: the existing Higgsfield sentence covers the censored set; **extend it with every new sheet whose pixels (even after hand-fixing) end up in a shipped icon**; sheets used purely as reference are named as reference.
* `tests/part_icon_assets.rs`, `tools/check_part_icons.py`: extended (below).

## Acceptance (the contact sheets and the readability check)

Generated by `tools/make_part_icons.py --sheets` into `art/higgsfield/part-icons-review/` and attached to the PR:

1. `contact-gore-on-1x.png`, `contact-gore-on-4x.png`, `contact-gore-off-1x.png`, `contact-gore-off-4x.png`: all 29 icons in a grid with labels, once 1x and once nearest-neighbour 4x (never smoothed), per mode.
2. `hotbar-gore-on.png`, `hotbar-gore-off.png`, `chest-gore-on.png`, `chest-gore-off.png`: mock-ups at the vanilla GUI scale (hotbar 9 slots on the vanilla hotbar texture, chest 9x3 on the vanilla chest background, icons 1x and a 2x row, then 4x): organs in one hotbar, limbs in another, bionics in a third, the whole set in the chest. A reviewer must be able to name every icon from the 1x mock-up alone.
3. **Readability check (automated, `check_part_icons.py`):** for each mode, the opaque mask of every pair of the 29 icons has IoU < 0.75 (no two share a silhouette; the table's bounding boxes are the plan, the number is the gate); gore ON organs vs the same bionic organ are allowed to share (heart vs bionic_heart is the intended pair, colour tells them apart: mean colour distance > 60).
4. Colour gate (replaces `no_gore_colours` for ON): gore ON may use flesh red and cut red; the **censored set and the two wooden rods keep the old gate** (no pixel with r > 150, g < 70, b < 70). Bionics (both modes) have no flesh-red pixel.
5. Reviewer sign-off in the PR text: "every icon named at 1x; list of any pair judged close and what was changed".

## Data model

None (assets and one client property). Item ids, lang names, recipes unchanged.

## Owned files (exclusive)

- `tools/make_part_icons.py` (new); `tools/check_part_icons.py` (extended); `tools/ai_textures.py` (output-path rename only)
- `assets/foundry_settlements/textures/item/*.png` of the 29 ids (27 gore PNGs new, 27 renamed `_clean`, 2 rods untouched), `models/item/<id>_clean.json` (new), `items/<id>.json` (27 rewritten)
- `art/higgsfield/part-icons-review/` (sheets), `art/higgsfield/PROMPTS.md` (log of reference jobs, if any)
- `src/engine/mod.rs`: **only** the property registration/handler lines for `foundry_settlements:gore` (marked block; shares the GORE-setting hunk, so land after or with it); `tests/part_icon_assets.rs`

Not touched: lang, recipes, garments, any other `.rs`.

## UI / menus

Icons appear wherever the items do: inventory, stockpile screen, surgery/hospital screens, JEI. No new screen; the Gore toggle on Options > Mods (GORE-setting) switches them live.

## Unit tests (`tests/part_icon_assets.rs`, file-level, plus the Python `-I` helper from `check.sh`)

1. `all_icons_exist`: 29 ids hard-coded from `NATURAL_KINDS` and `bionics::DEFS` (integrator adds a Rust test against `body::natural_part_items()` and `bionics::items()`); for the 27 split ids both `<id>.png` and `<id>_clean.png` exist; the two rods have one file.
2. `size_and_alpha`: every PNG 16x16 RGBA, alpha in {0,255}, <= 12 opaque colours (gore) / <= 14 (censored), >= 30 opaque pixels, an outline pixel ring (every opaque pixel adjacent to transparency is dark: luminance < 70).
3. `silhouettes_unique_per_mode`: pairwise IoU < 0.75 within each mode (exempt pairs listed above).
4. `gore_colours`: censored set and rods have no pixel r > 150 && g < 70 && b < 70; bionics (both modes) have none either; gore ON organs/limbs have at least 3 pixels of the cut/flesh red.
5. `bionic_lights_and_gold`: bionic_* and advanced_* (both modes) have 2+ pixels b > 200 && r < 120; simple prosthetics and the implant none; advanced_* have gold-ish pixels (r > 190, g > 150, b < 110) in both modes.
6. `item_definitions`: for the 27 split ids `items/<id>.json` is the `range_dispatch` on `foundry_settlements:gore` with entry threshold 0.5 -> `item/<id>` and fallback `item/<id>_clean`; both model files exist and reference an existing texture; the rods are plain `minecraft:model`.
7. `property_registered`: a source grep that `src/engine/mod.rs` contains `foundry_settlements:gore` in both handlers.

## PC test step (the PC test script, mode `parts`, step I1)

For both modes (toggle on Options > Mods without restart): `/give @s foundry_settlements:<id>` for all 29 ids, put them in a hotbar row and a chest; screenshots `evidence/parts-i1-gore-on.png`, `parts-i1-gore-off.png` (hotbar, chest, inventory) plus a toggle-while-open check. Pass = no missing-texture; the 27 split items change set on the toggle with no restart; all 29 distinguishable at 1x in the hotbar; bionics show blue light, advanced show gold; rods identical in both modes; hover name tooltip unchanged. JEI shows the same set as the hotbar.

## Dependencies

`GORE-setting.md` (setting + `gore_client`; this spec adds the item property), SDK `register_range_select_item_model_property` / `item_model_range_property` (present per MISSING-APIS.md; consuming session confirms against Foundry's pinned base before any upload request). Feeds BN2 surgery screens; independent of the apparel specs. The model-side drawing of missing parts is `BN2-model.md` (which already covers both gore modes).
