# APV-textures: the 8 greyscale garment layer textures and their equipment assets

> **SUPERSEDED where it differs (REVIEW 2026-12-06).** Merged implementation: 8 greyscale textures at `assets/foundry_settlements/textures/entity/citizen/garment_<kind>.png`, **64x64** (not 64x32), referenced by the citizen model code (`garment_sprite`); there are **no** `equipment/garment_*.json` assets and no `entity/equipment/humanoid*/garment_*.png` copies (16 PNGs), and no dye tag. Tests in this spec about 64x32, equipment JSON and 16 files do not apply; `tests/garment_layer_assets.rs` should check 8 files, 64x64 RGBA.

Rows: FEATURES 58-61. Research: `specs/research/D-apparel-visuals.md` section 3 (textures: tint, do not multiply). Decisions (2026-12-06): 8 greyscale 64x32 layer textures, tinted by
material/quality/taint, **tint only (no trim)**; garment icons stay procedural; **no Higgsfield job** for these (research recommends Python-drawn, see the budget in ART-part-icons).
Companion of `APV-model-layers.md` (which owns `citizens.rs`). This spec owns the assets and the script that draws them.

## Behaviour

One greyscale texture per kind, `garment_<kind>.png`, 64x32 RGBA, used by both equipment layers (`humanoid` and `humanoid_leggings`) of that kind's equipment asset. The renderer multiplies the texture by the
tint colour (`dyeable` layer), so a texel of 255 shows the pure material colour; shading below 255 darkens it. Pixels outside the garment are alpha 0.

### Grey palette (Foundry choice; only these values)

| Name | Grey | Use |
|---|---|---|
| flat | 255 | main cloth surface |
| light | 244 | worn sheen / top edges |
| shade | 214 | folds, under-arm, hems, sleeve ends |
| deep | 170 | seams, collars, cuffs, belts, hat band, hood trim, brim underside |
| seam | 135 | zip / button column, fold lines (1 px) |

Alpha is 0 or 255 only. No colour pixels (r == g == b everywhere); no pixel with value > 255 obviously; no AI art.

### UV contract (shared with the model, vanilla humanoid-armour layout at 64x32)

`cuboid_uv(u, v, w, h, d)` returns the six face rects of a Minecraft box UV-unwrapped at (u, v): top (u+d, v, w, d), bottom (u+d+w, v, w, d), right (u, v+d, d, h), front (u+d, v+d, w, h),
left (u+d+w, v+d, d, h), back (u+2d+w, v+d, w, h). The script uses this function for every part; boxes (u,v,w,h,d):

| Part | Box | Used by (kinds) |
|---|---|---|
| head crown/cap (top 4 px) | (0, 0, 8, 4, 8) | hat, cap |
| head full (hood) | (0, 0, 8, 8, 8) | parka |
| body | (16, 16, 8, 12, 4) | thermals, shirt, jacket, duster, parka (mirrored duplicate n/a) |
| waist (lower 4 px of body) | (16, 24, 8, 4, 4) | trousers |
| right/left arm (left mirrored) | (40, 16, 4, 12, 4) | thermals, shirt, jacket, duster, parka |
| right/left leg (left mirrored) | (0, 16, 4, 12, 4) | thermals, trousers, duster, parka |
| brim (flat) | (0, 16, 10, 1, 10) | hat |

The waist box front face (u+d, v+d) = (20, 28, 8, 4) is the same texels as the lower 4 rows of the body front (rows 28-31), so trousers paint those rows once. Hat brim top/bottom faces
(10,16,10,10) and (20,16,10,10) lie in the area the hat sheet does not otherwise use.

### Painting rules per kind (rows counted in texture y; "arm/leg rows" = the 12 rows v+4 .. v+15 = y 20..31; hands/feet are bare)

| Kind | Paint |
|---|---|
| thermals | body: all faces flat, collar = front/back rows 20-21 deep, hem row 31 shade; arms: all faces flat rows 20-29, cuff rows 28-29 shade, rows 30-31 transparent (bare hands); legs: all faces flat rows 20-29, cuff rows 28-29 shade, rows 30-31 transparent (bare feet) |
| shirt | body: flat, collar rows 20 deep, button column x=23..24 front rows 21-30 seam (1 px wide on x=23), hem row 31 shade; arms: short sleeves rows 20-23 flat, row 23 shade, rest transparent |
| trousers | legs: all faces rows 20-31 flat, outer seam column (right face of right leg) seam, cuff row 31 deep (boots/shoes bare: rows 30-31 shade only, not transparent, because boots would be a separate item); waist box faces: belt row 28 deep, rows 29-31 flat |
| jacket | body: flat, front opening column x=23..24 rows 20-31 seam (2 px), lapel rows 20-23 deep on x 21-22 and 25-26 front, hem rows 30-31 shade; arms: flat rows 20-29, cuff rows 28-31 deep |
| duster | as jacket but body hem row 31 deep, legs: all faces rows 20-31 flat, front face centre column x=5..6 seam, hem rows 30-31 deep (long coat) |
| parka | body: flat, zip column x=23..24 rows 20-31 seam, two pocket rectangles on front (x 21-22 and 25-26, rows 26-28) shade; arms flat to the wrist, cuff rows 29-31 deep; legs flat rows 20-31, cuff rows 30-31 deep; hood = head full box: all faces flat, **front face (8,8,8,8): centre 4x4 at (10,10) transparent**, ring around it (x 9..14, y 9..14 minus the hole) deep (fur trim), top face flat |
| hat | crown: top (8,0,8x8) flat with a 2x2 light centre, sides rows 8-10 flat, row 11 deep (hat band); brim box (0,16,10,1,10): top face flat, bottom face deep, side faces rows 26 deep |
| cap | crown: top (8,0,8x8) flat, sides rows 8-10 flat, row 11 deep (band), front face (8,8,8,4) additionally a 4x1 deep peak at x 10..13, y 11 |

