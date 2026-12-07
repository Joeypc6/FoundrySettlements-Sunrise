# TS1-temperature: outdoor temperature, per-room temperature, heaters and coolers

Rows: FEATURES 73 (room temperature from biome/outdoor, insulation, heaters/coolers; shown in the room info). Research: `E-environment.md` section 4. Companion: `TS1-comfort-health.md` (what temperature does to a colonist), `TS2-rot-ledger.md` and `TS3-icebox.md` (consume `temp_at`). Conventions as in `RM1-dining.md`.

**Lead decisions 2026-12-06:** D4 the temperature model as the research proposes, **no seasons for now**; D9 Foundry day = 24000 ticks, 1 the colony sim day = 1 Minecraft day for all timers. Garment insulation comes from AP1 (`specs/AP1-insulation.md`, `garments::comfort_range`) and is only referenced here.

## Verified the colony sim facts (the colony-sim wiki Temperature page, 2026-12-06)

- Passive equalisation runs **every 120 ticks** [wiki]. Relative conductance weights (1 = one thin-roof tile) [wiki]: thin roof 1 (target outdoor temperature); thick roof 1, **target 15 C, only cools**; unroofed 14; single wall 3.4; double wall 1.7; closed door 27; open door 290; vent 550.
- Pawn comfortable range, unclothed, 16..26 C [wiki]; heatstroke/hypothermia begin 10 C beyond the limits [wiki]. Heater/cooler default target 21 C [wiki]. Campfire max 30 C [wiki]. Fuelled stove 4 heat/s, electric stove 3, electric smelter 9 [wiki]. Heater 21 heat/s, cooler -21 heat/s [wiki Heater/Cooler pages, research]. Passive cooler floor 17 C, lasts 5 days [wiki]. Body heat up to 40 C: humans 1.25 x body size [wiki].
- **Not on the wiki page (unverified, ours):** the absolute equalisation rate, thermal mood magnitudes, outdoor biome/day swing numbers. The wiki says only that outdoor temperature varies with latitude, time of day, day of year and biome.

## Behaviour

### 1. Outdoor temperature `outdoor_c`
Pure function of a `Climate` sample (SDK: `biome_properties(...).temperature/frozen`, `is_raining_at`, `day_time`, `dimension`):

```
base(t)  = piecewise-linear on the Minecraft biome temperature t, clamped at the ends:
           t = -0.5 -> -25 C,  0.0 -> -10 C,  0.8 (plains) -> 17 C,  2.0 (desert) -> 40 C
swing    = 6.0 * sin(2*pi * ((day_time mod 24000) - 2000) / 24000)     // peak +6 at tick 8000, trough -6 at 20000
outdoor  = base(t) + swing + (frozen ? -8 : 0) + (raining_at ? -4 : 0) - 0.065 * max(0, y - 80)
Nether: constant 45 C (no swing, no lapse); End: constant -20 C
```
**Lead decision D4**; all numbers are the research proposal (**unverified**, tunable constants in `temperature.rs`). Examples (tests): plains noon (6000) = 17 + 6*sin(2*pi*4000/24000)=17+5.2=22.2; taiga (t 0.25) night (20000) = -1.6 - 6 = -7.6; desert noon 45.2.

