# APV-model-layers: garments drawn on the colonist model (ACCEPTANCE SPEC; implementation already in progress)

> **SUPERSEDED where it differs (REVIEW 2026-12-06).** The merged implementation (commit `7ba905ac`, branch `t3/foundry-worn-garments`, on main) does NOT use synthetic `Worn`/`draw_armour` entries or armour slots 4-11. It sends garments in its own wire field `Look.garments: Vec<WornGarment { kind, material, quality, tainted }>` (inner layer first), builds its own 64x64 `garment_model(kind)` per kind (grow 0.3 thermals, 0.4 shirt/trousers, 0.52 jacket, 0.57 duster, 0.65 parka, 0.6 hat/cap; hat brim at tex (0,32), cap visor at (0,48)), hides the citizen's own job outfit/skirt/helmet via `covers(&look.garments, Coverage::..)`, and tints with `citizens::tint(kind, material, quality, tainted)` (per-kind base colours; quality shade 0.72/0.85/1.0/1.04/1.08/1.12/1.16; tainted x0.78 x0.7 + dirt 0.3), not the table below. Tables, slots, grow values and tint below are **history**; the code is the truth.

Rows: FEATURES 58-61 ("garments not drawn"). Research: `specs/research/D-apparel-visuals.md` section 3.
Decisions (2026-12-06): garments are rendered as **synthetic `Worn` entries through `draw_armour`**; **8 greyscale 64x32 layer textures** (one per kind) **tinted by
material / quality / taint; tint only, no trim, no overlays**. This document is what the in-flight implementation in `src/engine/citizens.rs` is checked against.
Textures and equipment assets are the separate spec `APV-textures.md` (UV contract lives there); this spec owns **only `citizens.rs`**.

## Acceptance: server side (`looks()`)

For each colonist with `apparel.worn()` non-empty and `look.outfit == false` (AP0 body), `Look.armour` is built as **garment entries first (sorted by slot ascending), real equipment armour after**
(draw order = list order; underwear is the body texture and is always under everything). Legacy colonists (`outfit == true`, `Apparel::legacy`) get **no** garment entries and look as before.
A corpse / stripped colonist (`strip_corpse`) gets none: after death the body shows underwear only (see client cache check below).

Entry per garment (`Worn { slot, item, asset, color }`; `item` = garment item id `foundry_settlements:<material>_<kind>`, `asset` = `foundry_settlements:garment_<kind>`, `color` = tint below):

| Kind | Entries (slot: part drawn) | Grow vs model (px) | Source |
|---|---|---|---|
| Thermals | 4: body+arms; 5: legs | 0.05 | research D 3 (skin layer) |
| Shirt | 6: body+arms | 0.15 | research D 3 |
| Trousers | 7: legs + waist box (lower 4 px of body) | 0.15 | research D 3 ("legs + lower body") |
| Jacket | 8: body+arms | 0.30 | research D 3 |
| Duster | 8: body+arms; 9: legs | 0.30 | research D 3 (hem = the legs part; no separate hem box) |
| Parka | 8: body+arms; 9: legs; 11: hood (head, full 8x8x8) | 0.35 body/arms/legs, hood 0.40 | research D 3 |
| Hat | 10: crown (top 4 px of head, 8x4x8) grow 0.45 + brim box 10x1x10 at y -4.5 | 0.45 | research D 3 (crown 0.45, brim flat 10x1x10), crown limited to 4 px so the face shows (Foundry choice) |
| Cap | 10: top 4 px of head (8x4x8) | 0.40 | research D 3 ("head box at 0.4"), limited to 4 px (Foundry choice) |

Slot values 0-3 stay real armour (head, chest, legs, feet); 4-11 are garments. All existing `w.slot == n` checks (`apply_rules` wear_* flags, helmet flag, skirt rule, head item at slot 0 with empty asset)
must keep ignoring slots >= 4. `draw_armour` must stop clamping `slot.min(3)`.

