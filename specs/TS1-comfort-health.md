# TS1-comfort-health: comfort range, cold/heat mood, hypothermia and heatstroke

Rows: FEATURES 74 (cold/heat mood, hypothermia/heatstroke, garment insulation counts). Research: `E-environment.md` section 4. Inputs: `TS1-temperature.md` (`Camp::temp_at`), `specs/AP1-insulation.md` (insulation numbers per garment: **referenced, not redefined**: `garments::comfort_range(worn) -> (min, max)`, base 16 / 26 C, `total_insulation`). Conventions as in `RM1-dining.md`. Lead decisions: D4 (no seasons), D9 (1 the colony sim day = 1 Minecraft day = 24000 ticks).

## Verified numbers (the colony-sim wiki Hypothermia + Heatstroke + Temperature pages, fetched 2026-12-06)

- Comfortable range of an unclothed human 16..26 C [wiki Temperature]; hypothermia/heatstroke start when ambient is **10 C beyond** the personal limit [wiki].
- **Hypothermia** severity growth per 60 ticks: `max(0.00075, (degrees_below_min - 10) x 0.0000645)`, no curve [wiki]. Recovery per 60 ticks: `max(0.0015, min(0.015, 0.027 x severity))` [wiki]. Stages: >0.04 shivering (consciousness -5 %, manipulation -8 %); >0.20 minor (-10 %, -20 %, moving -10 %); >0.35 serious (-20 %, -50 %, moving -30 %, pain +15 %); >0.62 extreme (consciousness max 10 %, pain +30 %); 1.00 death [wiki].
- **Heatstroke** growth per 60 ticks: `max(0.000375, 0.0000645 x curve(ambient - (max + 10)))` with curve points (0,0), (25,25), (50,40), (100,60), (200,80), (400,100), (4000,1000) [wiki]; stages >0.04 initial (consciousness -5 %), >0.20 (-10 %, moving -10 %), >0.35 (-20 %, moving -30 %, pain +15 %), >0.62 (consciousness max 10 %, pain +30 %), 1.00 death; **no manipulation penalty**; recovery formula as hypothermia, and applies only when ambient is below the max comfortable temperature [wiki].
- Sleeping above 26 C gives "Slept in the heat", below 16 C "Slept in the cold" [wiki Temperature]; **magnitudes of every thermal mood thought are not on the wiki: unverified** (below).
- Frostbite chance: **not on the wiki pages**; not implemented (speccer choice).

## Behaviour

### 1. Time conversion (derived from lead decision D9)
The colony sim formulas run per 60 the colony sim ticks; 1 RW day = 60000 ticks = 1000 such steps; Foundry day = 24000 ticks, so **one RW step = 24 Foundry ticks**. The exposure pass runs every 120 ticks (= 5 steps): `growth_pass = 5 x growth_step`, `recovery_pass = 5 x recovery_step`. (So 100 C below comfort kills in ~4.1 RW hours = 4100 Foundry ticks, as the wiki states.)

### 2. Comfort range and temperature at the colonist
`comfort = garments::comfort_range(&camp.worn(c))` = `(16 - cold_insulation, 26 + heat_insulation)` (AP1; a bare colonist 16..26; wool parka -40..26). `ambient = Camp::temp_at(w, colonist_pos)`: indoors the room's `t_c`, outdoors `outdoor_c`. A colonist in bed under a blanket etc.: no special rule (speccer choice).

### 3. Exposure state (per colonist, saved)
```
Exposure { hypo: f32, heat: f32, last: u64 }   // severities 0..1
pass(ambient, comfort, ticks):
  below = comfort.min - ambient          // > 0 when too cold
  above = ambient - comfort.max          // > 0 when too hot
  if below > 10: hypo += 5*max(0.00075, (below - 10)*0.0000645)            [per pass, 120 ticks]
  elif below <= 0 (ambient >= comfort.min): hypo -= 5*max(0.0015, min(0.015, 0.027*hypo))
  (0 < below <= 10: unchanged)
  if above > 10: heat += 5*max(0.000375, 0.0000645*curve(above - 10))
  elif above <= 0: heat -= recovery as above
  clamp both to 0..1
```
`ticks` is the real elapsed time since `last` (a colonist unloaded for a day gets the capped result `min(ticks, 12000)/120` passes, **speccer choice**). Both can be non-zero simultaneously.
At `hypo >= 1.0` or `heat >= 1.0` the colonist **dies** through the camp's existing colonist-death routine with causes `death.foundry_settlements.hypothermia` / `.heatstroke` ("<name> froze to death", "<name> died of heatstroke"); no new body parts.

