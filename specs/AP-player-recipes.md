# AP-player-recipes: players can hand-craft garments at a crafting table

Rows: FEATURES 59/61. Research: `specs/research/D-apparel-visuals.md` section 6. Decision (2026-12-06): players CAN hand-craft garments; recipes are generated from
`tailor_recipes()` so the numbers stay in sync.

## The problem the research did not see

`tailor_recipes()` cloth recipes take 8-16 string (`n x 2`, n = covered parts x 2 (+2 outer)); a crafting table holds at most 9 items, and the three one-piece kinds
(trousers, hat, cap) cost a single wool/leather (no distinguishable shape). So a literal mirror is impossible. Resolution (Foundry choice, keeps the cost 1:1):

* New intermediate item **`foundry_settlements:cloth_bolt`** ("Bolt of Cloth"): 3 `minecraft:string` in a row (`["SSS"]`) -> 1 bolt. (2x2 string is vanilla's
  string -> white wool recipe, so it cannot be used; a row of 3 string has no vanilla recipe.) The Tailor's cloth cost `n x 2` string equals `n / 2` bolt-equivalents
  at 4 string per bolt, which is the same **count** as the wool/leather cost; so all three materials share one count table with material item
  `M` = cloth_bolt | `minecraft:white_wool` | `minecraft:leather`. A player pays 3 string per bolt (cheaper than the Tailor's 4; Foundry choice, flagged, a convenience
  because the grid cannot hold 16 string).
* The Tailor job is **unchanged** (still consumes string for cloth). Bolts are a player-side convenience; the Tailor/stockpile never needs them (a bolt in the
  stockpile is an ordinary item, ignored by `plan_sewing`).
* Output quality of a table craft: **Normal** (no `foundry_settlements:quality` component; AP-quality-stack).

## Recipes (24 shaped + 1)

`M` = material item; `S` string, `F` feather, `P` paper (markers: Foundry choice, only to make the three single-piece shapes distinguishable and
vanilla-collision-free; they cost 1 cheap item and are the only deviation from the Tailor's cost; the Tailor's stock cost of trousers/hat/cap stays 1 M).

| Kind | Tailor count n/2 (wool, leather) | = bolts | Shaped pattern (3x3 grid trimmed) | Notes |
|---|---|---|---|---|
| Thermals | 3 | 3 | `["M","M","M"]` | vertical 3 |
| Shirt | 2 | 2 | `["M","M"]` | vertical 2 (horizontal wool pair is vanilla carpet) |
| Trousers | 1 | 1 | `["M","S"]` | |
| Jacket | 3 | 3 | `["MMM"]` | horizontal 3 |
| Duster | 4 | 4 | `["MM","MM"]` | |
| Parka | 4 | 4 | `["MM","M ","M "]` | L shape |
| Hat | 1 | 1 | `["F","M"]` | |
| Cap | 1 | 1 | `["P","M"]` | |

Counts source: `tailor_recipes()` formula in `src/core/garments.rs` (`n = coverage.parts().max(1)*2 (+2 if Outer)`; cloth string = `n*2`, wool/leather = `max(n/2,1)`).
Material cost check (string-equivalent, cloth): thermals 12, shirt 8, trousers 4, jacket 12, duster 16, parka 16, hat 4, cap 4.
Each table craft yields 1 garment (the item id `foundry_settlements:<material>_<kind>`), category `equipment`. Output stack size 16 (item default).
Extra recipe: `cloth_bolt` = `["SSS"]` -> 1 bolt.
No research gate for players (the Tailor's hut research gating, if any, is colony-only).

Cloth string cost for a player (3 per bolt): thermals 9, shirt 6, trousers 3, jacket 9, duster 12, parka 12, hat 3, cap 3 (Tailor: 12, 8, 4, 12, 16, 16, 4, 4).
Vanilla-conflict check: the generator takes `--vanilla <dir of extracted vanilla recipes>` and fails on any identical shaped pattern + ingredient set; reasoned result for 1.21:
no clash (horizontal wool pair = carpet and 2x2 string = wool are the two traps, both avoided).

## Data model

* `data/foundry_settlements/recipe/<material>_<kind>.json` x24 (type `minecraft:crafting_shaped`, `category: equipment`, key map, `result: {id, count: 1}`) + `recipe/cloth_bolt.json`.
  (Path of existing recipes in this mod: `data/foundry_settlements/` - check the existing folder name `recipe` vs `recipes` against the other recipe files at implementation, copy it.)
* `assets/foundry_settlements/items/cloth_bolt.json`, `models/item/cloth_bolt.json`, `textures/item/cloth_bolt.png` (16x16 procedural, drawn by the script: folded cream cloth bolt with a thin tie, palette = cloth base (206,196,166)).
* Item registration of `cloth_bolt` in the engine item list (stack size 64).
* Lang (generated, no hand edit): `item.foundry_settlements.cloth_bolt` = "Bolt of Cloth" / "Stoffballen".

## Owned files (exclusive)

- `tools/make_garments.py` (adds `recipes()` and the bolt icon; re-run regenerates all JSON; icons code untouched)
- `data/foundry_settlements/recipe/*.json` (25 new files)
- `assets/foundry_settlements/{items,models/item,textures/item}/cloth_bolt.*`
- `src/core/tests/player_recipe_tests.rs` (new); its `mod` line in `src/core/tests.rs` is added by the integrator. This spec edits none of garments.rs, wardrobe.rs, mod.rs, tests.rs.
- Item registration: one line in the engine item list (`src/engine/mod.rs` item registration for the 24 garments, found by grepping `parse_item_id`/`garment`); the integrator adds the `cloth_bolt` line.

## UI / menus

Vanilla crafting table + recipe book + JEI. Tooltip of a hand-crafted garment: Quality normal (AP-quality-stack).

## Assets

`cloth_bolt.png` only; procedural, no Higgsfield.

## Unit tests (`player_recipe_tests.rs`, VM, reads the generated JSON with `std::fs`)

1. `every_garment_has_a_recipe`: 24 files exist, result id equals `GarmentKind::item_id(material)`.
2. `counts_follow_tailor_formula`: for each (kind, material) the number of `M` cells in the pattern equals the Tailor recipe's count for wool/leather, and for cloth equals `tailor_string_count / 4`.
3. `patterns_unique_per_material`: no two recipes of one material share (pattern shape, ingredient set).
4. `markers_only_on_single_piece_kinds`: S/F/P appear only in trousers/hat/cap.
5. `bolt_recipe_present`.

## PC test step (the PC test script, mode `apparel`, step R1)

`/give @s minecraft:string 12`, `/give @s minecraft:white_wool 4`, `/give @s minecraft:leather 4`, `/give @s minecraft:feather 1`: craft `cloth_bolt` x3 then a cloth thermals (vertical 3), a wool parka (L shape),
a leather hat (feather + leather) at a crafting table via the GUI (game_click_slot); screenshot the recipe book showing the 25 recipes (`evidence/apparel-r1.png`);
hover the parka: Quality normal. Drop the parka in a stockpile: a colonist in policy anything puts it on within one outfit pass (shares the dress check with APV step V1).

## Dependencies

AP-quality-stack (Normal = no component). Independent of AP1. No code dependency on the other specs; `tools/make_garments.py` is touched only by this spec.
