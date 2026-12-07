# RM1-dining: dining table block, seating, and furniture recognition in rooms

Rows: FEATURES 68 (RM1 rooms), 69 (dining thoughts depend on a dining room existing). Research: `specs/research/E-environment.md` section 2 (items 2, 3).
Conventions in all theme-E specs: **[wiki]** = verified on the colony-sim wiki 2026-12-06; **[unverified]** = from memory / third party; **lead decision 2026-12-06** = fixed by the lead; **speccer choice** = my pick (listed in the report). 1 the colony sim day = 1 Minecraft day = 24000 ticks (lead decision D9).

## Problem

No MineColonies-derived blueprint contains a table block (only `crafting_table`, `smithing_table`, `fletching_table`, `enchanting_table`, `cartography_table`, all `Item::Work`). Tavern/restaurant tables are fence posts with a plate/slab/carpet on top. So `rooms.rs::scan` finds `tables = []` in every blueprint-built room and no room scores as Dining (12 x tables). Also: `classify` has no stair rule, and **`foundry_settlements:sculptors_table` currently ends in `_table`, so the sculptor's table counts as a dining table** (bug, found while writing this spec).

## Behaviour

**Lead decision 2026-12-06 (D1):** add a Foundry block `foundry_settlements:dining_table`; chairs count as seating; vanilla stairs count as chairs.

1. **Block** `foundry_settlements:dining_table`: one full cell, table top 14/16 high on a four-leg or pedestal model, `acts_as` nothing. Mineable with axe, hardness 2.0, wood sounds. Not a container. Collides like a slab (14/16). Creative-tab entry via the same generator pattern as the sculptor's table.
2. **Recognition (`rooms.rs::classify`)**: `dining_table` ends in `_table`, so the existing final rule already makes it `Item::Table`. Required edits, in this order inside `classify`:
   - add `sculptors_table` to the `Work` list (bug fix);
   - add an explicit `if id == DINING_TABLE { return Cls::Furn(Item::Table) }` before the Work list so a later rename cannot regress it;
   - keep `*_table` / `table` last (vanilla `crafting_table` etc. stay `Work`).
3. **Seating**: `Item::Chair` already covers `foundry_settlements:chair`, `*_stool`, `*_chair`. New: **vanilla stairs are chairs**, under a scan-time post-pass (a block id alone cannot tell a seat from a roof or step):
   - a `*_stairs` cell S counts as a chair of room R iff S is 4-neighbour-adjacent to at least one cell of R, the cell above S is air or soft (`Cls::Furn(Item::Decor)`), and one of the four horizontal neighbours of S is an `Item::Table` of R (a dining table or `Venue` table counts too).
   - Until then stairs stay `Cls::Wall` for the flood fill (unchanged boundary behaviour). The post-pass only appends to `Room.chairs`; it adds no cells and no `blocks_space` cost (chairs do not take space, same as today).
   - **Speccer choice**: stair `half`/`facing` is not read (see SDK gaps), so an upside-down stair next to a table also counts; accepted noise.
4. **Dining role score** (existing): `12 x tables` for Dining, unchanged. The colony sim [wiki, already encoded]: a dining room is a room with tables and chairs and enough table-seats; Foundry keeps the existing score table. Add the guard (speccer choice): a table with **no chair within 2 cells** contributes 6 instead of 12 (the colony-sim "tables need chairs" intent); `Room.chairs` is already collected.
5. **Blueprint conversion** (importer, `tools/import_blueprints.py`, new pure function in a new module `tools/dining_tables.py` called once from the importer): inside blueprints of buildings whose name matches `tavern|restaurant|kitchen|cook|home|citizen|townhall|library|school|hospital|barracks` (the same name families RM1 treats as living/eating buildings), replace a table pattern by one `dining_table` block at the fence cell:
   - pattern P1: `*_fence` or `*_wall` cell with directly above it a `*_pressure_plate` or `*_carpet` or `*_slab` (bottom half) or `*_trapdoor` (open/closed): the base cell becomes `dining_table`, the top block becomes air;
   - pattern P2: two orthogonally adjacent P1 cells collapse to two tables (no merging, each cell its own table);
   - only cells with air on at least two of their four horizontal sides qualify (not a fence wall segment);
   - at most 12 tables per blueprint (speccer choice) to stop pattern false positives in fence rows.
   The importer prints per blueprint the number of tables made; acceptance: >= 80 % of blueprints named `*tavern*`/`*restaurant*`/`*kitchen*` get >= 1 table, and no blueprint outside the name list changes.