### 4. Effects (stage table; take the max stage of hypo/heat per capacity)
| Severity | Consciousness x | Manipulation x (hypo only) | Moving x | Pain + |
|---|---|---|---|---|
| < 0.04 | 1.0 | 1.0 | 1.0 | 0 |
| > 0.04 | 0.95 | 0.92 | 1.0 | 0 |
| > 0.20 | 0.90 | 0.80 | 0.90 | 0 |
| > 0.35 | 0.80 | 0.50 | 0.70 | 0.15 |
| > 0.62 | min(.., 0.10) | 1.0 | 1.0 | 0.30 |
(Extreme: consciousness is capped at 10 %, so the colonist is **downed** via the existing `Capacities::is_downed`; manipulation/moving rows of the previous stage do not stack with the cap.) Effects are applied as multipliers on the body's capacities each tick in the camp's work-speed/move-speed read: `exposure::apply(&mut Capacities, &Exposure)` (pure) called where `body.capacities()` result is consumed (one hunk in `camp.rs`). Extra pain feeds the existing pain term by adding to `Body::pain()` result in the same hunk.

### 5. Mood thoughts (**unverified magnitudes, speccer choice**, tunable constants)
- While `0 < below <= 10` or `0 < above <= 10` (outside comfort but not yet dangerous) and while hypo/heat is above 0: thought "Cold" / "Hot": raw `-(1 + floor(degrees_beyond / 3))`, capped at -10 raw, scaled x2 (`room_mood::SCALE`) to Foundry mood.
- When `hypo > 0.04` the thought is "Freezing" (raw -10 flat, scale x2 = -20), when `heat > 0.04` "Overheated" (same).
- On waking: "Slept in the cold/heat" for 24000 ticks (as `SLEPT_FOR`) with raw `-(1 + floor(beyond/3))` capped -6, evaluated from the sleeping room's temperature at the night's coldest/hottest sample (`Exposure.night_extreme`, updated while `asleep`).
Thoughts are returned by `Exposure::thoughts(now) -> Vec<(Line, i32)>` and summed next to `RoomMood::thoughts` (`camp.rs` mood sum hunk). Lang keys `thought.foundry_settlements.cold|hot|freezing|overheated|slept_cold|slept_hot`.

### 6. Behaviour hints (small, no new job types)
- A colonist whose `ambient` is outside comfort by > 5 C and who is not working a job that needs the spot, walks to the nearest room with `t_c` inside comfort (nearest `Role::Dining|Rec|Bedroom` room, cap 40 blocks); the existing `TaskKind::Idle/Rest` decision hook reads `Exposure::seeks_shelter()`. If none, it keeps working (the colony sim pawns do too).
- Warm/cool garments: the wardrobe change logic (`wardrobe.rs`, AP1 owner) may use `comfort_range` to wear the parka at night; **out of scope here**, only exposed as `comfort_range`.

## Data model

```rust
// src/core/exposure.rs (new, pure)
pub struct Exposure { pub hypo: f32, pub heat: f32, pub last: u64, pub night_extreme: Option<f32> }   // Serialize, Default
pub fn pass(e: &mut Exposure, ambient: f32, comfort: (f32, f32), ticks: u32) -> Event;  // Event::{None, Died(Cause)}
pub fn curve(excess: f32) -> f32;                       // wiki piecewise points
pub fn growth_hypo(below: f32) -> f32; pub fn growth_heat(above: f32) -> f32; pub fn recovery(sev: f32) -> f32;  // per 60-tick step
pub fn stage(sev: f32) -> Stage;                         // None / Shivering / Minor / Serious / Extreme
pub fn apply(c: &mut Capacities, e: &Exposure) -> f32;   // returns added pain
impl Exposure { pub fn thoughts(&self, now: u64, ambient: f32, comfort: (f32,f32)) -> Vec<(Line, i32)>; pub fn seeks_shelter(&self, ambient: f32, comfort: (f32,f32)) -> bool }
// camp.rs Colonist: #[serde(default)] pub exposure: Exposure
```

## Owned files