**Model:** a `garment_model(slot, kind)` (cached per `(slot, kind)`; not `armour_model`, whose grow is fixed per slot) bakes the boxes above as 64x32 humanoid parts with vanilla armour UVs
(`body` (16,16), `right_arm` (40,16) / `left_arm` mirrored, `right_leg` (0,16) / `left_leg` mirrored, `head` (0,0), waist `tex_offs(16,24)`, brim `tex_offs(0,16)`, crown/cap `tex_offs(0,0)`), posed by `copy_pose`.
The UV contract and exact painted regions are in `APV-textures.md` section "UV contract".

## Acceptance: tint (pure fn `garment_tint(&Garment) -> i32`, 0xRRGGBB, in `citizens.rs`)

```
rgb = base(material) x quality_mult x (0.90 if worn_out()) x (0.78, 0.70, 0.70 if tainted)   // per channel, then round half up, clamp 0..255
```

| Material | base RGB | Source |
|---|---|---|
| Cloth | 206, 196, 166 | `tools/make_garments.py` MATERIALS |
| Wool | 226, 224, 214 | same |
| Leather | 148, 96, 56 | same |

| Quality | Awful | Poor | Normal | Good | Excellent | Masterwork | Legendary |
|---|---|---|---|---|---|---|---|
| brightness | 0.80 | 0.90 | 1.00 | 1.05 | 1.10 | 1.12 | 1.16 |

(Awful/Normal/Good/Excellent/Masterwork from research D 3; Poor 0.90 interpolated and Legendary 1.16 raised from 1.12 so the top tier differs - Foundry choice, tint-only.
Tainted multipliers from research D 3 "RW reuse". Worn-out 0.90 replaces the dropped patch overlay: Foundry choice. `worn_out()` = hp <= 25 % (`garments::WORN_OUT`).)
`dyeable` layer path: the equipment json marks the layer dyeable, so `draw_sprite` multiplies texture x `color` (vanilla dye path).

Reference values (unit tests): cloth normal 0xCEC4A6 (206,196,166); leather awful (118,77,45); wool normal tainted (176,157,150); cloth legendary (239,227,193); leather normal worn-out (133,86,50).

## Acceptance: client rules

1. **Draw order:** body (job/underwear texture) -> slots 4,5 -> 6,7 -> 8,9 -> 10,11 -> real armour slots (as today). Garment boxes never z-fight: grows strictly increase 0.05 < 0.15 < 0.30/0.35 < 0.40/0.45, all below inner armour (0.5).
2. **Real armour hides clashing garments** (copy of the `wear_*` logic): any real piece in slot 1 hides slot 8 (body+arms of jacket/duster/parka) and the hood stays; slot 2 hides slots 7 and 9; slot 0 hides slot 10 and 11 (hat, cap, hood).
   Thermals (4,5) and shirt (6) are never hidden (thinner than armour). The hurt flash (`tint_mask`) reddens garments exactly like armour.
3. **Hood vs headgear:** cap/hat (slot 10) hides the parka hood (slot 11).
4. **Skirt/dress:** AP0 bodies have none (`!look.outfit` already hides them); no new rule needed. Do not change `apply_rules`.
5. **Texture loading:** `ASSETS` preload (the loop over `looks.all.iter().flat_map(|l| &l.armour)`) picks up garment assets automatically because `asset` is set; a missing asset/sprite logs once and draws nothing (never panics); `NOTES` shows it in `foundry debug`.
6. **Client look cache:** a corpse keeps "its last look" (existing rule). A death must publish one final look **without** garment entries before the entity becomes a body, so a corpse shows underwear only. (If the existing cache ordering prevents it, fix is in scope of this lane.)
7. **Pose:** garments follow head turn, arm swing, sitting/lying (same `copy_pose`) and the walk cycle as armour does.
8. Performance: at most 8 garment entries per colonist (thermals 2 + shirt 1 + trousers 1 + parka 3 + cap 1 = 8; a hat adds one brim box); `garment_model` instances cached; no per-frame allocations beyond today's `draw_armour`.

