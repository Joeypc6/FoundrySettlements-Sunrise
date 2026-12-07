# TS2-rot-ledger: food and body-part rot through a camp-side ledger, corpse clock, food poisoning

Rows: FEATURES 75 (rot and spoilage). Research: `E-environment.md` section 5. Inputs: `TS1-temperature.md` (`Camp::temp_at`), `TS3-icebox.md` (ice box internal temperature; refuses nothing here), `TS2-deterioration.md` (shares the `Lot` type defined here). Conventions as in `RM1-dining.md`.

**Lead decisions 2026-12-06:** D5 rot through **a camp-side ledger per container (ages per stack bucket)**; D9 Foundry day = 24000 ticks and 1 the colony sim day = 1 Minecraft day for all timers; D10 numbers verified against the colony-sim wiki or marked.

## Verification status of the numbers

| Item | Value | Status |
|---|---|---|
| Rot stops at/below 0 C, slows between 0 and 10 C | | **verified qualitatively** (wiki Food: "Above 0 C stored food spoils; below 10 C spoilage slows"; wiki Corpse: "Rot begins above 0 C; refrigeration between 1 and 9 C slows rot") |
| Rate curve = linear 0 -> 1 between 0 and 10 C, 1 above | `rate(T)` | **unverified shape** (a third-party code-analysis page says linear, 50 % at 5 C; wiki Food says "factor of 1/temp" which is vague; the dedicated Rot/Spoilage wiki pages return 404) |
| Days to rot at rate 1 | simple/fine/lavish meal 4; raw meat 2 (research had 4: **corrected**); raw fish 2; eggs 15; potatoes 30; rice 40; corn 60; berries 14; hay 60; agave 25; fungus 40; pemmican 70; milk 14; nutrient paste 0.75 | **verified** (wiki Food comparison table, fetched 2026-12-06) |
| Spoiled food **disappears** | | **verified** (wiki Food: "Spoiled food: it disappears permanently"; it is not eaten; the game shows a message). Research proposed `rotten_flesh`; **replaced** by disappearance |
| Corpse: rots after 2.5 days above 0 C, desiccates 2.5 days after that; refrigeration/freezing slow/stop | 2.5 + 2.5 | **verified** (wiki Corpse) |
| Observed corpse mood, rot gas, bile | magnitudes | **unverified** (wiki gives none) |
| Food poisoning chances (raw 1-4 %, mostly 2 %; corpse 5 %; cooked: two rolls; cook-skill table; stage durations and multipliers) | see below | **verified** (wiki Food poisoning, fetched 2026-12-06) |
| Kitchen-cleanliness roll formula sign | `(cleanliness + 2) x 0.05 / 3`, 0..5 %, outdoors 2 % | **verified formula, sign contradictory on the wiki** (page text says cleanliness above -2 prevents it); **speccer choice**: dirtier = more poison (below) |
| Body-part rot days | 4 (= existing `body::ROT_DAYS`) | **unverified**, kept (existing tuning; wiki has no entry for loose organs) |

## Behaviour

### 1. Rot rate and clock
`rate(T) = 0` for `T <= 0`; `T / 10` for `0 < T < 10`; `1` for `T >= 10` **(shape unverified, constants in `perish.rs`)**. A lot has `rot` in 0..1 (fraction of its rot life used). Progress over `dt` ticks: `rot += rate(T) * dt / (days * 24000)`. Rot life by item (`perish::rot_days(item) -> Option<f32>`, None = never rots), wiki rows mapped to vanilla ids (**the mapping is a speccer choice**, source rows [wiki Food]):

| RW row (days) | Foundry/vanilla ids |
|---|---|
| Meals 4 | `bread`, `baked_potato`, `cooked_beef`, `cooked_porkchop`, `cooked_chicken`, `cooked_mutton`, `cooked_cod`, `cooked_salmon`, `cooked_rabbit`, `mushroom_stew`, `beetroot_soup`, `rabbit_stew`, `pumpkin_pie` |
| Raw meat 2 | `beef`, `porkchop`, `chicken`, `mutton`, `rabbit` |
| Raw fish 2 | `cod`, `salmon`, `tropical_fish`, `pufferfish` |
| Eggs 15 | `egg` |
| Potatoes 30 | `potato`, `poisonous_potato`, `carrot`, `beetroot` |
| Rice 40 | `wheat` (grain) |
| Berries 14 | `apple`, `sweet_berries`, `glow_berries`, `melon_slice`, `chorus_fruit` |
| Hay 60 | `hay_block` |
| Pemmican 70 | `dried_kelp`, `cookie` |
| never | everything else incl. `golden_apple`, `rotten_flesh`, `spider_eye`, `milk_bucket` (not stackable), all non-food |
`honey_bottle` never rots. Nutrient-paste equivalents do not exist.

