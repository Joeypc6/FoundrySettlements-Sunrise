# ANIMALS frozen interfaces (S0)

Frozen seam for the ANIMALS fan-out (`specs/ANIMALS.md` section 13). Every slice edits only its own files listed below and its test module under `src/core/animals/tests/`.

**Rules:**
- **Do not change a frozen signature here.** If one is wrong or missing a parameter, ask the lead (non-blocking) and work around it meanwhile.
- Shared files (`core/camp.rs`, `core/corpses.rs`, `core/chores.rs`, `engine/carryon.rs`, `engine/jade.rs`, `core/jade_view.rs`, `engine/guide_pages.rs`) are changed only by the slice named in `specs/ANIMALS.md` section 13, in its merge order.
- Hooks never lock `with_state`. Use `engine::animals::table` (its own short `RwLock`), slice-local snapshots, `try_with_state` and `state::defer(Deferred::Animal(note))`. A slice may add variants to `core::animals::Note` if needed (report as a shared edit if touched).
- `MOBS` P0 (`specs/MOBS.md` 0.5) builds on these frozen stubs and keeps their names.

## Shared seam owned by S0

- `src/api.rs`: `is_tamed`, `is_downed_animal`, `is_animal_corpse` (no state lock; entity tags and vanilla owner only).
- `src/core/animals/mod.rs`: shared constants (`TAG_TAMED`, `TAG_DOWNED`, `TAG_CORPSE`, `ATTACHMENT`, `BUTCHER_TABLE`, `ANIMAL_BED`, `FEED_TROUGH`, `FEEDING_SPOT`), types (`Owner`, `Order`, `MasterRef`, `Trainable`, `CorpseState`, `AnimalData`, `Marks`, `HerdAnimal`, `Pen`, `Flags`, `Settings`, `AnimalClick`, `Note`), helpers (`handle_of`, `seen`, `action_target`, `describe`), and dispatch (`plan`, `tick`, `stage`, `act`, `permitted`).
- `src/core/animals/data.rs`: `AnimalDef`, `Trainability`, `ProductType`, `Product`, `Stack`, `DEFAULT_FOOD`, `flags`, `AnimalDef::overlay` and default accessors.
- `src/engine/animals/mod.rs`: data maps (`foundry_settlements:animal`, `foundry_settlements:mob_rules`, `foundry_settlements:animal_food`), attachment `foundry_settlements:animal`, helpers (`def`, `mob_rule`, `food_value`, `read`, `write`, `nearest`), and hook fan-outs (`register`, `level_tick`, `apply`, `joined`, `left`, `entity_tick`, `living_heal`, `living_death`, `living_drops`, `incoming_damage`, `damage_post`, `conversion`, `finalize_spawn`, `entity_size`, `render_living`, `entity_interact`, `change_target`, `explosion_detonate`, `reset`).
- `src/engine/animals/table.rs`: live flag table (`get`, `join`, `leave`, `set_downed`, `set_corpse`, `set_tamed`, `tick`, `reset`).
- `src/engine/animals/commands.rs`: `/foundry animals`, `/foundry animal ...`, `/foundry config mob ...` (op 2, delegating to slice functions).
- `src/core/animals/tests/camp.rs` and `src/core/animals/tests/data.rs`: S0 unit tests.

## Core stubs (`src/core/animals/` and `src/core/jade_view.rs`)