## Data model

* `Worn` unchanged (slot widened semantically, still `u8`). No new `Look` field (`outfit: bool` stays). Wire format unchanged -> no save migration (looks are transient).
* `fn garment_worn(g: &Garment) -> Vec<Worn>` (pure, unit-tested) builds the table rows above; `fn garment_slots(kind) -> &'static [u8]`.

## Owned files (exclusive)

- `src/engine/citizens.rs` (and its inline `#[cfg(test)]` module). Nothing else. The assets it needs (8 equipment jsons, 16 textures) are produced by APV-textures; lang untouched.

## UI / menus

None (world model). Item tooltips unchanged.

## Assets

From APV-textures: `assets/foundry_settlements/equipment/garment_<kind>.json` x8, `textures/entity/equipment/humanoid/garment_<kind>.png` and `humanoid_leggings/garment_<kind>.png` x8.

## Unit tests (in `citizens.rs`, VM)

1. `garment_worn_table`: each of the 8 kinds yields exactly the slots in the table (thermals [4,5], duster [8,9], parka [8,9,11], hat/cap [10] ...), `asset == foundry_settlements:garment_<kind>`, `item` == item id.
2. `looks_orders_garments_before_armour`: slots strictly ascending among garments, real armour after.
3. `legacy_and_corpse_have_no_garment_entries` (`outfit == true`; empty `worn()` after `strip_corpse`).
4. `tint_reference_values`: the five reference values above plus monotone in quality (each quality >= previous per channel for the cloth base up to the clamp), tainted < untainted per channel, worn-out < fresh.
5. `armour_hides_garments`: pure fn `hidden(look_slots) -> set`: slot 1 present hides 8; slot 2 hides 7,9; slot 0 hides 10,11; 4,5,6 never hidden; cap hides 11.
6. `garment_models_show_their_parts`: `garment_model(4,Thermals)` shows body+arms only, `(5,..)` legs only, `(10,Hat)` shows crown and brim and not body, `(11,Parka)` head only; grows match the table (inspect box deformation).
7. `existing_slot_checks_ignore_garments`: `apply_rules` with only garment entries behaves as with no armour (hat flag true, no wear_* flags).
8. `every_garment_asset_ships`: the 8 equipment jsons and the 16 textures exist (pattern of the existing underwear texture test at ~line 1044).
9. `names_unchanged`: `names()` for a garment-wearing underwear body still returns `none_<sex>` + underwear texture.

## PC test step (the PC test script, mode `apparel`, step V1; evidence `evidence/apparel-v1-*.png`)

Peaceful, day, `advance_time` false. Camp with a stockpile holding one each of wool thermals, cloth shirt, leather trousers, leather jacket, wool parka, cloth hat (Normal) + one Legendary wool cap + one Awful cloth cap,
and 3 colonists (policy anything):
1. Colonist A (thermals, shirt, trousers, jacket, hat): screenshot front/back/side close-up (`-a-front/back/side`), confirm 4 layers visible and distinct from the underwear body.
2. Colonist B (parka incl. hood, cap): hood hidden by the cap; take the cap off via the outfit screen: hood shows; screenshot.
3. Colonists with Legendary vs Awful cap side by side: visibly brighter vs darker (tint).
4. Give A iron chestplate+helmet (`/foundry` give or `game_give`): jacket body and hat vanish, shirt and trousers remain; screenshot.
5. Kill colonist A (or `/kill`): the corpse shows underwear only; tainted garments dropped as items; wear one tainted wool shirt on B: dusty brown-red.
6. `/foundry debug` shows no `missing sprite` / `no armour sprite foundry_settlements:entity/equipment/...garment...` notes.

## Dependencies

APV-textures (assets) must land together; AP-quality-stack and AP1 are independent (the tint reads the ledger `Garment.quality`).
