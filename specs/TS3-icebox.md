# TS3-icebox: ice box block, ice supply by haulers, freezer rule for body parts, complaints

Rows: FEATURES 77 (freezer: ice box, packed/blue ice cooled, body parts only in freezers, haulers move perishables, complaints when missing). Research: `E-environment.md` section 7. Builds on `TS1-temperature.md` (`temp_at`, room `t_c`), `TS2-rot-ledger.md` (`Ledger`, `needs_freezer`, ice box temperature), H2 `RequestBoard` (`core/modules.rs`). Conventions as in `RM1-dining.md`.

**Lead decisions 2026-12-06:** D8 ice box numbers as the research proposes (packed ice lasts 2 days, blue ice 4 days, internal -4 / -10 C; powered fridge later via M5); D9 Foundry day = 24000 ticks (the colony sim day = Minecraft day). Tech-level choice in `MINECOLONIES-PLAN.md` TS3: an **ice box block**, cooled by **packed or blue ice** that **haulers refill through the H2 RequestBoard**, no power; **body parts storable only in freezers (the ice box, or a room below 0 C)**; **complaints via the board**; a freezer room = any room below 0 C.

## Verified the colony sim facts used (the colony-sim wiki Temperature/Food/Corpse pages, 2026-12-06)

Spoilage stops at/below 0 C and slows below 10 C [wiki Food, Corpse, Temperature]; heater/cooler default 21 C; passive cooler floor 17 C, lasts 5 days [wiki]; Freezer rooms in the colony sim sit a few degrees below 0 [research, Cooler page]. **The ice box itself is a Foundry invention**: its numbers (2/4 days, -4/-10 C, hot-room x2) are the research proposal, **unverified, tunable** (`icebox.rs` constants).

## Behaviour

