# VILLAGES frozen interfaces (V2 seam)

Frozen by slice V2 on top of `specs/VILLAGES.md` (with R1–R3 applied). Slices V3, V4, V5 and V7 build in parallel on these types, fields, hooks and stub signatures.

Rules for downstream slices:
- Do not change any frozen type layout or stub signature below. If one is wrong, raise a non-blocking note to the lead.
- Do not edit `src/lib.rs`, `src/core/mod.rs`, `src/engine/villages.rs`, `src/engine/state.rs`, or the lang files (`assets/foundry_settlements/lang/{en_us,de_de}.json`).
- `src/engine/mod.rs` is edited only by V5 (for `apply_death` and passing `amount` to `Camp::attacked`).

## 1. Frozen types and saved state

### `src/core/strays.rs` (owned by V4)
```rust
pub enum StrayKind {
    Settler { skill: Work, level: u32 },
    Trader,
}

pub struct Stray {
    pub uuid: u128,
    pub name: String,
    pub what: StrayKind,
    pub dimension: String,
}

pub fn encode(strays: &[Stray]) -> String
pub fn decode(text: &str) -> Result<Vec<Stray>, String>
pub fn remove(strays: &mut Vec<Stray>, uuid: u128) -> bool
```

### `src/core/infected.rs` (owned by V5)
```rust
pub enum Stage {
    Turning,
    Zombie(u128),
    Cured(u128),
}

pub struct Infected {
    pub colonist: Colonist,
    pub stage: Stage,
    pub dimension: String,
    pub pos: Vec3,
    pub gear_key: Option<u128>, // serde(default, skip_serializing_if = "Option::is_none")
}

pub struct Restored {
    pub id: ColonistId,
    pub uuid: u128,
    pub name: String,
    pub dimension: String,
    pub pos: Vec3,
    pub gear_key: Option<u128>,
}
```

### `src/core/camp.rs` (V5 owns bite in `attacked` and turning roll in `kill_with`)
- `Colonist.bitten: Option<u64>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`)
- `Camp.infected: Vec<super::infected::Infected>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`)
- `Runtime.turning: Vec<ColonistId>` (V5: set before `w.kill` in `kill_with`, checked in `apply_death`)
- `Runtime.restored_gear: Vec<(u128, u128)>` (V5: `(colonist_uuid, gear_key)` queued by `infected::hire` for `village_infect::tick` to return gear from `state.cargo`)
- `Runtime.advancements: Vec<VillageAdvancement>` (V7: drained by `village_extras::tick`)
- `pub enum VillageAdvancement { HeroOfTheVillage, Trade }`

### `src/core/events.rs` (owned by V4)
- `Role::Settler { skill: Work, level: u32 }`
- `Role::Cured`
- `Role::hire_fee(&self) -> Option<u32>` (`Hireable` -> `Some(*fee)`, `Settler | Cured` -> `Some(0)`, others -> `None`)
- `Camp::join_guest` routes `Role::Settler { skill, level }` through the skill/level path and calls `super::infected::hire(self, uuid, now)` for `Role::Cured`.

### `src/engine/state.rs` (frozen by V2)
- `State.strays: Vec<crate::core::strays::Stray>` (saved under NBT key `"strays"`, defaults empty on old saves)
- `State.villages_converted: bool` (saved under NBT key `"villages_converted"`, defaults `false` on old saves; V3 sets it after telling ops `villagers_converted` once)

### `src/engine/villages.rs` (frozen by V2)
- `pub fn forget(uuid: u128)` — removes `uuid` from V1's join queue (called by V5 before discarding a vanilla-cured villager).
- `drain` enforces the 4-per-tick conversion cap (`MAX_CONVERTS_PER_TICK = 4`) and calls `village_convert::convert` for each drained `Drain::Convert` entry; excess entries remain queued for later ticks.

## 2. Frozen stub signatures by owning slice

### V3 — conversion, stray interaction, lightning protection
| File | Signature | Called from |
|---|---|---|
| `src/core/village_convert.rs` | *(empty module declared in `core/mod.rs`)* | `engine/village_convert.rs` |
| `src/engine/village_convert.rs` | `pub fn convert(host: &mut dyn ServerHost, level: LevelRef, dimension: &str, entity: EntityRef, uuid: u128, kind: &str)` | `engine/villages.rs::drain` (<= 4/tick, state free) |
| `src/engine/village_convert.rs` | `pub fn conversion(kind: &str, outcome: &str) -> Flow` | `lib.rs::living_conversion_pre` (must not lock state) |
| `src/engine/village_convert.rs` | `pub fn interact(host: &mut dyn ServerHost, event: &EntityInteractEvent<'_>) -> Option<InteractionResult>` | `lib.rs::entity_interact` when `event.kind == engine::COLONIST` (use `try_with_state`) |
| `src/engine/village_convert.rs` | `pub fn reset()` | `lib.rs::server_stopped` |

