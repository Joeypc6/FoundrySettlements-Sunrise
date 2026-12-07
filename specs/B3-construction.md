# B3-construction: layered building, remove/repair orders, priority, builder claim

Rows: MINECOLONIES-PLAN B3 ("code + unit test; PC check pending"), FEATURES 7, 8, 15, 30.
Sources: research A section 5; MineColonies `core/colony/workorders/*` (`AbstractWorkOrder.java:49-168`), `core/entity/ai/workers/builder/EntityAIStructureBuilder.java`,
`util/BuildingProgressStage.java`, `core/placementhandlers/main/SurvivalHandler.java:104-127`.

## Header: stale rows, correct state (verified 2026-12-06)

- Research A section 5 says "builders work per-part from the converted bill" and "I did not read the placing order". Read now (`camp.rs:1363-1470`):
  `BuildOrder` (`camp.rs:162-215`) has `urgent: bool`, `clear: bool`, `builders: Vec<ColonistId>` (who placed parts, for memories), `reserve` (T2 plot), `staging`.
  Per order the board pushes `JobKey::Clear` jobs first (an upgrade clears blocks the new blueprint lacks), then up to `PLACE_WINDOW` `JobKey::Place` jobs sorted so that
  parts with **any neighbouring block** come first (`held`), then `JobKey::Deliver { order, item, batch }` jobs that haul the missing bill items to the order's `staging`
  container in batches of at most 16, 3 batches at a time. So **delivery of building material already exists and is PC-tested (row 7)**; what is missing is stages: a torch
  beside any block counts as "held" and can go up before the wall it hangs on is complete. There is no priority integer and no claim.
- MINECOLONIES-PLAN B3 is correct as "PC check pending". FEATURES has no B3 row: this spec adds row 85 (Buildings: staged build, remove/repair, priority) status Todo.
- Research A item 4 ("builder claiming per order is `BuildOrder.builders`") is **wrong**: `builders` records who placed parts; it is not a claim. There is no claim.

## Decision

Lead: work-order priorities, plots and colony-distance as in MineColonies where it is the source; plots (T2) are Foundry's own and stay.
This spec's specifics follow MineColonies' stages and order types, listed below. Builder mode (a research unlock) is in H2-research-tree.md.

## Behaviour

### Stages (`BuildingProgressStage`: CLEAR, BUILD_SOLID, CLEAR_WATER, CLEAR_NON_SOLIDS, DECORATE, SPAWN, REMOVE, REMOVE_WATER, WEAK_SOLID)
Foundry order of one build/upgrade order, each stage finishes before the next starts (jobs of the next stage are not pushed until the previous stage has 0 open parts):
1. `Clear`: existing (blocks in the footprint not in the blueprint when `clear`, upgrades).
2. `Solid`: parts whose block is a full solid cube not needing support (stone, planks, logs, glass, ...). Set from `data/.../build_stages.json` (new file) listing block
   id patterns per class: `solid` (default for any unlisted non-attached full block), `non_solid` (attached/needs support: doors, torches, ladders, signs, buttons, carpets,
   plants, redstone, rails, vines, fences? no: fences are solid), `decor` (beds, banners, flower pots, paintings, item frames, armour stands, chests with contents).
   `WEAK_SOLID` (gravity or fluid-sensitive: sand, gravel, anvil) goes at the **end** of `Solid` bottom-up (MineColonies puts weak solids after solids).
3. `ClearWater`: water/lava in the footprint after solids are in (MineColonies CLEAR_WATER): remove with a placed solid or air; Foundry: skip unless the engine has fluid removal;
   marked "not implemented, no fluids in Foundry's world API" (flag).
4. `NonSolid`: attached blocks (torches, doors, ladders, trapdoors, signs, buttons, carpets, flowers).
5. `Decor`: decorations and containers.
6. `Spawn`: entities in the blueprint (none imported: skipped).
Within a stage, the existing `held` sort and `PLACE_WINDOW` stay (replace only the `pending` filter at `camp.rs:~1392`: `pending` = parts of the current stage). A part whose stage is not reached is invisible to the board (so builders never place a torch before its wall). Deliveries (`JobKey::Deliver`, to `staging`) are for the **current stage's parts only**, then the next stage's items; the existing deficit math is unchanged.
`BuildOrder.stage: Stage` saved (`serde(default = Solid)` for old saves; old in-progress orders start at `Solid` and skip finished parts via `done`).

