# INFESTATION frozen interfaces (I0)

Frozen seam for the INFESTATION fan-out (`specs/INFESTATION.md` section 11). Every slice edits only its own files listed below and its test module under `src/core/infest/tests/`.

**Rules:**
- **Do not change a frozen signature here.** If one is wrong or missing a parameter, ask the lead (non-blocking) and work around it meanwhile.
- Shared files after I0 are edited only in the order given by `specs/INFESTATION.md` section 11: `core/traders.rs` (MOBS T0, P1, then **I6**), `engine/jade.rs` and `core/jade_view.rs` (MOBS MJ1, then **I7**), `engine/guide_pages.rs` and `guide.*` lang (MOBS MG1, then **IG1**).
- Do not change any ANIMALS frozen signature (`specs/ANIMALS-INTERFACES.md`).
- Hooks never lock `with_state`. Use `engine::animals::table` (its own short `RwLock`), slice-local state, `try_with_state` and `state::defer(Deferred::Infest(note))`.
- **P0 tag+flag writer (`// P0 writer`)**: `engine::infest::set_tag` is a stub marked `// P0 writer`. MOBS P0 owns the single tag+flag writer (`foundry.hive`, `foundry.hive_locked`); do not write MOBS/INFESTATION tags directly outside that writer.

**Owner decisions baked into the seam:**
- Only `minecraft:spider`, `minecraft:cave_spider`, and `minecraft:silverfish` spawners count as hive sites (`INSECTS`).
- Guards auto-clear hives only (`infestation_auto_clear`, default true); spawners and nests wait for the player's button.
- Only hive-born insects (`foundry.hive`) are tougher.
- The item is hive jelly, `foundry_settlements:hive_jelly` (German: `Stockgelee`).

## Shared seam owned by I0

- `src/core/infest/mod.rs`: constants (`HIVE_BLOCK`, `HIVE_JELLY`, `TAG_HIVE`, `TAG_HIVE_LOCKED`, `INSECTS`, `NEST_MAX_CELLS`, `KEEP_OUT_RADIUS`, `DEFEATED_INFESTATION`), save types (`SiteKind`, `Site`, `Hive`, `InfestState`), `Settings`, `InfestClick`, `Note`, helpers (`is_insect`, `is_infested_block`, `drop_site_at`), and dispatch (`tick`, `plan`, `stage`, `act`, `permitted`, `describe`, `civilian_keep_out`, `miner_skip_nest`).
- `src/engine/infest/mod.rs`: `HivePart` (`BlockPart`, `BlockEntityPart` with `block_entity_tick`), NBT helpers (`hive_to_nbt`, `hive_of_nbt`), P0 writer stub (`set_tag`, marked `// P0 writer`), registration (`register`), commands (`commands`, `cmd_event`), and hook fan-outs (`level_tick`, `apply`, `joined`, `change_target`, `entity_change_block_pre`, `entity_place`, `break_block`, `block_drops`, `block_burn`, `reset`).
- `src/core/infest/tests/save.rs`: I0 save round-trip, old-save compatibility, and removed-block site-drop tests.
- Shared edits landed by I0: `core/jobs.rs` (`JobKey::ClearSite`, `Detail::ClearSite`, `Action::Smash`), `core/mod.rs` (`Reason::{NeedsTwoGuards, GuardsNoWeapons, NoPathToHive, InsectsInRock}`, `nutrition` -> `jelly::nutrition`), `core/camp.rs` (`Camp::{infest_sites, infest}`, `Runtime::infest_rules`, tick/cook/eat/act/keep-out/permitted/describe hooks), `core/work.rs` (`infest::plan`, miner nest skip, `infest::stage`, cook check), `core/chronicle.rs` (`What::Infestation`), `core/thoughts.rs` (`DEFEATED_INFESTATION` in `KNOWN`), `core/temperature.rs` & `core/heating.rs` (`Source::Hive`, target 38 C), `core/fire_materials.rs` (`hive` flammability 1.0, `hive_jelly` item flammability 0.7), `core/perish.rs` (`jelly::never_rots`), `core/deteriorate.rs` (`jelly::deteriorate_rate`), `core/recreation.rs` (`Recreation::on_eat` -> `jelly::raw_recreation`), `core/poison.rs` (`jelly::raw_poison_chance`), `core/rules.rs` & `core/rules_tests.rs` (all 11 `infestation*` rules), `core/screens.rs`, `core/ui/build.rs`, `engine/screens.rs`, `engine/commands.rs` (`/foundry event infestation`), `engine/state.rs` (`Deferred::Infest`), `engine/mod.rs`, `lib.rs`, `engine/reentry_tests.rs`, `engine/window_d_tests.rs`, `core/lang_tests.rs`, `en_us.json` / `de_de.json` (all non-guide keys), `hive` block + loot table + placeholder model, `hive_jelly` item + placeholder model, creative tab.