## Data model

```rust
// src/core/furniture.rs  (new, pure, no state)
pub const DINING_TABLE: &str = "foundry_settlements:dining_table";
pub const MAX_TABLES_PER_BLUEPRINT: usize = 12;
pub fn is_stairs(id: &str) -> bool;                 // short id ends with "_stairs"
pub fn is_table_top(id: &str) -> bool;              // plate / carpet / slab / trapdoor (importer rule, mirrored for the tests)
pub fn seats_for(room_tables: &[Pos], stairs: &[Pos], chairs: &mut Vec<Pos>);  // the post-pass of rule 3
```
No saved state; `Room.tables` / `Room.chairs` already exist and are rescanned.

## Owned files

- `src/core/furniture.rs` (new): constants and the pure seat/table helpers.
- `src/core/tests/furniture_tests.rs` (new), declared inside `furniture.rs` with `#[cfg(test)] #[path = "tests/furniture_tests.rs"] mod furniture_tests;`.
- `tools/make_dining.py` (new, modelled on `tools/make_sculptures.py`): block definition, model, 1 texture set, lang en/de, tab entry.
- `tools/dining_tables.py` (new) + `tools/tests/test_dining_tables.py` (new): the importer rule; one call added to `tools/import_blueprints.py` (a 3-line hunk, the only edit of that file by this spec).
- **Shared-file hunks (exact, in one integration commit, order RM1-dining -> RM3-wiring -> TS1)**: `src/core/rooms.rs` `classify()` lines ~63-107 (sculptor fix + explicit table id) and the seat post-pass inside `scan` after table collection (~L450-470); `src/core/mod.rs` one line `pub mod furniture;`. Nothing else.

## UI / menus

None. `/foundry rooms` already prints roles; add nothing. The dining table has a Jade name via the block name only.

## Assets

`assets/foundry_settlements/blockstates/dining_table.json`, `models/block/dining_table.json` (+ item model), `textures/block/dining_table_top.png`, `dining_table_leg.png` (generated by `make_dining.py` script art like the sculptor's table; a Higgsfield pass is optional and not needed for the row), lang `block.foundry_settlements.dining_table` en "Dining Table", de "Esstisch". Loot table: drops itself.

## Unit tests (`furniture_tests.rs`, VM, `cargo test furniture`)

1. `dining_table_is_table`: `classify(DINING_TABLE) == Furn(Table)`; `crafting_table`, `smithing_table`, `enchanting_table` are `Work`.
2. `sculptors_table_is_work_not_table` (regression for the bug).
3. `stairs_beside_table_are_chairs`: mock room with a table and 4 stairs around it, 1 stair far away, 1 stair with a solid block above: chairs == 4.
4. `stairs_not_in_room_ignored`: a stair on the room's roof edge (not adjacent to a room cell) is not a chair.
5. `dining_role_with_table_and_chairs`: a 5x4 room with 2 dining tables and 4 chairs scores Dining > Rec/Workshop; the same room with tables but no chair within 2 cells scores 6 per table.
6. `scan_cost_unchanged`: scan of a 10x10 mock room makes no more block queries than before + 0 (post-pass uses already-collected sets).
7. Python: `test_dining_tables.py`: fence+plate -> table + air; fence+carpet -> table; fence row of 5 (walls on both sides) -> 0; cap 12; blueprint outside name list untouched; idempotent when run twice.

## PC test step (`the PC test script`, mode `rooms`, step R1)

Build in the test world a 6x5 roofed room with one door, 2 `dining_table`, 4 `foundry_settlements:chair`, 2 `oak_stairs` beside a table; `/foundry rooms` must list "dining room" with tables 2, chairs 6 (and the sculptor's table placed inside a second room must not make that room a dining room). Screenshot to `evidence/pr1.png`. Shared PC-run of RM1 (row 68) ends here: check area/doors counts against hand counts and the lazy rescan after breaking a table (role changes within 60 ticks + debounce).

## Dependencies

None upstream (`blueprint.rs::acts_as`, `rooms.rs` exist). Downstream: RC4/RC1 room use, RM2 dining thought (needs a dining room), RM3-wiring (same file, later hunk).

## SDK gaps

- **S1**: block state properties (stairs `half`, `facing`) are not exposed through `BlockView::Block{id, mature}`: an inverted stair counts as a chair. Impact low. (To check: whether `BlockView` can carry properties; no request filed.)
