# MOBS frozen interfaces (P0)

Frozen seam for the MOBS fan-out (`specs/MOBS.md` section 16), built on `specs/ANIMALS-INTERFACES.md` (S0). Every slice edits only its own files listed below and its test module under `src/core/mobs/tests/`.

**Rules:**
- **Do not change a frozen signature here or in `specs/ANIMALS-INTERFACES.md`.** If one is wrong or missing a parameter, ask the lead (non-blocking) and work around it meanwhile.
- Shared files edited after P0 follow the merge order in `specs/MOBS.md` section 16 (`core/traders.rs`, `core/ui/trade.rs`, `core/animals/ui_animal.rs`, `engine/animals/corpse.rs`, `core/factions.rs`, `core/diplomacy.rs`, raid files, `core/fishing.rs`, `engine/jade.rs`, `core/jade_view.rs`, `engine/guide_pages.rs`, `guide.*` lang).
- Hooks never lock `with_state`. Use `engine::animals::table` (its own short `RwLock`), slice-local locks, `try_with_state`, and `state::defer(Deferred::Mob(note))`. Every new hook gets a `reentry_tests.rs` entry.
- Post-join MOBS/INFESTATION scoreboard tags (`foundry.mad`, `foundry.hive`, `foundry.hive_locked`, `foundry.held`, `foundry.risen`, `foundry.visitor`, `foundry.neutral`, `foundry.hostile`, `foundry.loot`) MUST be written via `engine::animals::table::set_mob_tag` so scoreboard tags and flag-table rows stay in sync.
- Targeting for `mad` and `hive` mobs uses the 10-tick `set_target` / `set_brain_target` driver in `engine::mobs::target` (`drive_target`, `clear_target`, `level_tick`); never `register_goals`.
- Players see vanilla names only (no colony-sim game names anywhere player-visible).

## Shared seam owned by P0

- `src/core/animals/data.rs`: `AnimalDef` extensions (`tameable`, `downable`, `corpse`, `breeds`, `pack_slots`, `kin_revenge`, `predator`, `thief`, `ward`, `mood`, `hauls`), `Breed`, `PredatorDef`, `ThiefKind`, `WardKind`, updated `overlay` and default accessors.
- `src/core/animals/mod.rs`: `AnimalData` (`breed: u8`, `pack_key: u128`), `Flags` (`tameable`, `downable`, `corpse_ok`, `calm`, `hive`, `mad`, `loot`).
- `src/core/mod.rs` and `src/engine/world.rs`: `Creature` (`calm`, `mad`, `carrying_loot`) filled from the flag table, and `prey` (`Option<piglins::Prey>`) from a piglin's target; `Creature::is_threat()` = `!downed && !corpse && !tamed && (mad || carrying_loot || (hostile && !calm))`.
- `src/engine/animals/table.rs`: single P0 tag+flag writer `set_mob_tag(host, entity, tag: MobTag, on: bool) -> Flags`, plus `publish_rules`, `saved_rule`, `set_calm`, `active_target_ids`, and full `join`/`set_*`/`tick` keeping all S0 signatures unchanged.
- `src/core/mobs/traits.rs`: `HARD_BOSSES`, `Traits`, `traits(kind, row, tags) -> Traits`, `kind_behaviour`, `entity_behaviour`, `event_spawn_allowed`, `pick_event_kind`, `MobTag`, `sync_flags`, `apply_tag`, `should_drive_target`, `valid_driver_target`.
- `src/core/mobs/mod.rs`: tag and block/item constants (`TAG_*`, `GUANO`, `BOSS_REMAINS`, `WATER_LIFE_MAP`), `WaterLife`, `GolemKind`, `GolemOrder`, `MobEventKind`, `MobEventClock`, `DangerKind`, `Danger`, `Settings`, `MobClick`, `Note`, all 6 MOBS `ThoughtDef`s, and camp dispatch (`plan`, `tick`, `stage`, `act`, `action_target`, `permitted`, `describe`, `in_danger`).
- `src/engine/mobs/target.rs`: 10-tick `set_target` / `set_brain_target` driver (`drive_target`, `clear_target`, `level_tick`).
- `src/engine/mobs/mod.rs`: `WaterLifeMap` (`foundry_settlements:water_life`), `water_life(host, kind)`, `risen` conversion cancel, and hook fan-outs (`register`, `level_tick`, `apply`, `joined`, `left`, `finalize_spawn`, `mob_despawn`, `baby_entity_spawn`, `entity_place`, `living_conversion_pre`, `living_incoming_damage`, `living_damage_post`, `living_death`, `living_drops`, `living_change_target`, `entity_mob_griefing`, `entity_interact`, `player_spawn_phantoms`, `entity_change_block_pre`, `entity_change_block`, `ender_entity_teleport`, `reset`).
- `src/engine/mobs/commands.rs`: `/foundry mobs`, `/foundry colonist awake <colonist> <days>`, `/foundry debug mobs <tick|patrol|danger|fish|raid> [value]`, and `force_event` for `/foundry event <kind>`.
- Shared wiring: `core/jobs.rs` (`PackHaul`, `HiveHarvest`, `Cure`, `RepairGolem`, `BuildGolem` + `Detail`/`Action`), `core/camp.rs` (`Colonist.last_slept`, `Camp.{golem_orders, mob_events, dangers}`, `Runtime.mob_rules`, danger-zone filter, dispatch), `core/work.rs` (`is_fertiliser`), `core/corpses.rs` (`Corpse.{risen, person}`, `set_corpse_person`), `core/thoughts.rs` (6 thoughts in `KNOWN`), `core/chronicle.rs` (`What::Boss`), `core/beauty.rs` (`boss_remains` +20), `core/events.rs` (`EventTarget`, `Kind::parse_command`), `core/research_tree.rs` (`foundry/golemcraft`), `core/modules.rs` (beekeeper `harvest` setting), `core/screens.rs` / `core/ui/build.rs` / `engine/screens.rs` (`Screen::Golems`, `Click::Mob`), `core/rules.rs` (28 MOBS rules), `engine/state.rs` (`Deferred::Mob`), `engine/mod.rs`, `lib.rs`, `reentry_tests.rs`.
- Data and assets: `animal.json` (all §0.4 + INFESTATION §4 insect rows), `tameable.json`, `water_life.json`, `mob_rules.json` (witch/enderman neutral), `guano` item + `guano_bone_meal` recipe, `boss_remains` block (`boss`: `dragon`/`wither`/`warden`) + empty loot table + placeholder models, and en_us/de_de lang keys.
- `src/core/mobs/tests/{data,traits,threats}.rs`: P0 unit tests.