Anything not listed in a kind's row stays transparent (alpha 0). Each kind needs a minimum painted-pixel count (checked by a unit test): thermals >= 700, shirt >= 450, trousers >= 380,
jacket >= 650, duster >= 900, parka >= 1000, hat >= 250, cap >= 150.

## Data model / assets

* `assets/foundry_settlements/equipment/garment_<kind>.json` x8, vanilla equipment format, same shape as `prisoner_uniform.json` plus the dye tag:

  ```json
  { "layers": { "humanoid": [ { "texture": "foundry_settlements:garment_<kind>", "dyeable": { "color_when_undyed": 16777215 } } ],
                "humanoid_leggings": [ { "texture": "foundry_settlements:garment_<kind>", "dyeable": { "color_when_undyed": 16777215 } } ] } }
  ```

  (`read_asset` in `citizens.rs` resolves them to `textures/entity/equipment/humanoid/garment_<kind>.png` and `.../humanoid_leggings/garment_<kind>.png`; both folders carry the same 8 images: 16 PNG files.)
* `tools/make_garment_layers.py` (new, PIL, no AI): draws the 8 PNGs once and writes them to both folders and the 8 JSON files. Run: `python -I tools/make_garment_layers.py`. Idempotent.
* NOTICE: no credit needed (our own drawing).

## Owned files (exclusive)

- `tools/make_garment_layers.py` (new)
- `assets/foundry_settlements/equipment/garment_*.json` (8 new)
- `assets/foundry_settlements/textures/entity/equipment/humanoid/garment_*.png` (8 new)
- `assets/foundry_settlements/textures/entity/equipment/humanoid_leggings/garment_*.png` (8 new)
- `src/engine/tests_assets/garment_layers.rs` is NOT created; instead the texture checks live in an integration-style test file `tests/garment_layer_assets.rs` at the crate root (reads files with `std::fs`, no crate internals), so no existing `.rs` file is edited.

Not touched: `citizens.rs` (APV-model-layers), `tools/make_garments.py` (AP-player-recipes), `tools/make_underwear.py`.

## UI / menus

None.

## Unit tests (`tests/garment_layer_assets.rs`, VM; PNG decoding via the `png` crate if already a dependency, else the file header + a tiny inflate-free check: dimensions from the IHDR chunk and a Python `-I` sibling check in `check.sh`)

1. `eight_textures_in_both_folders`: 16 files exist, byte-identical pairs.
2. `size_64x32_rgba`: IHDR 64x32, colour type 6 (RGBA).
3. `greyscale_only` and `alpha_binary`: every texel r == g == b; alpha in {0, 255}; values drawn only from the 5-value palette {255, 244, 214, 170, 135}.
4. `minimum_painted_pixels`: counts per kind as in the table.
5. `key_texels`: parka hood front hole at (10,10) is alpha 0 and (9,9) is deep (170); trousers (20,28)..(27,28) deep (belt); thermals arm rows 30-31 transparent; hat brim top (10,16) flat.
6. `equipment_json_parses`: 8 files, each `layers.humanoid[0].texture == "foundry_settlements:garment_<kind>"` and `dyeable.color_when_undyed == 16777215`.

## PC test step (the PC test script, mode `apparel`, step V2; shares the scene with APV-model-layers V1)

During V1, additionally a close-up of every kind on a colonist (use `game_look_at_entity` 2 blocks away, 8 screenshots `evidence/apparel-v2-<kind>.png`): no stretched or misplaced texels (collar at the neck, cuffs at the wrists,
hood opening over the face, hat band at the crown base, brim flat), no visible seams between body and arms, every kind readable in cloth, wool and leather colours. Failures -> fix `make_garment_layers.py` and rerun V2.

## Dependencies

Lands together with APV-model-layers (its tests check these files exist). No dependency on other specs.