- New: `src/core/exposure.rs`, `src/core/tests/exposure_tests.rs` (declared inside `exposure.rs`).
- Shared-file hunks (integration commit after TS1-temperature): `camp.rs` (field `exposure` on `Colonist` next to `room_mood`; a 25-line `exposure_pass(w, now)` in the social/200-tick pass using `temp_at`; the mood sum; the capacities read; the death call); `mod.rs` (`pub mod exposure;`); `engine/screens` colonist page 1 icon "Temperature" (one `Icon` in `core/screens.rs::colonist_page`: ambient C, comfort range, hypo/heat percent, active thoughts). If the death routine takes only `body::Death`, add `Death::Hypothermia | Heatstroke` in `body.rs` (2 enum lines + match arms in `body.rs::death` callers; named hunk, no other body.rs edit).

## UI / menus

- Colonist page icon (slot next to "Needs"): item `leather_chestplate` coloured by status (`snowball` while cold, `blaze_powder` while hot); name "Temperature"; lore: `Ambient 4.2 C (comfort -3.0..26.0 C)`, `Hypothermia 12% (shivering)`, `Heatstroke -`, and the thermal thought. Jade colonist lines: add `"Cold: shivering"` / `"Heat: serious"` only when a stage is active (key `message.foundry_settlements.jade_exposure`).
- Chat message to the owner when a colonist enters Serious (once per episode): `"<name> is freezing."` / `"... is suffering heatstroke."`

## Assets

Optional status particle (snowflake over the head for hypothermia, sweat for heat) via `engine/citizens.rs` is **not** in this spec (visuals row MB2-style); icons are vanilla items. Lang only.

## Unit tests (`exposure_tests.rs`, VM)

1. `growth_hypo_values`: below 10 -> 0 growth, below 15 -> 0.00075 (floor; (15-10)x0.0000645 = 0.00032 < floor), below 40 -> (30)x0.0000645 = 0.001935, at 100 below -> 0.005805 per step (the wiki's ~10336 ticks for 100 C gap: 1/0.005805 x 60 ~ 10336 [wiki], assert within 1 %).
2. `curve_points`: 0 -> 0, 25 -> 25, 50 -> 40, 75 -> 50, 100 -> 60, 4000 -> 1000; `growth_heat(100 over threshold)` ~ 0.0000645 x 60.
3. `recovery_formula`: sev 0.5 -> 0.0135; sev 0.01 -> floor 0.0015; sev 0.9 -> cap 0.015.
4. `pass_grows_five_steps`: a pass of 120 ticks at 30 C below comfort adds 5 x 0.001290 = 0.00645; two passes of 60 ticks add nothing (needs full 120: `ticks` accumulates).
5. `dead_zone_unchanged`: 5 C below comfort changes neither value.
6. `stage_thresholds_and_apply`: 0.039 none, 0.041 shivering (consciousness x0.95, manipulation x0.92), 0.21, 0.36 (+pain 0.15), 0.63 (consciousness <= 0.10, downed); heat has no manipulation penalty.
7. `parka_moves_comfort`: with AP1's wool-parka comfort (-40 .. 26), -20 C ambient gives no hypo; bare colonist at -20 C: below = 36 -> growth > 0.
8. `death_at_one`: severity forced to 0.9999 then pass -> `Event::Died(Hypothermia)`.
9. `thoughts_table`: 4 C beyond -> raw -2 -> -4 mood; 40 C beyond capped raw -10 -> -20; both stack with "Freezing".
10. `offline_cap`: 1 day (24000 ticks) unloaded counts as 12000 ticks (100 passes).

## PC test step (`the PC test script`, mode `temp`, step T2)

With T1's world: set the test colonist outside overnight in a snowy biome (`/foundry temp` shows ambient about -12 C), without a coat: after 5 real minutes the colonist page shows hypothermia % rising and the chat "is freezing" at serious; `/give` a wool parka (AP1) to the colonist's wardrobe and it stops (comfort -40). In a hot test (desert) with `advance_time false` + `/time set 8000`, heatstroke rises past 10 C over the limit. **Safety**: heal the colonist before leaving each case (`/foundry heal <name>` or the existing heal command) so the world is not left with a dead test colonist; never test on the player. Screenshot `evidence/pt2.png` of the temperature icon.

## Dependencies

TS1-temperature (`temp_at`, `Room.t_c`), AP1-insulation (`comfort_range`; until it lands the function returns `(16, 26)` as a stub in `exposure.rs`), RM2 room thoughts (summed together).

## SDK gaps

None specific. (Day-time and biome come from TS1's `climate_at`.)