## Core stubs (`src/core/mobs/`)

| File | Slice | Test module | Frozen signatures |
|---|---|---|---|
| `src/core/mobs/seller.rs` | **T0** | `tests/seller.rs` | `enum SellerKind`, `enum Payer`, `struct Seller` |
| `src/core/mobs/pack.rs` | **P1** | `tests/pack.rs` | `plan`, `stage`, `act`, `permitted`, `describe`, `pub fn caravan_animals(purse: u32) -> u8`, `pub fn stock_factor(animals: u8) -> f32` |
| `src/core/mobs/ui_pack.rs` | **P1** | `tests/pack.rs` | `pub(crate) fn view(camp: &Camp, uuid: u128, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)>`, `pub(crate) fn apply(camp: &mut Camp, screen: Screen, click: &MobClick) -> Option<Screen>` |
| `src/core/mobs/pets.rs` | **P2** | `tests/pets.rs` | `tick`, `pub fn pick_breed(def: &AnimalDef, seed: u64) -> u8`, `pub fn training_steps(base: u8, def: &AnimalDef, breed: u8) -> u8`, `pub fn has_phantom_ward(camp: &Camp, at: [f64; 3]) -> bool`, `pub fn parrot_warning_due(camp: &Camp, day_time: u64) -> bool` |
| `src/core/mobs/predator.rs` | **P3** | `tests/predator.rs` | `tick`, `pub fn may_hunt(predator: &AnimalDef, prey_size: f32) -> bool`, `pub fn may_steal(fox_thefts_today: u8, colony_thefts_tonight: u8) -> bool` |
| `src/core/mobs/beasts.rs` | **P4** | `tests/beasts.rs` | `KIN_REVENGE_RADIUS`, `OVERWORLD_HOGLIN_CAP`, `tick`, `pub fn overworld_hoglin_allowed(dimension: &str, enabled: bool, nearby: usize) -> bool`, `pub fn passing_sniffer_done(arrived: u64, now: u64, tamed: bool) -> bool` |
| `src/core/mobs/apiary.rs` | **P5** | `tests/apiary.rs` | `enum HarvestMode { Both, Comb, Honey }`, `plan`, `stage`, `act`, `permitted`, `describe`, `pub fn max_hives(level: u8) -> usize` |
| `src/core/mobs/guano.rs` | **P5** | `tests/apiary.rs` | `DROP_CAP`, `pub fn is_fertiliser(item: &str) -> bool`, `pub fn may_drop(nearby: usize, enabled: bool) -> bool` |
| `src/core/mobs/water.rs` | **P6** | `core/fishing.rs` tests | `struct WaterCounts`, `pub fn bite_multiplier(counts: WaterCounts, enabled: bool) -> f32`, `pub fn ink_chance(counts: WaterCounts, enabled: bool) -> f32` |
| `src/core/mobs/risen.rs` | **D1** | `tests/undead.rs` | `tick`, `pub fn candidates(camp: &Camp, now: u64, peaceful: bool) -> Vec<u32>`, `pub fn risen_kind(in_water: bool, hot_dry: bool) -> &'static str`, `pub fn can_rise(corpse: &Corpse, now: u64, temp_c: f32, after_hours: i32) -> bool` |
| `src/core/mobs/cure.rs` | **D2** | `tests/cure.rs` | `plan`, `tick`, `stage`, `act`, `permitted`, `describe`, `pub fn should_hold(free_hospital_beds: usize) -> bool` |
| `src/core/mobs/phantom.rs` | **D3** | `tests/phantom.rs` | `MAX_PHANTOMS`, `tick`, `pub fn is_sleepless(last_slept: u64, now: u64, after_days: i32) -> bool`, `pub fn may_spawn(sleepless: bool, night: bool, open_sky: bool, warded: bool, alive: usize) -> bool` |
| `src/core/mobs/enderman.rs` | **D4** | `tests/enderman.rs` | `THEFT_CAP`, `pub fn is_protected_block(block_id: &str) -> bool`, `pub fn may_steal_item(item_id: &str) -> bool` |
| `src/core/mobs/witch.rs` | **D4** | `tests/witch.rs` | `pub fn roll(pool: &[Offer], purse: [u32; 2], uuid: u128, day: u64) -> (Vec<Offer>, u32)`, `pub fn restock_due(rolled: u64, day: u64) -> bool`, `pub fn is_provoked(until: u64, now: u64) -> bool`, `pub fn provoke(data: &mut SellerData, now: u64)` |
| `src/core/mobs/golems.rs` | **G1** | `tests/golems.rs` | `plan`, `tick`, `stage`, `act`, `permitted`, `describe`, `pub fn can_order(camp: &Camp, kind: GolemKind, living_golems: usize) -> bool`, `pub fn needs_repair(health: f32, max_health: f32) -> bool` |
| `src/core/mobs/ui_golems.rs` | **G1** | `tests/golems.rs` | `pub(crate) fn view(camp: &Camp, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)>`, `pub(crate) fn apply(camp: &mut Camp, screen: Screen, click: &MobClick) -> Option<Screen>` |
| `src/core/mobs/events.rs` | **G2** | `tests/events.rs` | `tick`, `pub fn event_size(raid_amount: u32) -> u32`, `pub fn pick_event(settings: &Settings, is_night: bool, seed: u64) -> Option<MobEventKind>`, `pub fn status(camp: &Camp, now: u64) -> Vec<Line>` |
| `src/core/mobs/herds.rs` | **G3** | `tests/events.rs` | `SNIFFER_HEALTH`, `pub fn migration_count(seed: u64) -> u32` |
| `src/core/mobs/undead_night.rs` | **G3** | `tests/events.rs` | `pub fn undead_kind(cold: bool, swamp: bool) -> &'static str`, `pub fn should_discard_at_dawn(day_time: u64) -> bool` |
| `src/core/mobs/piglins.rs` | **G4** | `tests/piglins.rs` | `enum PiglinStance`, `enum Prey { Colonist, Player(u128) }`, `pub fn turns_on(prey: Option<Prey>, ours: impl FnOnce(u128) -> bool) -> bool`, `pub fn player_stance(camps: &[Camp], player: u128) -> Option<PiglinStance>`, `pub fn stance(faction: Option<&Faction>) -> PiglinStance`, `pub fn gift_cost(camps: &[Camp], player: u128, held: u32) -> Option<u32>`, `pub fn gift(camps: &mut [Camp], player: u128, used: u32, now: u64)`, `pub fn gift_goodwill(ingots: u32) -> f32`, `pub fn offers(uuid: u128, day: u64, ally: bool) -> (Vec<Offer>, u32)` |
| `src/core/mobs/illagers.rs` | **G5** | `tests/illagers.rs` | `SCOUT_TICKS`, `tick`, `pub fn may_pick_illager(camp: &Camp, now: u64) -> bool` |
| `src/core/mobs/dangers.rs` | **G6** | `tests/dangers.rs` | `tick`, `pub fn in_danger(camp: &Camp, p: Pos) -> bool`, `pub fn record_danger(camp: &mut Camp, kind: DangerKind, pos: Pos) -> bool`, `pub fn clear_danger(camp: &mut Camp, id: u32, now: u64) -> bool` |
| `src/core/mobs/boss.rs` | **X1** | `tests/boss.rs` | `enum BossKind { Dragon, Wither, Warden }`, `pub fn counts_for_camp(camp: &Camp, kind: BossKind, pos: Pos, killer: Option<u128>) -> bool`, `pub fn remains_pos(camp: &Camp, kind: BossKind, death_pos: Pos) -> Pos` |