### V4 — stray adoption, hiring, caravans
| File | Signature | Called from |
|---|---|---|
| `src/core/strays.rs` | `pub fn adopt(strays: &mut Vec<Stray>, camps: &mut [Camp], w: &mut dyn World, now: u64) -> usize` | `engine/mod.rs::level_tick` every `traders::SCAN` ticks before the camp loop (outside `Camp::trade_tick`; sets `state.dirty = true` when `> 0`) |

### V5 — infection and cure (and MOBS 6.2 doctor cure)
| File | Signature | Called from |
|---|---|---|
| `src/core/infected.rs` | `pub fn turn(camp: &mut Camp, id: ColonistId, dimension: &str, pos: Vec3, gear_key: Option<u128>) -> bool` | `engine/mod.rs::apply_death` (and MOBS/INFESTATION) |
| `src/core/infected.rs` | `pub fn restore(camp: &mut Camp, index: usize) -> Option<Restored>` | `engine/village_infect.rs` (zombie death, peaceful close) |
| `src/core/infected.rs` | `pub fn cured(camp: &mut Camp, zombie_uuid: u128, guest_uuid: u128, now: u64) -> bool` | `engine/village_infect.rs` (vanilla cure and doctor cure) |
| `src/core/infected.rs` | `pub fn hire(camp: &mut Camp, guest_uuid: u128, now: u64) -> Option<ColonistId>` | `core/events.rs::Camp::join_guest` for `Role::Cured` |
| `src/core/infected.rs` | `pub fn guest_died(camp: &mut Camp, guest_uuid: u128) -> Option<Restored>` | `engine/village_infect.rs::living_death` for a `Stage::Cured` guest |
| `src/engine/village_infect.rs` | `pub fn finalize_spawn(dimension: &str, kind: &str, reason: SpawnReason, pos: [f64; 3])` | `lib.rs::finalize_spawn` in every mode (must not lock state) |
| `src/engine/village_infect.rs` | `pub fn joined(host: &mut dyn ServerHost, event: &EntityJoinLevelEvent<'_>)` | `lib.rs::entity_join_level` in every mode (must not lock state) |
| `src/engine/village_infect.rs` | `pub fn tick(host: &mut dyn ServerHost, level: LevelRef)` | `engine/mod.rs::level_tick` on every level, **before** `villages::drain` and before the overworld-only return (state free) |
| `src/engine/village_infect.rs` | `pub fn living_death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) -> bool` | `lib.rs::living_death` **before** ordinary colonist/guest death (use `try_with_state` / defer); returning `true` skips `colonist_died` |
| `src/engine/village_infect.rs` | `pub fn cured(host: &mut dyn ServerHost, level: LevelRef, zombie_uuid: u128) -> bool` | MOBS 6.2 doctor cure (and internal vanilla cure) |
| `src/engine/village_infect.rs` | `pub fn reset()` | `lib.rs::server_stopped` |

`src/core/tests/infected_tests.rs` is declared as `mod infected_tests;` in `src/core/tests.rs` and left empty for V5.
`engine::apply_death` is `pub(crate)` for V5.

### V7 — world datapack, advancements, bell recipe, guide page
| File | Signature | Called from |
|---|---|---|
| `src/engine/village_extras.rs` | `pub fn tick(host: &mut dyn ServerHost)` | `engine/mod.rs::level_tick` on every overworld tick after `with_state` releases the lock (runs even with no camp) |
| `src/engine/village_extras.rs` | `pub fn reset()` | `lib.rs::server_stopped` |

## 3. Tick and hook ordering guarantees

1. `engine::level_tick` runs `village_infect::tick(host, level)` **before** `villages::drain(host, level)`, both ahead of the overworld-only return (R3).
2. `lib.rs::living_death` runs `village_infect::living_death(host, event)` **before** `engine::colonist_died`.
3. `engine::apply_death` removes dead strays from `state.strays` and marks `state.dirty = true`; deferred deaths drain before the `state.camps.is_empty()` save check so stray deaths persist even in a world with no camp.
4. `core::strays::adopt` runs every `traders::SCAN` ticks outside `Camp::trade_tick` and before the camp loop, so empty camps adopt settlers and arrival notes deliver on the same tick.
5. `village_extras::tick` runs after `with_state` releases the lock on every overworld tick, including worlds with no camp.

## 4. Lang keys shipped in V2 (`en_us.json` and `de_de.json`)

- Messages: `stray_homeless`, `settler_arrived`, `villagers_converted`, `colonist_infected`, `colonist_zombie_died`, `colonist_cured`, `trader_stayed` (under `message.foundry_settlements.*`; `villages_vanilla_on`, `villages_vanilla_off`, `villages_pack_failed`, and `pack.foundry_settlements.no_villages` were already added by V1).
- Trade window rows (V4): `gui.foundry_settlements.trade.settler` (`"Settler: %s %s"`), `gui.foundry_settlements.trade.cured` (`"Cured: %s"`).
- Guide page (V7 `engine/guide_pages.rs`, add `("villages", 5)` to `PAGES`): `guide.foundry_settlements.villages` and `guide.foundry_settlements.villages.0` .. `.4`.
