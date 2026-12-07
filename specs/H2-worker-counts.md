# H2-worker-counts: workers per hut level, copied from MineColonies

Rows: FEATURES 80 (H2), 30 (building tiers), MINECOLONIES-PLAN H2.
Sources: `specs/research/A-buildings.md` section 8a; MineColonies `core/colony/buildings/modules/BuildingModules.java` (cited lines below).

## Header: stale rows, correct state (verified 2026-12-06)

- FEATURES 30 says "more workers/storage" per tier. Correct today: `core/blueprint.rs:325` `workers(tier) = tier + 1` for **every** hut
  (level 1 baker hires 2, level 5 baker hires 6), with overrides in `core/modules.rs:458` `max_workers`: tavern 0, graveyard and
  netherworker 1, warehouse = level (clamped). MineColonies is 1 worker per hut at every level for almost every hut.
- FEATURES 80 is Partial and lists 19 unit tests; MINECOLONIES-PLAN H2 says "todo": plan row is stale (`modules.rs` 653 lines exists).

## Decision (lead decision 2026-12-06)

Worker counts per hut level **copy MineColonies**. `tier + 1` is retired. The Foundry throughput argument (12-48 colonists) is settled
against; more throughput comes from more huts and from research, not from more workers per hut.

## Behaviour (all numbers from `BuildingModules.java`)

`modules::max_workers(building_id, level) -> usize`:

| Hut (Foundry id) | Max workers at level L (1-5) | Source |
|---|---|---|
| builder, farmer, miner, lumberjack, cook, baker, blacksmith, crusher, sawmill (craft), fisher, chickenherder, swineherder, shepherd, rabbithutch, plantation, florist, beekeeper, composter, alchemist, concretemixer, dyer, fletcher, glassblower, mechanic, stonemason, smeltery, stonesmeltery, sifter, enchanter, netherworker, graveyard, doctor/hospital, library, deliveryman (courier) | **1** | `(b) -> 1` lambdas in `BuildingModules.java` (A-buildings.md 8a) |
| school (pupils) | `2 * L` | BuildingModules.java:406 |
| university students | `2 * L` | :411 |
| university researchers | `L` | :421 |
| barracks guards (knight, ranger, druid, marksman, huscarl: **per type**) | `L` each | :550-562 |
| combat academy archery trainees | `L` | :539 |
| gatehouse knight, ranger | `2` each | :581, :584 |
| stable cavalry | `L` | :566 |
| guard tower knight, ranger, druid, marksman, huscarl | `1` each, one combined hiring limit (`CombinedHiringLimitModuleView`, `GuardBuildingModule(..., (b) -> 1)`, :570-578) | |
| warehouse couriers | `2 * L` | `CourierAssignmentModuleView.getMaxInhabitants`: `getBuildingLevel() * 2` |
| residence (housing) | `L` citizens (`HomeBuildingModule.getMaxInhabitants`: `max(prev, level)`) | |
| tavern: visitors | 4 once built, 0 at level 0 (`TavernBuildingModule.getMaxInhabitants`) | |
| tavern: workers | 0 (no worker module in Foundry's tavern; unchanged) | `modules.rs` today |
| town hall | no workers | |

Foundry mapping notes (spec author, flagged: not in MineColonies):
- Foundry's `Work` column ids (`Work::Ranch`, `Work::Craft`...) map per **building id** in this table; a hut whose id is missing from the table
  gets 1.
- Foundry's `guard` hut (one hut type, not barracks/tower/gatehouse) gets `L` (barracks rule). The barracks-tower-gatehouse huts use their own rows.
- A hut at level 0 (ordered, not built) has 0 workers (same as today: `hiring_needs_a_hut`).
- Existing saves with more workers than the new max keep them until a worker is fired/dies; `assign` refuses the new one over the cap
  (no forced eviction). One chat line on load: "hut X has more workers than level L allows".

Hiring (existing code: `assign`, `unassign`, `auto_hire`) is unchanged except the cap. The "forced hire" (take a worker from another hut)
is out of scope (A-buildings.md 8b), listed as follow-up.

## Data model

New const table in a new file `src/core/worker_counts.rs`:
`pub const COUNTS: &[(&str, Count)]` with `enum Count { One, PerLevel(u8) /* k*L */, Fixed(u8) }`, and
`pub fn max(building_id: &str, level: u8) -> usize`. `modules::max_workers` becomes a one-line forwarder (edit region: the body of `max_workers`,
`modules.rs:458-468`, owned by this spec). `blueprint.rs:325` `workers(tier)` keeps its signature but delegates (owned by this spec: that function only);
other callers of `workers` are listed by grep in the PR (`camp.rs`, `hall.rs`, `screens.rs`); they must call `worker_counts::max(building_id, level)`.

## Owned files

- `src/core/worker_counts.rs` (new), `src/core/worker_counts_tests.rs` (new).
- `src/core/modules.rs` body of `max_workers` only; `src/core/blueprint.rs` body of `workers` only.
- Mod line `pub mod worker_counts;` in `src/core/mod.rs` (INDEX.md lists all mod-line additions).

## UI / menus

Hut page (`hut_page`, `screens.rs:578`) shows "Workers 1/1"; the number comes from `max`. No new screen. Lang: `hut.workers` keys already exist
(unchanged).

## Assets

None.

## Unit tests (`worker_counts_tests.rs`)

- `one_worker_huts_hire_one_at_every_level` (baker 1..5 all 1).
- `school_and_university_scale_with_level` (school 2/4/6/8/10, university students 2L, researchers L).
- `barracks_hire_level_per_type_and_towers_one` (barracks L, tower 1, gatehouse 2).
- `warehouse_couriers_are_two_per_level`, `residence_holds_level_citizens`, `tavern_has_no_workers_but_four_visitors`.
- `assign_refuses_over_the_cap_and_keeps_existing_workers_on_old_saves`.
- Update (not delete) the existing tests that assert `tier + 1`; the PR lists which.

## PC test step (the PC test script)

Build a level 1 baker hut; hire one colonist; the hire button for a second colonist must refuse with the cap line; upgrade to level 3,
still 1. Build a school level 2: 4 pupil slots show. Evidence: hut page screenshot ("Workers 1/1", "Pupils 0/4").

## Dependencies

None to start. H2-research-tree.md (university researcher count) and H2-requests-resolvers.md (courier count) read `worker_counts::max`.