Body parts (`Kind::natural_item()` ids, the `part_*` items): `PART_ROT_DAYS = 4.0` (= `body::ROT_DAYS`, unchanged). Corpses (clock, section 5): 2.5 + 2.5 [wiki].

### 2. The ledger (D5)
Per container position a list of **lots**; a lot is a bucket of items of one id with the same rot (merge when `|rot_a - rot_b| < 0.02`, `|hp_a - hp_b| < 0.02`, the same quality and the same `poisoned` status (`bad == 0` on both or `bad == n` on both, otherwise kept apart), so ages stay accurate to 2 % of the life; at most 8 lots per item per container, extra lots merge into the nearest by rot):
```rust
pub struct Lot { pub n: u32, pub rot: f32, pub bad: u32 /*poisoned items*/, pub hp: f32 /*1.0 = new; TS2-deterioration*/, pub q: Option<u8> /*quality index if known*/, pub born: u64 }
pub struct Ledger { pub boxes: Vec<(Pos, BTreeMap<String, Vec<Lot>>, u64 /*last update*/)>, pub cursor: usize }
```
Operations (all pure over `Ledger`, the engine passes counts):
- `put_new(pos, item, n, now, bad)`: a cook/crop/butcher output enters a container: new lot `rot = 0`.
- `take(pos, item, n) -> Vec<Lot>`: removes **oldest first** (colonists eat/haul the oldest first so stock turns over, **speccer choice**); the lots travel in the hauler's `carry` and `put(pos, item, lots)` merges them at the destination, so a haul keeps its age (hauling takes no rot time; **speccer choice**; the carry time is ignored).
- `reconcile(pos, counts)`: real count > ledger total: the surplus becomes a fresh lot (accepted: items a player put in by hand are reborn); real < ledger: remove from the **freshest** lots first (unknown who took what; conservative for the player).
- `eat(pos, item, rng) -> Option<Meal{ poisoned: bool }>`: takes 1 from the **oldest** lot; poisoned with probability `lot.bad / lot.n` ("chance spread over the stack" [wiki]); `bad -= 1` when poisoned.
- `advance(pos, temp_c, dt) -> Spoiled`: advances every lot; a lot with `rot >= 1.0` and a food id is **removed from the ledger and from the container** (engine `take` of `n`), and counted in `Spoiled { item, n }`; a part lot stays (it is rotten but present: `PartItem` condition reads `rot`).
- `age_days(lot, item) -> f32`: `rot * days`, which is how `PartItem.age_days = lot.rot * PART_ROT_DAYS` is set when a part is withdrawn (body.rs untouched; its `Storage::Container = 0.5` multiplier is no longer used by the camp, only by tests).