### 2. Room temperature
`Room` gains `t_c: Option<f32>` (None until first step; initialised to `outdoor_c` at the room's centre when the room is first scanned, or kept from the old room of the same building if its key matches) and `thermal: Thermal` (the sinks).

`Thermal` is computed during `scan`/`build` (no extra queries: only blocks already in the scan cache, plus the cell above each roof cell and the cell 2 beyond each wall, **<= 2 extra queries per boundary cell**, only for the 400-cell cap):
- **roof sinks**: for each floor column, the first non-open cell above the room's top cell; thin roof (fewer than 4 solid blocks stacked above it) weight 1.0, target `Outdoor`; **thick roof** (>= 4 solid) weight 1.0, target `Cool15` (exchanges only when the room is warmer than 15 C).
- **wall sinks**: each boundary wall face next to a room cell: weight `3.4 x material`; if the cell beyond is also solid, weight `1.7 x material` (the colony sim "double wall"). Material multiplier (research proposal): stone/brick/deepslate/concrete 0.6, planks/logs 0.9, wool 0.5, glass 1.5, iron/copper 0.6, everything else 1.0. If the face points at a cell inside another scanned room, target = `Room(that cell)` (resolved each step); if both cells beyond are natural ground blocks **and** the room's roof is thick: target `Ground15` (exchange both ways, weight 1.7).
- **door sinks**: each entry of `Room.doors` weight 27 (closed), target `Outdoor` (open state unknown, see SDK gaps).
- **heat sources / cooling sources** found in the scan (list of `(pos, kind)`).

Every **thermal pass (120 ticks per room, budget 4 rooms per pass** like `RoomBook::update`):
```
loss  = COND * sum_i( w_i * (target_i - T) ) / volume        // COND = 0.027; target Cool15 contributes only if T > 15
gain  = sum_j( H_j ) / volume                                 // for sources j that are on
T'    = T + clamp(loss, -|dT_max|, +|dT_max|) + gain          // |dT_max| = 5 C per pass
```
`volume = room.cells.len()`. Calibration (**speccer choice**): a 5x5x3 stone room with a roof, 20 wall faces and one door has sum w = 25 + 20*3.4*0.6 + 27 = 92.8, loss factor 0.027*92.8/75 = 0.0334 per pass: time constant ~30 passes = 3600 ticks = 0.15 day.

### 3. Heaters and coolers (cell-degrees per pass H; 1 pass = 120 ticks = 6 s; the colony sim per-second heat x 6)
| Source | H per pass | Cap / thermostat | Notes |
|---|---|---|---|
| Campfire (`campfire`, `soul_campfire`) | +60 | stops adding above 30 C [wiki cap] | "lit" assumed (see gaps) |
| Lit furnace/smoker/blast furnace | +24 (= fuelled stove 4/s x 6) [wiki number] | stops above 30 C | on while a cook/smelt job ran in the last 200 ticks (`rt.smelters`), fallback until `block_prop` exists |
| `foundry_settlements:fireplace` (new block) | +126 (= heater 21/s x 6) [wiki number] | thermostat 21 C | fuel: 1 `minecraft:coal`/`charcoal` per 12000 ticks, or 1 log/plank per 6000; haulers refill via the request board (like the ice box) |
| Colonists | +1.25 x 6 per pass each, only while T < 40 | [wiki body heat 1.25] | counts colonists inside the room, cheap |
| Placed `ice` | -5 | floor -5 C | cooler; melts, see below |
| Placed `packed_ice` | -10 | floor -2 C | " |
| Placed `blue_ice` | -20 | floor -8 C | " |
Coolers (ice blocks) are **speccer choice** (research text only said "ice blocks"): each placed ice block in a room cools while T > its floor, **melts away** (replaced by air, no water, to avoid flooding) after its life: `ice` 2.5 days, `packed_ice` 5 days (= RW passive cooler life [wiki]), `blue_ice` 10 days; remaining life is kept in a camp-side list `coolers: Vec<(Pos, Kind, u64 born)>` found at scan (born = first sighting). An unpowered powered-fridge cooler is out of scope (M5).
Heaters/coolers inside **unroofed** areas do nothing (no room).

### 4. Where the temperature is read
`Camp::temp_at(w, pos) -> f32`: `room_at(pos).t_c` else `outdoor_c(climate_at(pos))`. Used by TS1-comfort-health (colonist), TS2 (container position), TS3 (ice box), the room screen/Jade (slot 15 / line 3 of RM3-room-screen).

### 5. Persistence and cost
`Room` is rebuilt by rescans; temperature is not saved per room (a rescan keeps `t_c` by key; a world reload restarts at `outdoor_c`, then the room warms up within ~0.3 day; accepted). Heat-source lifetimes (`coolers`, fireplace fuel) are saved in the camp state (`#[serde(default)]`).

## Data model

```rust
// src/core/temperature.rs (new, pure, no World)
pub struct Climate { pub biome_t: f32, pub frozen: bool, pub raining: bool, pub day_time: u64, pub dim: Dim, pub y: i32 }
pub enum Dim { Overworld, Nether, End }
pub fn base_c(biome_t: f32) -> f32;
pub fn outdoor_c(c: &Climate) -> f32;
pub enum Target { Outdoor, Cool15, Ground15, Room(Pos) }
pub struct Sink { pub w: f32, pub target: Target }
pub struct Thermal { pub sinks: Vec<Sink>, pub volume: u32, pub sources: Vec<(Pos, Source)> }
pub enum Source { Campfire, Furnace, Fireplace, Ice, PackedIce, BlueIce }
pub fn step(t: f32, th: &Thermal, outdoor: f32, others: &dyn Fn(Pos) -> Option<f32>, on: &dyn Fn(Pos, Source) -> bool) -> f32;
pub const COND: f32 = 0.027; pub const PASS_TICKS: u64 = 120;
// core/mod.rs  World trait: fn climate_at(&self, p: Pos) -> Option<Climate> { None }  (default; engine implements)
// core/rooms.rs Room: pub t_c: Option<f32>, pub thermal: Thermal   (Thermal: Default)
```

## Owned files

- New: `src/core/temperature.rs`, `src/core/tests/temperature_tests.rs` (declared inside `temperature.rs`), `src/engine/climate.rs` (the `Climate` reader: `biome_at`, `biome_properties`, `is_raining_at`, `day_time`, `dimension` calls; one function `read(host, level, pos) -> Climate`), `tools/make_fireplace.py` (block, model, textures, lang), `src/core/heating.rs` (fireplace fuel ledger + cooler list; pure, tests inside `tests/heating_tests.rs`).
- Shared-file hunks (integration commit, after RM1-dining and RM3-wiring; each hunk named): `rooms.rs` (struct `Room` +2 fields at ~L259-283; thermal sink collection in `build` ~L467-523; `RoomBook::update_thermal` new method after `update` ~L625); `mod.rs` (`pub mod temperature; pub mod heating;` + `World::climate_at` default method in the trait ~L587-615); `camp.rs` (`rt.cooler`/fireplace state fields, `Camp::temp_at`, the thermal pass call from the existing room update tick ~L661-680); `engine/world.rs` (`climate_at` impl, 15 lines, uses `engine/climate.rs`); `engine/mod.rs` (`mod climate;`).

## UI / menus

- Room screen temperature slot and Jade line: provided by `RM3-room-screen` (this spec supplies `Room.t_c`).
- `/foundry temp` (new subcommand, 20 lines in `engine/commands.rs`): prints `outdoor 17.3 C (plains, day 6340), your room 21.0 C (stable), heaters 1`. Debug aid for the PC step.
- Fireplace: a container-like block with a 1-slot fuel feed: haulers add fuel through the board (same `RequestSource::Station(Pos)` as the ice box, defined in TS3-icebox); Jade shows `"Burning: 3 h of fuel left"` via `heating::fuel_line`.

## Assets

Fireplace block: model (stone hearth, fire opening, chimney stub, 4 facings), textures `fireplace_stone.png`, `fireplace_fire.png` (animated optional), blockstate with `facing`, loot, recipe (6 `bricks` + 1 `iron_ingot` + 1 `flint_and_steel` in a 3x3 ring; **speccer choice**), lang en "Fireplace" / de "Kamin". Script art via `make_fireplace.py`; Higgsfield texture pass optional.

## Unit tests (`temperature_tests.rs` / `heating_tests.rs`, VM)

1. `base_c_table`: -0.5 -> -25, 0 -> -10, 0.8 -> 17, 2.0 -> 40, 1.4 -> 28.5 (midpoint of 17..40 interpolated by t: 17 + (1.4-0.8)/1.2*23 = 28.5), clamps outside.
2. `outdoor_day_swing`: plains at 8000 = 23.0, at 20000 = 11.0, at 2000 = 17.0; rain subtracts 4; frozen biome subtracts 8; y 180 subtracts 6.5; Nether 45, End -20 regardless of time.
3. `room_equalises_to_outdoor`: mock room (sum w 92.8, volume 75) starting at 21 C with outdoor 0: after 30 passes between 7.5 and 8.5 C (e-folding), after 200 passes within 0.1 of 0.
4. `thick_roof_only_cools`: Cool15-only room at 5 C stays 5 (no warming); at 30 C falls toward 15.
5. `campfire_equilibrium_capped`: campfire in the 75-cell room, outdoor 0: settles near 24 C; never above 30 even with outdoor 40.
6. `fireplace_thermostat`: on below 21, off at/after 21; fuel use 1 coal/12000 ticks.
7. `colonist_heat_small`: each colonist adds 7.5/75 = 0.1 C per pass, so the equilibrium rises by 0.1/0.0334 = 3.0 C per colonist (3 colonists: +9.0 C, closed room, outdoor 0), and the gain stops once T >= 40.
8. `ice_cooler_melts`: packed ice lives 120000 ticks then the list entry is removed and a `set_air` action emitted; cooling stops at its floor.
9. `neighbour_room_target`: two adjacent rooms exchange heat; the warmer loses, the colder gains, sum unchanged within rounding of the weights.
10. `budget`: 20 rooms with budget 4 are stepped in 5 passes, each at most once per 120 ticks.

## PC test step (`the PC test script`, mode `temp`, step T1)

In a taiga or snowy-plains world (or `/foundry temp` in any biome), build a roofed stone 5x5 room with one door; at the start `/foundry temp` shows room = outdoor; wait 3 in-game minutes (scripted `/time` is **not** used; `advance_time false` stays), then place a campfire and a fireplace with fuel: room temperature rises and stops at 21 C (fireplace) / <= 30 C (campfire only); remove the heater: it falls back. Screenshots `evidence/pt1-room.png`. (The in-game minutes are real ticks: 30 passes = 3 minutes real time at 20 TPS.)

## Dependencies

RM1 rooms (done). RM3-room-screen for display. AP1-insulation for the comfort side (TS1-comfort-health). TS3-icebox defines `RequestSource::Station(Pos)` (needed by the fireplace refill); if TS3 is not built first, the fireplace ships with a manual-fuel Jade line and the refill job lands with TS3.

## SDK gaps

- **G1** no rain intensity or snow-vs-rain flag (only `is_raining_at`): rain -4 C is all-or-nothing.
- **G2** no height-/noise-adjusted real temperature (`Biome.getTemperature(pos)`): we approximate with the base temperature and a manual lapse.
- **G3** no seasons: none by decision D4.
- **S1/S2** `BlockView::Block{id, mature}` carries no properties: lit/unlit campfire or furnace, and door open/closed, are invisible. Workarounds above (assume lit / job-activity / doors closed). A `block_prop(pos, "lit")` read would remove them: **candidate API request** (consuming session must confirm before any upload, per the missing-APIs rules).
- **S3** whether a mod block with `template: minecraft:barrel` carries an item inventory (needed for the fireplace fuel and the ice box): to be confirmed on the PC (TS3 step I0). Fallback: the block is a plain decorative marker placed on top of a vanilla barrel, and the camp ledger keys on the barrel position.