## Core stubs (`src/core/infest/`)

| File | Slice | Test module | Frozen signatures |
|---|---|---|---|
| `src/core/infest/spot.rs` | **I1** | `tests/spot.rs` | `enum Verdict` (`Verdict::line`), `struct CellProbe`, `pub fn temp_weight(temp_c: f32) -> f32`, `pub fn check(probe: &CellProbe, rules: &Settings) -> Verdict`, `pub fn weight(probe: &CellProbe, rules: &Settings) -> f32`, `pub fn is_roof_block(id: &str) -> bool` |
| `src/core/infest/event.rs` | **I2** | `tests/event.rs` | `pub fn hive_count(raid_level: u32) -> usize`, `pub fn can_start(camp: &Camp, day: u64, peaceful: bool, raid_active: bool, rules: &Settings) -> bool`, `pub fn mining_triggered(y: i32, now: u64, last_mining: u64, rules: &Settings, roll: u32) -> bool`, `pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64)` |
| `src/core/infest/hive.rs` | **I2** | `tests/hive.rs` | `INSECT_TICKS`, `SPREAD_TICKS`, `JELLY_MIN_TICKS`, `JELLY_MAX_TICKS`, `DORMANT_TEMP_C`, `HEAT_TARGET_C`, `struct HiveStep`, `pub fn new_hive(now: u64, outbreak: u32) -> Hive`, `pub fn is_dormant(temp_c: f32) -> bool`, `pub fn step(hive: &mut Hive, now: u64, temp_c: f32, hive_insects: usize, outbreak_insects: usize, total_hives: usize, nearby_jelly: u32, rules: &Settings) -> HiveStep`, `pub fn spread_clear(pos: Pos, others: &[Pos]) -> bool`, `pub fn age(hive: &mut Hive, ticks: u64)` |
| `src/core/infest/insects.rs` | **I3** | `tests/insects.rs` | `DEFENCE_RADIUS`, `HEATSTROKE_TEMP_C`, `struct Stats`, `pub fn stats(kind: &str) -> Option<Stats>`, `pub fn pick_kind(wide_2x2: bool, index: usize, allowed: &dyn Fn(&str) -> bool) -> Option<&'static str>`, `pub fn within_defence(pos: Vec3, hives: &[Pos]) -> bool`, `pub fn hive_blocks_tame(camp: &Camp, outbreak: Option<u32>) -> bool`, `pub fn takes_heat_damage(temp_c: f32) -> bool` |
| `src/core/infest/sites.rs` | **I4** | `tests/sites.rs` | `pub fn is_insect_spawner(entity_id: &str) -> bool`, `pub fn register_spawner(camp: &mut Camp, pos: Pos, entity_id: &str, rules: &Settings) -> Option<u32>`, `pub fn flood_nest(start: Pos, is_infested: &dyn Fn(Pos) -> bool) -> Vec<Pos>`, `pub fn register_nest(camp: &mut Camp, cells: Vec<Pos>, rules: &Settings) -> Option<u32>`, `pub fn miner_skip(camp: &Camp, pos: Pos, block: &str) -> bool` |
| `src/core/infest/clear.rs` | **I5** | `tests/clear.rs` | `pub fn slots_needed(kind: SiteKind) -> usize`, `pub fn auto_clear(kind: SiteKind, rules: &Settings) -> bool`, `pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>)`, `pub(crate) fn stage(...) -> Result<(), Reason>`, `pub(crate) fn act(...) -> Result<bool, Reason>`, `pub(crate) fn permitted(camp: &Camp, c: &Colonist, job: &Job) -> bool`, `pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64)`, `pub(crate) fn civilian_keep_out(camp: &Camp, c: &Colonist, job: &Job) -> bool`, `pub(crate) fn describe(job: &Job) -> Line` |
| `src/core/infest/jelly.rs` | **I6** | `tests/jelly.rs` | `pub fn is_jelly(item: &str) -> bool`, `pub fn nutrition(item: &str) -> Option<u32>`, `pub fn never_rots(item: &str) -> bool`, `pub fn deteriorate_rate(item: &str) -> f32`, `pub fn raw_recreation(item: &str) -> f32`, `pub fn raw_poison_chance(item: &str) -> f32`, `pub fn cook_recipe() -> Option<(&'static str, &'static str)>` |
| `src/core/infest/ui.rs` | **I7** | — | `pub(crate) fn view(camp: &Camp, viewer: u128, live: &Live, scroll: u16) -> Option<(View, Targets)>`, `pub(crate) fn apply(camp: &mut Camp, screen: Screen, click: &InfestClick) -> Option<Screen>` |