### Order types
`BuildOrder.kind: Kind { Build, Upgrade, Repair, Remove }` (MineColonies `WorkOrderBuilding` types BUILD, UPGRADE, REPAIR, REMOVE).
- Repair: same blueprint as the current level; parts whose block differs from the blueprint (broken/missing) are re-placed; no clear. Triggered by `/foundry repair` and a button on the hut page.
- Remove: clears the whole footprint (all non-air blocks inside the building's bounds, not the plot reserve), in `Remove` stage = top-down (the reverse of Solid). Refunds the bill's
  recoverable items to the stockpile at the cost of 50% (Foundry choice, flagged; MineColonies drops the blocks as items: take the break drops, no refund table). On finish the
  workplace is deleted, workers unassigned, the hut block broken.
- Decoration orders (`WorkOrderDecoration`): not in scope (RM4-acceptance.md covers decor).

### Priority and claims
- `BuildOrder.priority: i32` (default 0; MineColonies `AbstractWorkOrder.priority`; higher = earlier; the builder takes the highest priority order of those available; ties by
  creation order). `urgent` stays and sorts above priority 0 (kept for old code paths: `urgent` = priority >= 100).
- Claims: `BuildOrder.claimed_by: Option<ColonistId>` and `claimed_hut: Option<u32>` (MineColonies `claimedBy` is one builder per order, a hut can run several orders only if
  it has more builders; Foundry now has 1 builder per hut after H2-worker-counts.md). A builder claims the best unclaimed order at the start of a task and holds it until done or
  removed; a dead/fired builder's claim is released. `builders` (placed parts) stays as the memory list.
- Placement permission: placing/ordering a hut needs `PLACE_HUTS` (H2-permissions.md) and the location to be in a claim the player may use or unclaimed (colony founding rules
  unchanged). `SurvivalHandler.java:104-127` says "colony chunks where the player has MANAGE_HUTS"; Foundry uses PLACE_HUTS for placing and MANAGE_HUTS for upgrade/repair/remove.

### Build speed (research effects, H2-research-tree.md wave 1)
Part place time = base / (1 + `BLOCK_PLACE_SPEED` level), break time = base / (1 + `BLOCK_BREAK_SPEED` level) (`levels {0.1,0.25,0.5,1,2}`) and by builder skill (existing).

### Builder mode (`BUILDER_MODE` effect, research unlock; setting)
Hut setting `builder_mode`: `auto` (staged, bottom-up as above), `manual` (the order's parts ignore stages: the order the importer wrote). Default `auto`. Setting appears only after the effect.

## Data model

`BuildOrder { ..., stage, kind, priority: i32, claimed_by, claimed_hut }` (all `serde(default)`); `Stage`, `Kind` in new `src/core/construction.rs` with `fn classify(block_id) -> Class`
from `build_stages.json`, `fn next_stage(order) -> Option<Stage>`, `fn visible_parts(order) -> impl Iterator<usize>`, `fn pick_order(orders, builder) -> Option<usize>`.

## Owned files

- `src/core/construction.rs`, `src/core/construction_tests.rs` (new). `data/foundry_settlements/foundry_blueprints/build_stages.json` (new, file lives next to `styles.json` but is its own file).
- `src/core/camp.rs`: **`BuildOrder` struct fields and `impl BuildOrder`** (lines 162-215) and the order-job generator block at 1363-1455 and `order_report` (2734). No other spec edits those regions;
  M1-work-orders.md adds UI/commands only.
- `src/engine/preview.rs`/`core/preview.rs`: untouched.

## UI / menus

Hut page (builder): "Priority", "Repair", "Remove" icons. Orders page shows `kind` and stage name ("Solid 40/83"). Full list UI is M1-work-orders.md.

## Assets

None. (Stage name lang keys: `order.stage.<name>`, `order.kind.<name>`.)

## Unit tests (`construction_tests.rs`)

- `torches_doors_and_ladders_wait_until_solids_are_done`.
- `sand_goes_last_in_solid_and_bottom_up`.
- `stage_does_not_advance_while_a_part_is_open` and `old_saves_start_at_solid`.
- `repair_replaces_only_missing_parts`, `remove_clears_top_down_and_deletes_the_workplace_and_refunds_half`.
- `highest_priority_unclaimed_order_is_picked`, `claim_is_released_when_the_builder_dies`.
- `place_time_uses_block_place_speed_level` (effect 0.5 gives 2/3 of the base time).
- `builder_mode_manual_ignores_stages`.

## PC test step (the PC test script)

Place a medievaloak house (e.g. `residence_hut_1`) with doors and torches: record the placement log (`/foundry order <id>` stage lines and the chat/event log of placed block ids with
tick): the first torch/door/ladder timestamp must come after the last solid wall block of the same order. Evidence: log excerpt with first-solid and last-solid ticks vs first-non-solid tick.
Then run `/foundry repair` after breaking 3 wall blocks: the 3 are restored. Then `/foundry remove`: footprint empty, workplace gone.

## Dependencies

H2-requests-resolvers.md (bill requests, last), H2-permissions.md (PLACE_HUTS/MANAGE_HUTS), H2-research-tree.md (BLOCK_PLACE_SPEED, BUILDER_MODE), T2-plots.md (reserve unchanged).
M1-work-orders.md consumes `priority`, `kind`, `claimed_by`.