| File | Slice | Test module | Frozen signatures |
|---|---|---|---|
| `src/core/animals/knock.rs` | **A1** | `tests/knock.rs` | `struct Blow`, `enum Hit`, `pub fn knock(blow: &Blow, rules: &Settings, roll: u32) -> Hit`, `pub fn wake_at(now: u64, rules: &Settings, on_bed: bool) -> u64` |
| `src/core/animals/corpse.rs` | **A2** | `tests/corpse.rs` | `enum Stage`, `pub fn stage(corpse: &CorpseState) -> Stage`, `pub fn advance(corpse: &mut CorpseState, rate: f32, now: u64)`, `pub fn yield_factor(stage: Stage) -> f32`, `pub fn keeps_corpse(camp: &Camp, hunt: bool) -> bool`, `pub fn over_cap(died: &[u64], rules: &Settings) -> Option<usize>` |
| `src/core/animals/butcher.rs` | **A3** | `tests/butcher.rs` | `pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>)`, `pub(crate) fn stage(camp: &mut Camp, i: usize, job: &Job, w: &dyn World, cargo: &Counts, stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<(), Reason>`, `pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason>`, `pub fn efficiency(level: u32) -> f32` |
| `src/core/animals/tame.rs` | **T1** | `tests/tame.rs` | `pub fn chance(s: u32, wildness: f32) -> f32`, `pub fn colonist_may(def: &AnimalDef, s: u32) -> bool`, `pub fn may_attempt(def: &AnimalDef, data: &AnimalData, downed: bool, rules: &Settings, now: u64) -> bool`, `pub fn owner_of(data: &AnimalData) -> Option<Owner>`, `pub fn offspring_owner(parent: Option<Owner>, partner: Option<Owner>) -> Option<Owner>` |
| `src/core/animals/mobrules.rs` | **M1** | `tests/mobrules.rs` | `enum Behaviour`, `enum Reason`, `enum Group`, `const BLOCKABLE`, `struct MobRule`, `pub fn behaviour(data: Option<&MobRule>, saved: Option<&MobRule>) -> Behaviour`, `pub fn spawn_blocked(data: Option<&MobRule>, saved: Option<&MobRule>, reason: Reason) -> bool`, `struct Provoked { hit, allows, forget }` |
| `src/core/animals/herd.rs` | **H1** | `tests/jobs.rs` | `pub fn row(camp: &Camp, uuid: u128) -> Option<&HerdAnimal>`, `pub fn row_mut(camp: &mut Camp, uuid: u128) -> Option<&mut HerdAnimal>`, `pub fn upsert(camp: &mut Camp, animal: HerdAnimal)`, `pub fn forget(camp: &mut Camp, uuid: u128) -> bool`, `pub fn mark(camp: &mut Camp, uuid: u128, marks: Marks) -> bool`, `pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64)` |
| `src/core/animals/jobs.rs` | **H1** | `tests/jobs.rs` | `pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>)`, `pub(crate) fn stage(...) -> Result<(), Reason>`, `pub(crate) fn act(...) -> Result<bool, Reason>`, `pub(crate) fn permitted(camp: &Camp, c: &Colonist, job: &Job) -> bool`, `pub fn skill(level: u32) -> u32` |
| `src/core/animals/ranch.rs` | **H1** | `tests/jobs.rs` | `pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>)` (S0 Commit 2 skips babies and uses data-driven `breed_food`; H1 extends it) |
| `src/core/animals/hunger.rs` | **N1** | `tests/hunger.rs` | `struct Troughs { is_empty, fill, eat, remove }`, `enum Hunger`, `pub fn hunger_stage(data: &AnimalData, def: &AnimalDef, baby: bool) -> Hunger`, `pub fn advance(data: &mut AnimalData, def: &AnimalDef, baby: bool, dt: u64, rules: &Settings)`, `pub(crate) fn plan(...)`, `pub(crate) fn stage(...)`, `pub(crate) fn act(...)` |
| `src/core/animals/gather.rs` | **H2** | `tests/gather.rs` | `pub(crate) fn plan(...)`, `pub(crate) fn stage(...)`, `pub(crate) fn act(...)`, `pub fn waste_chance(s: u32) -> f32` |
| `src/core/animals/pens.rs` | **H3** | `tests/pens.rs` | `pub(crate) fn plan(...)`, `pub(crate) fn stage(...)`, `pub(crate) fn act(...)`, `pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64)`, `pub fn pen_of(camp: &Camp, uuid: u128) -> Option<u32>` |
| `src/core/animals/rescue.rs` | **H4** | `tests/rescue.rs` | `pub(crate) fn plan(...)`, `pub(crate) fn stage(...)`, `pub(crate) fn act(...)` |
| `src/core/animals/train.rs` | **H5** | `tests/train.rs`, `tests/decay.rs` | `pub(crate) fn plan(...)`, `pub(crate) fn stage(...)`, `pub(crate) fn act(...)`, `pub fn steps(trainable: Trainable) -> u8`, `pub fn can_learn(def: &AnimalDef, data: &AnimalData, trainable: Trainable) -> bool`, `pub fn learnt(data: &AnimalData, trainable: Trainable) -> bool`, `pub fn chance(s: u32, wildness: f32, bonded: bool) -> f32`, `pub fn decay(data: &mut AnimalData, def: &AnimalDef, now: u64) -> bool` |
| `src/core/animals/bond.rs` | **B1** | `tests/bond.rs` | `enum Cause`, `pub fn try_bond(data: &mut AnimalData, who: MasterRef, cause: Cause, roll: u32) -> bool`, `pub(crate) fn lost(camp: &mut Camp, data: &AnimalData, died: bool, now: u64)`, `pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64)` |
| `src/core/animals/allegiance.rs` | **R1** | `tests/allegiance.rs` | `enum Stance`, `enum Side`, `struct Relations { build }`, `pub fn relation(table: &Relations, owner: Side, other: Side) -> Stance`, `pub fn hostile_to(camp: &Camp, creature: &Creature) -> bool`, `pub fn hostile_taming_enabled() -> bool` |
| `src/core/animals/carried.rs` | **C1** | `tests/carried.rs` | `enum Pickup`, `pub fn pickup(flags: Flags, listed: bool, animal_category: bool, may_manage: bool) -> Pickup` |
| `src/core/animals/ui_tab.rs` | **U1** | `tests/ui_tab.rs` | `pub(crate) fn view(camp: &Camp, page: u8, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)>`, `pub(crate) fn apply(camp: &mut Camp, screen: Screen, click: &AnimalClick) -> Option<Screen>` |
| `src/core/animals/ui_animal.rs` | **U2** | `tests/ui_animal.rs` | `pub(crate) fn view(camp: &Camp, uuid: u128, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)>`, `pub(crate) fn hut_view(camp: &Camp, wp: u32, player: u128, live: &Live, scroll: u16) -> Option<(View, Targets)>` |
| `src/core/animals/volatile_oil.rs` | **F1** | `tests/volatile_oil.rs` | `pub const VOLATILE_OIL: &str`, `pub fn burn_ticks() -> u32`, `pub fn blast_radius(count: u32, rules: &Settings) -> Option<f32>` |
| `src/core/animals/creeper.rs` | **K1** | `tests/creeper.rs` | `struct Blast`, `pub fn death_blast(damage_type: &str, charged: bool, rules: &Settings) -> Option<Blast>` |
| `src/core/jade_view.rs` | **J1** | `tests/jade_view.rs` | `pub fn lines(flags: Flags, data: &AnimalData, owner_name: Option<&str>, now: u64) -> Vec<Line>` |

