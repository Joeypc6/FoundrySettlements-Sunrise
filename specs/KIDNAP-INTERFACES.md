# KIDNAP Interfaces (frozen by K1)

Frozen data structures, stubs, `World` methods, `Camp`/`Colonist` fields, and `Rules` keys that KIDNAP K1 establishes for the later KIDNAP slices (`specs/KIDNAP.md` section 10). Later slices fill in their own stub modules and marked blocks without changing these signatures unless coordinated.

## 1. Shared Core Types (`src/core/kidnap.rs`, `src/core/captivity.rs`)

### `core/kidnap.rs` (record part owned by K1)
- Flags on `KidnappedRecord.flags`:
  - `pub const FLAG_DEMAND_MADE: u8 = 1 << 0;`
  - `pub const FLAG_RUMOUR_USED: u8 = 1 << 1;`
  - `pub const FLAG_OUTPOST_RESCUE: u8 = 1 << 2;`
  - `pub const FLAG_ESCAPED: u8 = 1 << 3;`
  - `pub const FLAG_DEATH_NEWS_ROLLED: u8 = 1 << 4;`
- Types:
  - `pub enum DeathCause { Wounds, Executed, Walked, Outpost, Raid }`
  - `pub enum CaptiveState { Held, Escorted { player: u128 }, Escaping { arrives: u32, safe: bool }, Turned { raids: u8 }, Betrayed { entity: u128 }, Dead { cause: DeathCause } }`
  - `pub enum NewsKind { Alive, Unknown, Dead, Joined }`
  - `pub struct News { pub what: NewsKind, pub hour: u32 }`
  - `pub struct Demand { pub amount: u32, pub until: u32 }`
  - `pub struct Rumour { pub due: u32 }`
  - `pub struct Reveal { pub pos: Pos, pub until: u32, pub named: bool, pub guards: u8, pub built: bool, pub sleeper: bool, pub spied: bool }`
  - `pub struct KidnappedRecord { pub info: Kidnapped, pub colonist: Colonist, pub look: u128, pub state: CaptiveState, pub state_hour: u32, pub hours: u32, pub rem: u16, pub done: u32, pub seen_at: u64, pub news: News, pub demand: Option<Demand>, pub rumour: Option<Rumour>, pub reveal: Option<Reveal>, pub flags: u8 }`
  - `KidnappedRecord::new(info: Kidnapped, colonist: Colonist, look: u128, now: u64) -> KidnappedRecord`
  - Serde backwards compatibility: R6 saves (`{ info, colonist }`) deserialize with `state = Held`, `hours = 0`, `news = Alive`, `look = colonist.look_id()`, `seen_at = info.since`; if `info.demanded` was already true without `FLAG_DEMAND_MADE`, `demand` gets `Some(Demand { amount: info.ransom, until: 24 })` and `flags |= FLAG_DEMAND_MADE`.

### `core/captivity.rs` (owned by K1)
- Constants:
  - `pub const HOUR_TICKS: u64 = 1000;`
  - `pub const HOURS_PER_DAY: u32 = 24;`
  - `pub const ALIVE_NEWS_HOURS: u32 = 72;`
  - `pub const PAST_CAP: usize = 16;`
  - Purpose domain separators for deterministic rolls: `PURPOSE_TEND`, `PURPOSE_DAILY`, `PURPOSE_MAX_DAYS`, `PURPOSE_WALK_DEATH`, `PURPOSE_DEATH_NEWS`, `PURPOSE_DEMAND_HOUR`, `PURPOSE_RUMOUR`, `PURPOSE_SLEEPER`, `PURPOSE_STRANGER`, `PURPOSE_OUTPOST_BEARING`.
- Types:
  - `pub struct Past { pub id: u32, pub name: String, pub faction: u8, pub news: NewsKind, pub day: u32 }`
  - `pub struct AdvanceCtx { pub world_seed: u64, pub camp_seed: u64, pub has_tied_kin: bool }`
  - `pub enum StepEvent { LearnedDeath, ArrivedHome }`
  - `pub struct CaptiveRt { pub seen_at: Option<u64>, pub pay_queue: Vec<(u32, u128)>, pub spy_queue: Vec<(u32, u128, bool)>, pub quest_queue: Vec<(String, u128)> }`