### 1. The block
`foundry_settlements:ice_box`: a 1-cell container block (barrel-like, 27 slots), `template: minecraft:barrel` in its block JSON so it should inherit the item inventory/capability (**SDK gap S3: to be verified on the PC, step I0**; fallback: a plain decorative `ice_box` placed on top of a vanilla barrel, the box key being the barrel's position). Drops itself; axe; hardness 2.0. Recipe (**speccer choice**): `PPP / PBP / PPP` with `P = #minecraft:planks`, `B = minecraft:barrel`, count 1. Registered in `rt.stockpiles` once placed inside the camp radius (so cooks and eaters draw from it and haulers deposit into it like any stockpile container), and tracked by the TS2 ledger.

### 2. Ice, cold and melting (D8)
Ice items in the box's inventory are fuel, **not stock**: `packed_ice`, `blue_ice`, `ice`. State per box in the camp (`core/icebox.rs`): `IceBox { pos, kind: Option<IceKind>, left: u64 }`.

| Ice item | life at normal conditions | internal temperature while burning |
|---|---|---|
| `minecraft:blue_ice` | 4 days = 96000 ticks | -10 C |
| `minecraft:packed_ice` | 2 days = 48000 ticks | -4 C |
| `minecraft:ice` | 1 day = 24000 ticks (**speccer choice**) | -1 C |

Every 120-tick pass: if `left == 0` and the box holds ice, consume **one** ice item (prefer `blue_ice`, then `packed_ice`, then `ice`; **speccer choice**) through the existing `World::take`, set `kind` and `left = life`. While `left > 0`: `left -= dt x burn`, `burn = 2` when the box's ambient (`Camp::temp_at(box_pos)` before the box effect, i.e. the room/outdoor temperature) is above **25 C**, else 1 (research D8). No ice and `left == 0`: the internal temperature is the ambient temperature. The ledger's `container_temp(pos)` returns the internal temperature when `left > 0`.
Lids and doors: opening the box (hand or colonist) has **no** extra loss (speccer choice).

### 3. Supply by haulers (H2 board)
- When `held_ice + (left > 0 ? 1 : 0) <= 1` (running out) the box raises, once, a request: `board.raise(RequestSource::Station(pos), RequestKind::Item, "minecraft:packed_ice", target, Reason::Lacks, now)` with `target = 4` (so a refill lasts ~8 days of packed ice; **speccer choice**). Any of the three ice ids fulfils it: the delivery job takes the best ice in stock (blue first, as the box burns).
- New job key `JobKey::Supply { station: Pos, item: String }` (Work::Haul): carry the ice from a stockpile (`available(item)`, reservation as other hauls) to the box (`World::put`), then `board.fulfil(id, n)`. The same key serves the TS1 fireplace's fuel.
- No ice in the camp's stock: the request stays open and shows in the Requests screen as "Ice box at (x y z): ice (4)"; **nothing mines or crafts ice automatically** (the player gives ice, or orders mining of a snowy/ice area: out of scope). When the request has been open for 12000 ticks with no ice in stock, colonists with Haul priority get the thought "No ice for the ice box" raw -1 (x2 scale = -2) **(unverified, speccer choice)**.
- Ice never counts as stock for builders/crafters: `Camp::stock()/available()` exclude the three ice ids inside ice boxes.

### 4. Freezer rule (rooms and boxes)
`Camp::is_freezer(pos) -> bool` = (`pos` is an ice box with `left > 0`, i.e. internal temperature < 0) **or** (`room_at(pos)` exists with `t_c < 0.0`, a roofed room; an outdoor cell is **not** a freezer, lead: "room < 0 C"). Rules (`perish::needs_freezer(item)`: natural parts and corpses, TS2):
1. **Deposit**: the stockpile destination choice for a haul rejects a container that is not a freezer for such items (`Camp::accepts(pos, item)`); a colonist carrying one with no freezer available drops it back where it came from and the job backs off (existing `backoff`).
2. **Moves**: new job key `JobKey::Chill { from: Pos, to: Pos, item: String }` (Work::Haul): a non-freezer container holding such items (placed by the player, or left by surgery) is emptied of them into the nearest freezer with free slots, at most 4 jobs in flight; **perishable food** (raw meat, raw fish, meals) is also moved into ice boxes **when the box has ice and its container has > 6 free slots** (**speccer choice**: keeps room for ice), at most 2 jobs in flight, cheapest first (shortest rot life first).
3. **Surgery output**: a removed natural part/corpse is carried to a freezer like any haul (the existing surgery flow puts items in the doctor's cargo/hospital container, the `Chill` job takes it from there); parts that cannot reach a freezer keep rotting at the container's temperature (TS2).
4. **Complaints** (lead): when a `needs_freezer` item exists in a non-freezer container and the camp has **no** freezer with free space, raise **one** request per camp per day: `RequestSource::Station(first_container_pos)`, kind `Item`, item `"foundry_settlements:ice_box"`, qty 1, `Reason::Note("No freezer for the remains of <item/name>")` (key `message.foundry_settlements.no_freezer`) and chat once. It closes when a freezer appears and the item is moved. Mood: colonists with Doctor or Haul priority > 0 get "Remains lying about" raw -2 (x2 = -4) while it is open **(unverified, speccer choice)**.
5. **Corpses** (TS2 clock) follow the same rule when they exist as items/blocks in containers; the colonist grave/graveyard flow is theme C's.

### 5. Persistence
`IceBox { pos, left }` list saved in the camp state (`#[serde(default)]`); the held ice is in the real container.

## Data model

```rust
// src/core/icebox.rs (new, pure)
pub enum IceKind { Ice, Packed, Blue }
pub fn life(k: IceKind) -> u64;            // 24000 / 48000 / 96000
pub fn internal_c(k: IceKind) -> f32;      // -1 / -4 / -10
pub const HOT_C: f32 = 25.0; pub const BURN_HOT: u64 = 2; pub const REFILL_TARGET: u32 = 4; pub const LOW_ICE: u32 = 1;
pub struct IceBox { pub pos: Pos, pub kind: Option<IceKind>, pub left: u64 }
impl IceBox { pub fn tick(&mut self, held: &Counts, ambient: f32, dt: u64) -> Action; pub fn temp(&self, ambient: f32) -> f32; pub fn wants_ice(&self, held: &Counts) -> bool; }
pub enum Action { None, Consume(IceKind), Dry }       // Dry: just ran out, notify
pub fn accepts(is_freezer: bool, item: &str) -> bool;  // !needs_freezer(item) || is_freezer
// modules.rs: enum RequestSource gains `Station(Pos)` (Copy, Ord, serde: Pos is [i32;3]); the `RequestSource::Hut(w) => ids.contains(&w)` match at ~L332 gains `Station(_) => true`
// jobs.rs: JobKey gains `Supply { station, item }` and `Chill { from, to, item }`; both map to Work::Haul in `work()` (~L82)
```

## Owned files

- New: `src/core/icebox.rs`, `src/core/tests/icebox_tests.rs` (declared inside `icebox.rs`), `src/engine/freezer.rs` (the adapter named by the plan: the consume/take/put calls, the capability read, chat notices, Jade lines), `tools/make_icebox.py` (block, model, textures, lang, recipe, loot, tags).
- Shared-file hunks (integration commit; order TS1 -> TS2-rot-ledger -> TS2-deterioration -> TS3): `modules.rs` (`RequestSource::Station` + the match arm), `jobs.rs` (2 `JobKey` variants + `work()` arms), `camp.rs` (`rt.iceboxes`, the pass call, `is_freezer`/`accepts`, job planning for `Supply`/`Chill`, stock exclusion, the board request, the mood thought), `mod.rs` (`pub mod icebox;`), `engine/mod.rs` (`mod freezer;`), `core/screens.rs` (Requests screen text for `Station` sources: "Ice box at (x y z)").

## UI / menus

- Requests screen: lines "Ice box at (x y z): ice (4)" and "Storage at (x y z): freezer" via the existing `requests_page` (source label for `Station`).
- Jade on the ice box: `"Cold: -4 C, ice left 1.6 days"` or `"Warm: needs ice"`; plus the TS2 container lines (what is in it and its rot clocks). Keys `message.foundry_settlements.jade_icebox`, `.jade_icebox_warm`.
- `/foundry icebox` (20 lines in `engine/commands.rs`): lists boxes, kind, `left`, held ice, internal C.
- Block name tooltip: "Ice Box" (en) / "Eisschrank" (de).

## Assets

`assets/foundry_settlements/blockstates/ice_box.json` (facing), `models/block/ice_box.json` (wooden box with iron straps, lid, a blue-white frost panel), `textures/block/ice_box_wood.png`, `ice_box_frost.png`, `ice_box_metal.png` (script art via `make_icebox.py`; optional Higgsfield pass), item def, loot table, recipe, lang en/de, `mineable/axe` tag, creative tab entry.

## Unit tests (`icebox_tests.rs`, VM)

1. `life_and_temp_tables`: life 24000 / 48000 / 96000, temps -1 / -4 / -10.
2. `consumes_one_ice_at_a_time`: box with 3 packed ice: tick 120 -> `Consume(Packed)`, `left = 48000`; after 48000 ticks of 120 -> next consume; after 3 -> `Dry`.
3. `prefers_blue_then_packed`: with both held, blue first.
4. `hot_room_burns_double`: ambient 30 C: `left` falls 240 per pass; at 25.0 exactly: 120 (boundary is strict `>`).
5. `temperature_while_cold_else_ambient`: `temp(ambient)` returns -4 with `left > 0`, ambient when none.
6. `wants_ice_threshold`: wants iff `held + (left > 0 ? 1 : 0) <= 1`: held 1 with `left == 0` -> wants; held 4 -> no; held 1 with `left > 0` -> no (2 > 1); held 0 with `left > 0` -> wants (1 <= 1).
7. `freezer_predicate`: ice box with left > 0 is a freezer; the same box dry is not; a roofed room at -2 C is; outdoors -20 C is not.
8. `accepts_rule`: heart rejected in a dry chest, accepted in a freezer; bread accepted anywhere.
9. `chill_job_planning`: a stockpile chest with a `part_heart` and a freezer box 10 blocks away yields one `Chill`; with no freezer yields the complaint exactly once per 24000 ticks; the complaint closes after the move.
10. `supply_job_for_request`: an open ice request with packed ice in stock yields `Supply`; with none, none, and the request persists; a delivery of 4 fulfils it.
11. `stock_excludes_ice_in_box`.
12. `rot_integration`: bread in a box with `left > 0` has rot rate 0 over 30 days (uses `perish::advance` with `container_temp`); with the box dry rate follows ambient.

## PC test step (`the PC test script`, mode `rot`, step I0 then I1)

**I0 (SDK gate)**: place an `ice_box`, open it with the container tool (`game_container`/right click): does it show a 27-slot inventory, and does a hopper-less `World::container(pos)` read it (`/foundry icebox` prints held items)? If not, switch to the barrel-under-marker fallback (note in the report) before I1.
**I1**: stock 4 `packed_ice` in the box plus 10 bread and a `part_heart` (via `/give`); `/foundry icebox` shows "cold -4 C", the Jade line shows days left; with the X1 clock scale (x1000, flagged) bread does not spoil while a plain chest's bread does; let ice run out: the request "Ice box at ...: ice (4)" appears and the chat line; give 4 packed ice to the stockpile: a hauler delivers it and the request closes; put a `part_heart` in a normal chest: a hauler moves it into the box; remove the box: the "No freezer" request appears once. Screenshots `evidence/pi1-box.png`, `evidence/pi1-request.png`.

## Dependencies

TS1-temperature (`temp_at`, room `t_c` for the "room < 0 C" freezer), TS2-rot-ledger (`Ledger`, `needs_freezer`, `container_temp`), H2 RequestBoard (done), `JobKey` hauling (done). Powered fridge (later) via M5 contracts: out of scope; it will plug in as a second source of `left > 0`.

## SDK gaps

- **S3** a mod block with `template: minecraft:barrel` having an item inventory/capability that `World::container/take/put` can read (unconfirmed; the PC gate I0 decides; fallback documented). If a template does not carry block entities, a **candidate API request** would be "mod-defined block with an inventory capability" (consuming session confirms the gap before any upload, per the missing-APIs rules).
- Reading `lit`/open states is not needed here.