## Engine stubs (`src/engine/infest/`)

| File | Slice | Frozen signatures |
|---|---|---|
| `src/engine/infest/spot.rs` | **I1** | `standable`, `wide_corner`, `probe`, `sample`, `cmd_here(host, player) -> Answer` |
| `src/engine/infest/event.rs` | **I2** | `level_tick(host, level, state, now)` (spot search, placement, guards), `cmd_event(host, source) -> Answer` |
| `src/engine/infest/hive.rs` | **I2** | `block_entity_tick(event)`, `level_tick(host, level, state, now)`, `note(host, state, note)`, `entity_place(host, event)`, `break_block(host, event)`, `block_drops(level, event) -> Flow`, `block_burn(level, event)`, `cmd_list(host, player) -> Vec<Text>`, `cmd_age(host, player, ticks) -> Answer`, `cmd_clear(host, player) -> Answer`, `reset()` |
| `src/engine/infest/insects.rs` | **I3** | `joined(host, entity, kind)`, `change_target(host, event) -> Flow`, `change_block_pre(host, event) -> Flow`, `level_tick(host, level, state, now)` (10-tick `set_target`/`set_brain_target` driver), `reset()` |
| `src/engine/infest/sites.rs` | **I4** | `level_tick(host, level, state, now)`, `break_block(host, event)`, `note(host, state, note)`, `reset()` |
| `src/engine/infest/clear.rs` | **I5** | `level_tick(host, level, state, now)`, `reset()` |
| `src/engine/infest/view.rs` | **I7** | `populate(host, camp, live)`, `level_tick(host, level, state, now)`, `reset()` |

## Post-I0 deferred items

- `core/traders.rs` hive jelly trade value (1 emerald per 5): owned by **I6** (after MOBS T0, P1).
- `data/foundry_settlements/data_maps/item/animal_food.json` & insect data rows: owned by **MOBS P0** (`specs/INFESTATION.md` 4, 11).
- `engine/jade.rs` and `core/jade_view.rs` hive / insect / spawner Jade lines: owned by **I7** (after MOBS MJ1).
- Town hall's **Infestation** tab button and `Screen::Infestation` joining `window_d_tests::every_screen`: owned by **I7** once `core::infest::ui::view` returns `Some(...)`.
- `engine/guide_pages.rs` and `guide.*` lang (`infestation`, `hives`, `clearing`, `hive_jelly`): owned by **IG1** (after MOBS MG1).
- Original hive jelly icon and refined layered hive model (`tools/make_infest_art.py`, assets): owned by **IART1**.