- Core functions:
  - `pub fn mix(world_seed: u64, camp_seed: u64, record_id: u32, since: u64, purpose: u64, step: u32) -> u64`
  - `pub fn roll(world_seed: u64, camp_seed: u64, record_id: u32, since: u64, purpose: u64, step: u32) -> body::Rng`
  - `pub fn is_permanent_enemy(faction: u8) -> bool`
  - `pub fn paused_for_event(record: &KidnappedRecord) -> bool`
  - `pub fn known_status(record: &KidnappedRecord) -> NewsKind`
  - `pub fn known_status_line(camp: &Camp, faction: u8, status: NewsKind) -> Line`
  - `pub fn add_ticks(record: &mut KidnappedRecord, delta_ticks: u64)`
  - `pub fn advance(record: &mut KidnappedRecord, rules: &Rules, ctx: AdvanceCtx) -> Vec<StepEvent>`
  - `pub fn social_pass(camp: &mut Camp, w: &mut dyn World, now: u64)`
  - `pub fn close_record(camp: &mut Camp, idx: usize, news: NewsKind, now: u64)`
  - `pub fn restore_home(camp: &mut Camp, w: &mut dyn World, idx: usize, now: u64) -> bool`
  - `pub fn prune(camp: &mut Camp)`
  - `pub fn take_colonist(camp: &mut Camp, w: &mut dyn World, id: ColonistId, faction: u8, now: u64) -> Result<Line, Line>`
  - `pub fn find_record(camp: &Camp, name: &str) -> Option<usize>`
  - `pub fn age_record(camp: &mut Camp, name: &str, hours: u32, world_seed: u64, now: u64) -> Result<Line, Line>`
  - `pub fn set_fate(camp: &mut Camp, w: &mut dyn World, name: &str, what: &str, now: u64) -> Result<Line, Line>`
  - `pub fn known_lines(camp: &Camp) -> Vec<Line>`
  - `pub fn truth_lines(camp: &Camp) -> Vec<Line>`
  - `pub fn pick_recruit_name<'a>(camp: &Camp, names: &[&'a str]) -> &'a str`

### `Camp`, `Colonist`, `World`, and `Rules` additions (owned by K1)
- `Colonist`:
  - `pub look_uuid: Option<u128>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`), helper `pub fn look_id(&self) -> u128`
  - `pub sleeper: Option<super::rumour::Sleeper>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`)
  - `pub child_until: Option<u64>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`), helper `pub fn is_child(&self, now: u64) -> bool`
- `Camp`:
  - `pub captive_clock: u64` (`#[serde(default)]`)
  - `pub past: Vec<super::captivity::Past>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`)
  - `pub kin: Vec<super::kinship::Tie>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`)
  - `pub ruins: Vec<super::prison_camp::Ruins>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`)
  - `pub quests: Vec<super::captive_quests::CaptiveQuest>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`)
- `Camp::rt` (`Runtime`):
  - `pub rules: super::rules::Rules` (copied from `state.rules` each tick in `engine/mod.rs` and in `commands::with_view`)
  - `pub captivity: super::captivity::CaptiveRt`
- `World` trait (`src/core/mod.rs`, `src/engine/world.rs`):
  - `fn managers_online(&self, perms: &permissions::Permissions, owner: u128) -> bool` (default calls `self.any_online(&perms.managers(owner))`)
  - `fn world_seed(&self) -> u64` (default `0`; `SunriseWorld` returns `self.level.seed(&**host).unwrap_or(0) as u64`)
- `Rules` (`src/core/rules.rs`):
  - All 58 KIDNAP settings from `specs/KIDNAP.md` section 9 (captivity fate/body/ransom/rumour/outpost/sleeper/spy/stranger/debug, kinship/romance, 16 `mood_<key>` defs, and 4 K4 child/birth keys).