Note: `tests/trained.rs` is owned by **H6**.

## Engine stubs (`src/engine/animals/`)

| File | Slice | Frozen signatures |
|---|---|---|
| `src/engine/animals/downed.rs` | **A1** | `register(r)`, `joined(host, entity, kind)`, `incoming(level, event) -> Flow`, `death(host, event) -> Flow`, `damaged(level, event)`, `ticked(host, event)`, `healed(event) -> Flow`, `change_target(host, event) -> Flow`, `interact(host, event) -> Option<InteractionResult>`, `size(host, event)`, `level_tick(host, level, state, now)`, `knock_out(host, animal) -> bool`, `wake(host, animal) -> bool`, `reset()`. Note: A1 adds `downed::mark_forced(entity: u32)`, A2 calls it from `corpse::mark_kill`. |
| `src/engine/animals/lying_client.rs` | **A1** | `render(host, event)`, `posed(event)` |
| `src/engine/animals/corpse.rs` | **A2** | `register(r)`, `joined(host, entity, kind)`, `death(host, event) -> Flow`, `drops(host, event) -> Flow`, `incoming(level, event) -> Flow`, `ticked(host, event)`, `healed(event) -> Flow`, `interact(host, event) -> Option<InteractionResult>`, `level_tick(host, level, state, now)`, `mark_kill(host, animal, corpse)`, `set_rot(host, animal, permille) -> bool`, `reset()` |
| `src/engine/animals/butcher.rs` | **A3** | `slaughter(w, c, animal) -> Result<(), Reason>`, `butcher(w, c, body, table, factor) -> Result<(), Reason>`, `interact(host, event) -> Option<InteractionResult>` |
| `src/engine/animals/carry.rs` | **A3** | `carry(w, c, animal, to) -> Result<(), Reason>`, `joined(host, entity, kind)` |
| `src/engine/animals/tame.rs` | **T1** | `register(r)`, `joined(host, entity, kind)`, `interact(host, event) -> Option<InteractionResult>`, `attempt(w, c, animal, item) -> Result<bool, Reason>`, `conversion(host, event) -> Flow`, `baby(host, event) -> Flow`, `vanilla_tamed(host, event)`, `despawn(host, event)`, `force_tame(host, animal, player) -> bool`, `release(host, animal) -> bool`, `note(host, state, note)` |
| `src/engine/animals/revenge.rs` | **T1** | `damaged(level, event)`, `level_tick(host, level, state, now)`, `reset()` |
| `src/engine/animals/mobrules.rs` | **M1** | `register(r)`, `joined(host, entity, kind)`, `finalize(host, event) -> Flow`, `placement(host, event)`, `potential(host, event) -> Flow`, `change_target(host, event) -> Flow`, `incoming(level, event) -> Flow`, `damaged(level, event)`, `level_tick(host, level, state, now)`, `reset()` |
| `src/engine/animals/herd.rs` | **H1** | `joined(host, entity, kind)`, `level_tick(host, level, state, now)`, `note(host, state, note)`, `list(host, player) -> Vec<Text>`, `mark(host, animal, marks) -> bool` |
| `src/engine/animals/hunger.rs` | **N1** | `register(r)`, `ticked(host, event)`, `interact(host, event) -> Option<InteractionResult>`, `level_tick(host, level, state, now)`, `feed(w, c, animal, item) -> Result<(), Reason>`, `stock(w, c, at, item, count) -> Result<u32, Reason>`, `set_food(host, animal, permille) -> bool` |
| `src/engine/animals/gather.rs` | **H2** | `gather(w, c, animal, product, item) -> Result<(), Reason>`, `interact(host, event) -> Option<InteractionResult>`, `force_product(host, animal) -> bool` |
| `src/engine/animals/pens.rs` | **H3** | `level_tick(host, level, state, now)`, `leash(w, c, animal, on) -> Result<(), Reason>`, `restrict(w, animal, area)` |
| `src/engine/animals/rescue.rs` | **H4** | `level_tick(host, level, state, now)` |
| `src/engine/animals/train.rs` | **H5** | `attempt(w, c, animal, item, trainable) -> Result<bool, Reason>`, `force(host, animal, trainable) -> bool` |
| `src/engine/animals/trained.rs` | **H6** | `level_tick(host, level, state, now)`, `interact(host, event) -> Option<InteractionResult>` |
| `src/engine/animals/bond.rs` | **B1** | `register(r)`, `level_tick(host, level, state, now)`, `note(host, state, note)`, `force(host, animal, player) -> bool` |
| `src/engine/animals/allegiance.rs` | **R1** | `publish(camps)`, `change_target(host, event) -> Flow`, `incoming(level, event) -> Flow`, `reset()` |
| `src/engine/animals/goals.rs` | **R2** | `level_tick(host, level, state, now)` (guarding via `set_target`; no `register_goals` `AllyTarget` for datapack mobs) |
| `src/engine/animals/window.rs` | **U2** | `interact(host, event) -> Option<InteractionResult>`, `note(host, state, note)` |
| `src/engine/animals/volatile_oil.rs` | **F1** | `register(r)`, `detonate(host, event)`, `default_components(event)`, `level_tick(host, level, state, now)`, `reset()` |
| `src/engine/animals/creeper.rs` | **K1** | `register(r)`, `death(host, event) -> Flow`, `incoming(level, event) -> Flow`, `griefing(host, event)`, `explosion_start(host, event) -> Flow`, `level_tick(host, level, state, now)`, `reset()` |

## TBD (unmerged branches or owned by later UI slices)

- `src/engine/carryon.rs`: owned by **C1** (branch `foundry/carryon` not yet merged into main).
- `src/engine/jade.rs`: animal entity provider owned by **J1** (after `foundry/jade-plugin` merges; `core/jade_view.rs` stub is already in place).
- Town hall's **Animals** tab button: wired by **U1** (in `core/ui/` and `engine/hall.rs` when U1 fills `core/animals/ui_tab.rs`).
- `Screen::Animals`, `Screen::Animal`, `Screen::HutAnimals` joining `window_d_tests::every_screen`: added by **U1** (`Screen::Animals`) and **U2** (`Screen::Animal`, `Screen::HutAnimals`) once their `view()` stubs return `Some(...)`.
