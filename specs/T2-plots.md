# T2-plots: finish the plot system (evidence, edge cases)

Rows: MINECOLONIES-PLAN T2 ("done"), FEATURES: add row 90 (T2 plots, Partial until PC).
Sources: research A section 7; Foundry `core/camp.rs:177-215` (`BuildOrder::plot`, `bounds`, `reserve`), `camp.rs:937-1000` (`place_order` overlap refusal), `core/preview.rs` (header, `Ghost`),
`camp.rs:2765-2780` (`union`, `overlaps`). MineColonies has **no plots** (research A section 5/7): this is Foundry's own (user decision 2026-12-06).

## Header: stale rows, correct state (verified 2026-12-06)

- Research A section 7 says "Plot overlay on the ground ... Foundry has `core/preview.rs` and `engine/preview.rs` ... Check the plot box is shown; not verified." Correct (read now): `core/preview.rs` header documents
  that holding a hut block shows the building's first level **and its plot (room for every level), marked red where the plot would overlap another order's plot or leave the colony's land**, plus every unfinished order's
  remaining blocks and plot within `RANGE = 64` blocks. So the overlay exists in code; it has no FEATURES row and no PC evidence.
- Research A says the T2 unit test is 98f1af2: still the only evidence.
- Farm/plantation **fields** (research A: "out of scope unless the owner says fields are wanted"): not wanted by any decision; this spec records "out of scope".

## Behaviour (Foundry-own numbers)

Existing: plot = bounding box of the **largest level** of the building in the chosen style (`reserve`), refusing orders whose plots overlap (except the workplace's own upgrade).
This spec adds (all Foundry-own, no source):
1. **Style change between levels**: the reserve is the union over the levels of the style the building *will* use (`styled()` falls back per building, not per level; if some levels fall back to medievaloak, the reserve
   includes the fallback levels' bounds). Test: a style whose level 4 is missing and falls back must still reserve for levels 1-5 of the union.
2. **Orientation**: plot computed after rotation and mirroring (existing `rot`; no mirroring exists, explicit: `mirror` not supported).
3. **Release**: a plot is released when an order is cancelled (M1-work-orders.md), a workplace is removed (B3-construction.md Remove), or the hut block is broken before its first level completes. A built building keeps its
   plot until removed.
4. **Plot vs claim**: a plot partly outside the claim is refused with the existing `outside claim` line; the preview marks it red (already). Unclaimed ground is allowed for the first hut only if it makes a claim (town
   hall rules unchanged).
5. **Overlap with zones**: `overlaps_restricted` (existing) stays; plots may overlap stockpile/farm zones? **No**: a plot overlapping a `farm` or `mine` zone is refused with "overlaps zone"; stockpile zones may be inside a plot only
   if the building is a warehouse (Foundry rule, flagged; today only restricted zones refuse).
6. **Display**: `/foundry plots` prints each plot (workplace, level, min, max) and a particle outline is shown for `PLOT_SHOW_TICKS = 200` after the command (client-side draw from the Ghost data; if the client cannot draw
   outlines, chat only).

## Data model

No new type: `BuildOrder.reserve` stays. New helper `plots::union_of_levels(style, id, rot, origin) -> (Pos, Pos)` in a new file and `plots::release(camp, wp)`.

## Owned files

- `src/core/plots.rs` (new), `src/core/plots_tests.rs` (new).
- `src/core/camp.rs`: `place_order` plot computation and overlap refusal (lines 937-1000) — **B3-construction.md owns the rest of camp.rs `BuildOrder`; this spec owns only the lines inside `place_order` that compute `reserve` and refuse overlaps**.
- `src/engine/commands.rs`: new `foundry plots` registration in a marked block.

## UI / menus

None new; preview already exists.

## Assets

None.

## Unit tests (`plots_tests.rs`)

- `reserve_is_the_union_of_every_level_including_fallback_levels`.
- `a_cancelled_order_releases_its_plot` and `removing_a_workplace_releases_it`.
- `rotation_changes_the_plot_but_not_its_volume`.
- `a_plot_over_a_farm_zone_is_refused_but_a_warehouse_may_hold_a_stockpile`.
- `upgrade_of_the_same_workplace_is_not_a_conflict` (existing behaviour kept).
- `plots_command_lists_every_plot`.

## PC test step (the PC test script)

Place two level-1 huts 6 blocks apart whose level-5 footprints overlap: the second is refused (chat line "overlaps ... plot"); screenshot the red preview while holding the second hut block. Then upgrade the first to level 5
without error. Evidence: chat line, screenshot, orders list.

## Dependencies

B3-construction.md (Remove, cancel in M1-work-orders.md). H1-styles.md (more styles' levels exist after it).
