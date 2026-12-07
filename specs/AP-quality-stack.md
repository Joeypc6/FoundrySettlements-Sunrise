# AP-quality-stack: garment quality on item stacks (`foundry_settlements:quality`)

Rows: FEATURES 59, 61. Research: `specs/research/D-apparel-visuals.md` section 5. Decision (2026-12-06): quality is stored as a
`foundry_settlements:quality` component on the stack and shown in tooltips.

## Behaviour

* Every garment item (the 24 ids `foundry_settlements:<material>_<kind>`, `garments::parse_item_id`) can carry the component
  `foundry_settlements:quality` = Int 0..6 (`Quality::index()`: 0 Awful, 1 Poor, 2 Normal, 3 Good, 4 Excellent, 5 Masterwork, 6 Legendary).
* **Normal is stored as "no component"** (so a plain crafted/recipe garment and a Tailor-made Normal garment stack together). Missing component = Normal.
  Out-of-range Int clamps to 0..6 (`Quality::from_index`).
* Stacks stack only with an equal component (Minecraft's default component-equality stacking); max stack size stays 16 (unchanged).
* **Tooltip lines** (added to every garment stack, shown under the name, in this order):
  1. `Quality: <name>` coloured by tier: awful/poor grey (#9a9a9a), normal white (#ffffff), good green (#55ff55), excellent aqua (#55ffff),
     masterwork gold (#ffaa00), legendary light purple (#ff55ff). (Foundry choice; vanilla rarity colours.) Shown for Normal too.
  2. `Insulation: cold +X C / heat +Y C` from AP1 (`Garment::new(0, kind, material, quality).insulation()`), one decimal.
  3. `Hit points: N` = `max_hp` of `Garment::new` (only on a fresh stack; the ledger piece's current hp is in the camp, not on the stack).
* Item display name is unchanged (`Wool Parka`); the quality is not put into the name (tainted keeps its own name marker, AP2).
* The Tailor's `craft_quality(skill, roll)` result (wardrobe.rs `garment_crafted`) is written to the output stack when the stack is made; handing the item
  out of the colony (hauler drop, stockpile chest, corpse drop) preserves it. Hand-crafted (player recipe) garments are Normal (AP-player-recipes).
* **Wardrobe ledger reconciliation** (`Camp::sync_wardrobe`): item counts are matched per `(item id, quality)` instead of per item id. A stack whose component
  disagrees with the ledger piece of the same id is re-attributed: ledger pieces are matched best-fit by quality first, then the leftover is added as a new
  ledger `Garment::new(.., quality_from_stack)` (this is how a player-held or player-made garment enters the colony with the right quality).
* Legacy items without the component = Normal; legacy ledger pieces keep their stored quality (the world gets the component on the next `give`).

## Data model

* Custom data component type `foundry_settlements:quality` (Int, persistent, synced to clients for the tooltip). Registered in engine registration; if the
  mod API cannot register a custom component type at implementation time, the **fallback** is `minecraft:custom_data` = `{"foundry_quality": <Int>}`;
  all code goes through two functions so the choice is local:
  `pub fn stack_quality(stack_component: Option<i32>) -> Quality` and `pub fn quality_component(q: Quality) -> Option<i32>` (None for Normal).
* `World::give` gains a quality: `fn give_quality(&mut self, id, item: &str, quality: Quality, label: Option<&str>) -> Result<..>` with `give` = `give_quality(.., Quality::Normal, ..)`.
  The ledger-to-world path (`wardrobe.rs` dropping/handing out) calls `give_quality` with `g.quality`.
* The engine world's stockpile counting returns `(item, quality)` for garment ids via a new `World::garment_stock() -> Vec<(String, Quality, u32)>`
  used only by `sync_wardrobe`; `Counts` (plain item counts) remains for everything else.

## Owned files (exclusive)

- `src/core/wardrobe.rs` (ledger reconciliation, `garment_crafted` writes quality, `give_quality` calls; **nobody else edits this file**)
- `src/core/quality_stack.rs` (new: `stack_quality`, `quality_component`, tooltip line builder `quality_lines(kind, material, quality) -> Vec<Line>`, tier colours)
- `src/core/mod.rs`, **only** the `pub trait World` block (line ~587; add `give_quality` and `garment_stock` with default bodies next to `give` at ~782) and one `mod quality_stack;` line;
  no other spec edits those lines. The test mock `src/core/tests.rs` `give` (line ~305) is updated to record quality (this file is owned here for that one fn)
- `src/engine/world.rs` (implements `give_quality`, `garment_stock`; component read/write)
- `src/engine/stack_quality.rs` (new: component registration and tooltip hook; `engine::register` gets one `stack_quality::register(r)` call, added by the integrator)
- `src/core/tests/quality_stack_tests.rs` (new)

Collision rule: `src/core/garments.rs` is owned by AP1 (needs only `Quality::index`/`from_index`, which AP1 adds); `src/core/chores.rs` and `modules.rs` by AP3;
`citizens.rs` by APV-model-layers. This spec's lang keys (`tooltip.foundry_settlements.quality`, `tooltip.foundry_settlements.insulation`, `tooltip.foundry_settlements.hit_points`,
six `quality.foundry_settlements.<name>`) come from `line!` defaults and `lang.rs` regeneration; **no hand edits** to `assets/.../lang/*.json`.

## UI / menus

Tooltips only (stack tooltips everywhere: inventory, stockpile chests, JEI). German via the lang generator: "Qualität: <name>", "Dämmung: Kälte +X °C / Hitze +Y °C",
"Haltbarkeit: N"; names awful..legendary = miserabel, schlecht, normal, gut, hervorragend, meisterhaft, legendär.

## Assets

None.

## Unit tests (`quality_stack_tests.rs`, VM)

1. `normal_is_no_component`: `quality_component(Normal) == None`, `stack_quality(None) == Normal`, roundtrip for all 7.
2. `component_clamps`: `stack_quality(Some(-3)) == Awful`, `Some(99) == Legendary`.
3. `tooltip_lines_order_and_numbers`: wool parka Excellent -> lines "Quality: excellent", "Insulation: cold +67.2 C / heat +0.0 C" (56 x 1.2), "Hit points: 187" (120 x 1.2 wool x 1.3 = 187.2, rounded as `Garment::new` does; assert against `Garment::new(..).max_hp`).
4. `sync_matches_per_quality`: ledger has a Good and a Normal wool shirt; world stock reports (wool_shirt, Good, 1) + (wool_shirt, Normal, 1): nothing changes. World reports 2 Excellent instead: ledger ends with 2 Excellent pieces, the old two removed.
5. `player_garment_enters_ledger_with_its_quality`: world reports (cloth_cap, Masterwork, 1) with an empty ledger: ledger gets one Masterwork cap at full hp.
6. `crafted_quality_reaches_the_stack`: `garment_crafted` with a mock world records `give_quality(.., q)` with `q == craft_quality(skill, roll)`.
7. `legacy_item_without_component_is_normal` via the mock world.

## PC test step (the PC test script, mode `apparel`, step Q1)

1. `/give @s foundry_settlements:wool_parka[foundry_settlements:quality=6]` and a second `/give @s foundry_settlements:wool_parka` (Normal): the two stacks do NOT merge; hover both,
   screenshots `evidence/apparel-q1-legendary.png` / `-normal.png` (tooltips show Quality/Insulation/Hit points; legendary line purple).
2. Drop the legendary parka in the camp stockpile, wait one dispatch: `/foundry` debug wardrobe count (existing status line) lists 1 Legendary wool parka.
3. Dress a colonist from stock (policy anything); take its parka off via the outfit screen; the item returned keeps component 6 (hover again).

## Dependencies

AP1-insulation (Quality::index/from_index, `Garment::insulation`). Consumed by AP-player-recipes (Normal rule) and APV-model-layers (quality tint reads the ledger `Garment`, not the stack).