### 3. Tick pass
Every 120 ticks the camp advances up to **8 containers** round robin (`cursor`), each by its own elapsed `now - last` (so slow rotation of far boxes is exact). Containers tracked: `rt.stockpiles`, every ice box (TS3), kitchen chests (stations' output containers); containers found by reconcile and absent for 12000 ticks are dropped. Temperature of a container: **if the position is an ice box with ice: its internal temperature (TS3: -4 C packed, -10 C blue, -1 C ice)**; else `Camp::temp_at(pos)` (room `t_c` or outdoor). Spoiled food: notice once per box per pass to the camp (`Reason::Note`-free: a chat line "6 bread spoiled in the stockpile at (x y z)" and a counter on the colony page); also an automatic `RequestKind::Food` request is **not** raised.
Cost: 8 `container()` reads per 120 ticks; ledger size bounded (`<= 8 lots x item types x containers`).

### 4. Cooking and poisoning
- **Raw eating** (`eat` of raw food, only when a colonist has nothing else): 2 % for raw meat/fish/eggs; 0 % for plants **(speccer choice; wiki says 1-4 % depending on food type)**; corpses 5 % (not eaten here).
- **Cooked batch** (cook's `CookUnload` takes a batch of `k` meals): two rolls [wiki]: roll 1 kitchen: `p1 = 0.05 x clamp(-c, 0, 1)` where `c` = `Room.stats.cleanliness` of the kitchen (Foundry cleanliness 0 spotless .. -1 filthy; **sign = dirtier is worse, speccer choice**; equals the wiki's `(c_rw + 2) x 0.05 / 3` on the wiki's own scale with `c_rw = 1 + 3c` when read as "chance falls as c_rw rises", which is the only reading consistent with the prose); outdoors `p1 = 0.02` [wiki]. Roll 2 only if roll 1 fails: cook-skill table [wiki] by `s = clamp((level - 1) x 2, 0, 20)` (Foundry level 1..10 -> RW skill 0..18, **speccer choice**): s0 5 %, 1 4 %, 2 3 %, 3 2 %, 4 1.5 %, 5 1 %, 6 0.5 %, 7 0.25 %, 8 0.15 %, 9-20 0.1 %. A poisoned batch sets `bad = k`.
- **Poisoned eater** gets state `Poison { start }` (new `core/poison.rs`; saved with `#[serde(default)]`), 24000 ticks [wiki "24 hours"]: stages by time since onset: initial 0-4000, major 4000-20000, recovering 20000-24000 [wiki]. Multipliers [wiki]: pain +0.20 / +0.40 / +0.20; consciousness x0.6 / 0.5 / 0.6; moving x0.8 / 0.5 / 0.8; manipulation x0.9 / 0.8 / 0.9; blood filtration x0.95 / 0.85 / 0.95; eating speed x0.5 / 0.3 / 0.5. Vomiting with mean time between vomits 0.3 / 0.2 / 0.4 days (7200 / 4800 / 9600 ticks, exponential): each vomit places a `foundry_settlements:vomit` block at the feet (RM3-wiring) and drops hunger by 30 points (**speccer choice**). Applied through the same capacities hook as TS1-comfort-health (`poison::apply`).
- Mood: a poisoned colonist gets the thought "Food poisoning" raw -3 for the episode **(unverified, speccer choice)**, x2 scale.

### 5. Corpse clock (minimal; theme C owns where bodies lie)
> **SUPERSEDED by `B-corpses.md` (REVIEW 2026-12-06):** corpses live in `Camp.corpses` (blocks + records), not in `Ledger.corpses`; the observed-corpse thoughts are -4 fresh / -6 rotting raw (wiki-verified, 4-block radius, 0.5 day), not -4/-8 at 5 blocks; the corpse beauty is -50. TS2 keeps only the `perish::rate`/`needs_freezer` predicate and the 120-tick pass hook. The paragraph below is history.

`Ledger.corpses: Vec<Corpse { pos, name, rot }>` registered by the death routine (`perish::register_corpse`); `rot` advances with `rate(temp_at(pos))` over 2.5 days to **rotting** (stage 1) and 5 days to **desiccated** (stage 2, skeleton; stops mood/filth) [wiki]. A rotting corpse within 5 blocks of a colonist with sight: thought "Observed corpse" raw -4 fresh / -8 rotten **(unverified magnitudes)**; beauty/cleanliness via the existing `foundry_settlements:corpse` id (-25 / -3) when the corpse is a placed block. Frozen or in an ice box: rate 0. No rot gas / bile / lung rot.

### 6. Body parts only in freezers
`perish::needs_freezer(item) -> bool` = natural part ids and `foundry_settlements:corpse`. Rule enforcement (haul destination, complaints) is **TS3-icebox**; here the ledger just exposes the predicate and lets such lots rot at the container's temperature (1x outdoors in the open, 0 in a freezer).

## Data model

As above plus `core/poison.rs`:
```rust
pub struct Poison { pub start: u64 }   // Option<Poison> on Colonist, #[serde(default)]
pub enum PStage { Initial, Major, Recovering }
pub fn stage(p: &Poison, now: u64) -> Option<PStage>;   // None after 24000
pub fn mods(s: PStage) -> PoisonMods { pain, consciousness, moving, manipulation, filtration, eating }
pub fn p_kitchen(cleanliness: Option<f32>) -> f32;      // None = outdoors 0.02
pub fn p_cook(level: u32) -> f32;
pub fn roll_batch(rng: &mut Rng, cleanliness: Option<f32>, level: u32) -> bool;
pub fn vomit_due(rng: &mut Rng, s: PStage, ticks: u32) -> bool;
```
Save format: `Ledger` serialised as `Vec`s (no map with array keys); older saves load with an empty ledger.

## Owned files

- New: `src/core/perish.rs` (ledger, rates, tables, corpse clock; `Lot` is also used by TS2-deterioration), `src/core/poison.rs`, `src/core/tests/perish_tests.rs`, `src/core/tests/poison_tests.rs` (declared inside their modules), `src/engine/perish.rs` (the adapter: reads `World::container`, performs `take` of spoiled food through the existing `World::take`, chat notices).
- Shared hunks (integration commit): `camp.rs` (`rt.ledger`, the 120-tick pass, `on_take/on_put` calls in the haul job completion, cook unload poison roll, the eat step using `eat`, `Colonist.poison` field, mood sum, capacities hook shared with TS1-comfort-health); `mod.rs` (`pub mod perish; pub mod poison;`); `engine/mod.rs` (`mod perish;`); `core/screens.rs` (colonist page poison icon, colony page spoiled counter); `engine/jade.rs`/`Camp::block_lines` (container lines).

## UI / menus

- **Jade on stockpile / ice-box containers** (via `Camp::block_lines`): up to 3 lines `"Bread x12: spoils in 1.8 days"`, `"Raw beef x4: frozen"` / `"preserved (ice box)"` when rate 0, `"Poisoned: 3 of 12"` is **not** shown (the player must not see it; the colony sim hides it). Keys `message.foundry_settlements.jade_rot`, `.jade_rot_frozen`.
- Colonist page: Jade/colonist lines add "Food poisoning (major)" while active.
- Chat notice `"<n> <item> spoiled at <x y z>"`.

## Assets

Lang only; no blocks (vomit block in RM3-wiring). Optional green particle over a poisoned colonist (not in this spec).

## Unit tests (`perish_tests.rs`, `poison_tests.rs`, VM)

1. `rate_curve`: -5 -> 0, 0 -> 0, 5 -> 0.5, 10 -> 1, 30 -> 1.
2. `rot_days_table`: meal 4, beef 2, cod 2, egg 15, potato 30, wheat 40, apple 14, hay 60, pemmican-class 70, golden_apple None.
3. `advance_meal_at_20c`: 1 lot of bread; after 96000 ticks (4 days) at 20 C it spoils and is reported; after 90000 it does not (rot 0.9375).
4. `advance_half_speed_at_5c`: the same bread at 5 C (rate 0.5) has rot 0.5 after 96000 ticks and spoils after 192000.
5. `frozen_never_spoils`: -4 C for 1000 days: rot 0.
6. `take_oldest_first_and_put_keeps_age`: lots (rot 0.7, n 2) and (0.1, n 5): take 3 returns (0.7 x2, 0.1 x1); put at another container keeps rot values; merge within 0.02.
7. `reconcile_surplus_and_deficit`: ledger 10, real 14 -> new fresh lot of 4; ledger 14, real 9 -> freshest lots removed first.
8. `lot_cap_and_save`: >8 distinct rots merge to 8; round-trip serde.
9. `part_age_from_ledger`: a `part_heart` lot with rot 0.6 gives `age_days = 2.4`, `PartItem.condition() == Stale` (>= 2.0) and at rot 1.0 `Rotten`.
10. `poison_roll_probabilities`: statistical with seeded Rng over 200000 batches: filthy kitchen (-1) -> p1 5 %; cleanliness 0 -> p1 0 and only roll 2; outdoors 2 %; cook level 1 (RW 0) roll 2 = 5 %, level 10 (RW 18) = 0.1 % (assert within 15 % relative).
11. `eat_chance_spread`: lot n=4, bad=1: P(poisoned on first eat) = 25 % [wiki example], bad decrements.
12. `poison_stages_and_multipliers`: t=3999 initial (consciousness .6, eating .5), 4000 major (0.5, 0.3, pain +0.4), 20000 recovering, 24000 none.
13. `vomit_rates`: mean interval ~7200 / 4800 / 9600 ticks by stage.
14. `corpse_clock`: rotting at 60000 ticks above 0 C, desiccated at 120000; frozen stays fresh.

## PC test step (`the PC test script`, mode `rot`, step X1)

With stockpile chests in a hot (desert) and a cold (frozen) biome, or via `/foundry rot set <rate>` (debug: multiplies the clock x1000 for this step only, flagged in the log): put 10 bread and 4 raw beef in a stockpile chest; `/foundry rot` prints each container's lots (item, count, rot %); after the scaled time the beef is gone first (2 days vs 4) with a chat notice; an ice box (TS3) keeps both; a cook with level 1 in a dirty kitchen eventually makes one poisoned batch (use `/foundry rot poison <name>` to force one) and the colonist page shows the stages, vomit blocks appear, a Jade stockpile line shows "spoils in ...". Screenshot `evidence/px1.png`.

## Dependencies

TS1-temperature (`temp_at`), TS3-icebox (ice box temperature and freezer rule), RM3-wiring (vomit block, kitchen cleanliness), body.rs `PartItem` (read only), H2 `RequestBoard` (not used here).

## SDK gaps

- **G4** `ItemStack` per-stack custom data surviving hopper/container moves: **not needed** by the ledger design (that is why D5 chose a ledger). Residual risk: a player moving a stack between containers by hand (or a hopper) loses the age (accepted: reborn fresh).
- None else.