---

## 2. Stub Modules and Owning Slices

### K2 — `src/core/captive_thoughts.rs`
Owns: taken, home, confirmed death, and turned thoughts by strongest tie (`lover > family > friend > rival > colonist`), using `Rules::mood_*`.

```rust
pub fn on_taken(camp: &mut Camp, taken: ColonistId, now: u64);
pub fn refresh_held(camp: &mut Camp, now: u64);
pub fn on_home(camp: &mut Camp, id: ColonistId, now: u64, from_outpost: bool);
pub fn on_learned_death(camp: &mut Camp, record_id: u32, name: &str, now: u64);
pub fn on_learned_turned(camp: &mut Camp, record_id: u32, now: u64);
pub fn clear_turned(camp: &mut Camp, record_id: u32);
```
K1 behavior: `on_taken`, `refresh_held`, `on_home` delegate to R6's `kidnap::{on_taken, refresh_thoughts, on_home}`; `on_learned_death` removes taken thoughts by key+source and adds a "died in captivity" memorial; `on_learned_turned` removes taken thoughts by key+source; `clear_turned` is a no-op.

### K3 — `src/core/kinship.rs`
Owns: family ties, join ties, daily romance and breakups, `foundry kin`.

```rust
pub const KIN_CAP: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TieKind { Lover, ParentOf, Sibling }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tie { pub a: ColonistId, pub b: ColonistId, pub kind: TieKind }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation { Lover, Parent, Child, Sibling }

pub fn relation(ties: &[Tie], from: ColonistId, to: ColonistId) -> Option<Relation>;
pub fn has_live_tie(camp: &Camp, target: ColonistId) -> bool;
pub fn on_join(camp: &mut Camp, joined: ColonistId, seed: u64);
pub fn daily_pass(camp: &mut Camp, now: u64, seed: u64);
pub fn on_death(camp: &mut Camp, dead: ColonistId);
```
K1 behavior: `relation` and `has_live_tie` are working pure queries over `Camp.kin`; `on_join` and `daily_pass` are no-ops; `on_death` drops `TieKind::Lover` ties involving `dead`.

### K5 — `src/core/ui/social.rs`
Owns: seventh body-sheet tab (Social: Taken, Partner and family, Friends, Rivals, Others).

```rust
pub fn build(b: &mut Rows<'_>, c: &Colonist);
```
K1 behavior: no-op stub (K5 wires `body::TABS = 7`, `CONFIRM = 7`, `paper::tabs`, `family.png` texture, and calls `social::build`).

### K6 — `src/core/ransom.rs`
Owns: captive-time ransom demand roll, one-day captive-time deadline, queued payment.