## Engine stubs (`src/engine/mobs/`)

| File | Slice | Frozen signatures |
|---|---|---|
| `src/engine/mobs/seller.rs` | **T0** | `open(host, player, seller) -> bool` |
| `src/engine/mobs/pack.rs` | **P1** | `register(r)`, `level_tick(host, level, state, now)`, `living_death(host, event)`, `drop_pack(host, level, state, pack_key, at)`, `reset()` |
| `src/engine/mobs/pets.rs` | **P2** | `register(r)`, `level_tick(host, level, state, now)`, `player_spawn_phantoms(host, event) -> Option<PhantomSpawnResult>`, `reset()` |
| `src/engine/mobs/predator.rs` | **P3** | `register(r)`, `level_tick(host, level, state, now)`, `living_death(host, event)`, `reset()` |
| `src/engine/mobs/beasts.rs` | **P4** | `register(r)`, `level_tick(host, level, state, now)`, `joined(host, entity, kind)`, `finalize_spawn(host, event) -> Flow`, `mob_despawn(host, event)`, `baby_entity_spawn(host, event) -> Flow`, `damage_post(level, event)`, `living_drops(host, event) -> Flow`, `mob_griefing(host, event)`, `reset()` |
| `src/engine/mobs/apiary.rs` | **P5** | `register(r)`, `level_tick(host, level, state, now)`, `reset()` |
| `src/engine/mobs/water.rs` | **P6** | `count_near(host, level, pos) -> WaterCounts`, `debug_fish(host, source) -> Answer` |
| `src/engine/mobs/risen.rs` | **D1** | `register(r)`, `level_tick(host, level, state, now)`, `joined(host, entity, kind)`, `mob_despawn(host, event)`, `conversion(host, event) -> Flow`, `living_death(host, event)`, `note(host, state, note)`, `reset()` |
| `src/engine/mobs/cure.rs` | **D2** | `register(r)`, `level_tick(host, level, state, now)`, `reset()` |
| `src/engine/mobs/phantom.rs` | **D3** | `register(r)`, `level_tick(host, level, state, now)`, `player_spawn_phantoms(host, event) -> Option<PhantomSpawnResult>`, `reset()` |
| `src/engine/mobs/enderman.rs` | **D4** | `register(r)`, `level_tick(host, level, state, now)`, `left(entity)`, `living_death(host, event)`, `change_block_pre(host, event) -> Flow`, `change_block(host, event)`, `teleport(context, event) -> Flow`, `note(host, state, note)`, `reset()` |
| `src/engine/mobs/witch.rs` | **D4** | `register(r)`, `level_tick(host, level, state, now)`, `left(entity)`, `finalize_spawn(host, event) -> Flow`, `damage_post(level, event)`, `change_target(host, event) -> Flow`, `interact(host, event) -> Option<InteractionResult>`, `note(host, state, note)`, `reset()` |
| `src/engine/mobs/golems.rs` | **G1** | `register(r)`, `level_tick(host, level, state, now)`, `joined(host, entity, kind)`, `entity_place(host, event)`, `incoming_damage(level, event) -> Flow`, `note(host, state, note)`, `reset()` |
| `src/engine/mobs/events.rs` | **G2** | `register(r)`, `level_tick(host, level, state, now)`, `force_event(host, source, kind) -> Answer`, `status_cmd(host, source) -> Answer`, `debug_tick(host, source, ticks) -> Answer`, `reset()` |
| `src/engine/mobs/herds.rs` | **G3** | `level_tick(host, level, state, now)` |
| `src/engine/mobs/undead_night.rs` | **G3** | `level_tick(host, level, state, now)` |
| `src/engine/mobs/piglins.rs` | **G4** | `register(r)`, `level_tick(host, level, state, now)`, `living_death(host, event)`, `change_target(host, event) -> Flow`, `interact(host, event) -> Option<InteractionResult>`, `note(host, state, note)`, `reset()` |
| `src/engine/mobs/illagers.rs` | **G5** | `register(r)`, `level_tick(host, level, state, now)`, `living_death(host, event)`, `debug_patrol(host, source) -> Answer`, `debug_raid(host, source, culture) -> Answer`, `reset()` |
| `src/engine/mobs/dangers.rs` | **G6** | `register(r)`, `level_tick(host, level, state, now)`, `living_death(host, event)`, `debug_scan(host, source) -> Answer`, `reset()` |
| `src/engine/mobs/boss.rs` | **X1** | `register(r)`, `level_tick(host, level, state, now)`, `living_death(host, event)`, `note(host, state, note)`, `reset()` |