```rust
pub fn pass(camp: &mut Camp, w: &mut dyn World, now: u64);
pub fn queue_pay(camp: &mut Camp, record_id: u32, player: u128) -> Result<(), Line>;
```
K1 behavior: `pass` is a no-op (R6's `kidnap::ransom_pass` stays active until K6 replaces it); `queue_pay` pushes `(record_id, player)` onto `camp.rt.captivity.pay_queue`.

### K7a — `src/core/prison_camp.rs`
Owns: guarded outpost placement, guards, captive entity, rescue/escort, expiry, and `Camp.ruins` block restoration.

```rust
pub const RUINS_CAP: usize = 4;
pub const RUINS_BLOCKS_CAP: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedBlock {
    pub pos: Pos,
    pub block: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ruins {
    pub origin: Pos,
    pub blocks: Vec<SavedBlock>,
}

pub fn pass(camp: &mut Camp, w: &mut dyn World, now: u64);
pub fn reveal_now(camp: &mut Camp, record_id: u32, world_seed: u64) -> Result<Pos, Line>;
```
K1 behavior: `pass` is a no-op; `reveal_now` returns an unsupported error.

### K7b — `src/core/rumour.rs`
Owns: daily rumour roll, carrier "?" / messenger, letter window, spy offer, sleeper loyalty and betrayal.

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sleeper {
    pub faction: u8,
    pub due: u64,
}

pub fn pass(camp: &mut Camp, w: &mut dyn World, now: u64);
pub fn trigger_betrayal(camp: &mut Camp, w: &mut dyn World, id: ColonistId, now: u64) -> Result<Line, Line>;
```
K1 behavior: `pass` is a no-op; `trigger_betrayal` checks `c.sleeper.is_some()` and returns an error until K7b implements the `turned_raider` transition.

### K8 — `src/core/markers.rs`
Owns: player-visible captive/quest map markers (`MapMarker`) and engine `MarkerSink` trait.

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapMarker {
    pub id: String,
    pub pos: Pos,
    pub dimension: String,
    pub label: Line,
    pub colour: u32,
    pub hours_left: u32,
}

pub fn markers(camp: &Camp) -> Vec<MapMarker>;
```
K1 behavior: `markers` returns an empty `Vec`.

### K9 — `src/core/captive_quests.rs`
Owns: rescue quest and unknown-person quest (`Camp.quests`).

```rust
// How many quests may run at once is the rule `cap_quests` (`camp.cap_of(Cap::Quests)`, 2 by default; quests of the board in `quests.rs` count too).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuestKind { Rescue, Stranger }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrangerCaptive { pub seed: u64, pub faction: u8 }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptiveQuest {
    pub kind: QuestKind,
    pub record: Option<u32>,
    pub stranger: Option<StrangerCaptive>,
    pub reveal: Option<super::kidnap::Reveal>,
    pub until: u64,
}

pub fn pass(camp: &mut Camp, w: &mut dyn World, now: u64);
```
K1 behavior: `pass` is a no-op.

### K10 — `src/core/turned.rs`
Owns: turned captives returning as named raiders, first-sight `Joined`, killed/captured/fled outcomes.

```rust
pub const MAX_RAIDS: u8 = 3;
pub const MAX_DAYS: u32 = 40;

pub fn pick_for_raid(camp: &Camp, faction: u8) -> Option<u32>;
pub fn on_spotted(camp: &mut Camp, record_id: u32, now: u64);
pub fn on_killed(camp: &mut Camp, record_id: u32, now: u64);
pub fn on_captured(camp: &mut Camp, record_id: u32, cot: Pos, now: u64) -> Option<ColonistId>;
pub fn on_raid_ended(camp: &mut Camp, record_id: u32);
```
K1 behavior: `pick_for_raid` and `on_captured` return `None`; the other callbacks are no-ops. (K1's `captivity::social_pass` already closes `Turned` records after `MAX_RAIDS` raids or `MAX_DAYS` captive days.)

---

## 3. Marked Blocks in Shared Files

Shared files carry `// KIDNAP (begin)` / `// KIDNAP (end)` markers so later slices add entries cleanly:
- `src/core/mod.rs`: module declarations and `World` methods (`managers_online`, `world_seed`).
- `src/core/camp.rs`: `Colonist` fields (`look_uuid`, `sleeper`, `child_until`), `Runtime` fields (`rules`, `captivity`), `Camp` fields (`captive_clock`, `past`, `kin`, `ruins`, `quests`), and `captivity::social_pass` call in `Camp::tick`.
- `src/core/rules.rs`: all KIDNAP `Rules` fields, defaults, `KEYS`, `int_mut`, `bool_mut`.
- `src/core/ui/mod.rs`: `pub mod social;` declaration.
- `src/core/tests.rs`: `mod captivity_tests;` and `Mock::seed` / `world_seed`.
- `src/engine/mod.rs`: `camp.rt.rules = state.rules.clone();` and captive name skipping in `visitors`.
- `src/engine/world.rs`: `SunriseWorld::world_seed`.
- `src/engine/citizens.rs`: `look_traits` using `c.look_id()`.
- `src/engine/commands.rs`: `foundry captives`, `foundry captive take`, `foundry captive truth`, `foundry captive age`, `foundry captive fate`, and captive-safe name picking in `recruit_one`.
