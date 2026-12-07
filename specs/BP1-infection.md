# BP1-infection: the colony sim wound infection

Rows: FEATURES 62 (BP1), research C "BP1/IN1". Written 2026-12-06 against main 4f366eb. Merge after BP1-wiring and RC4-medical.
**lead decision 2026-12-06 D2:** the colony sim wound infection now; MineColonies illness is a later stub (ILL-illness-stub).

## Behaviour

Time units: the colony sim's day is 60 000 ticks and its hour 2 500; Foundry's day is 24 000 ticks and its hour 1 000. Everything below is in **days and hours**, so no number is rescaled except tick timers (converted below). Foundry's `Body::tick(hours)` runs once per 1 000 ticks.

### 1. Chance (set when the wound is made)
Base chance per new injury by damage kind (the colony sim Infection page, via research C section 1):

| Damage | Base |
|---|---|
| Bite (added by BP1-wiring), Burn | 30% |
| Cut, Stab, Bullet ("other bleeding") | 15% |
| Blunt | 0% |
| stump wounds of a missing part, surgery wounds, injuries on a Fitted (prosthetic) part | 0% |
| frostbite 25%, shredding 20% | not implemented (no such kind; TS1 temperature adds Frost later) |

`chance = base x cleanliness_factor` with `cleanliness_factor` from the room the colonist is in when hurt: outdoors 1.0, indoors normal 0.5 (the colony sim "normal floor 50%"), sterile 0.32. Unknown = 1.0. The injury stores `infect_p` and `infect_in = rand(6.0 .. 18.0)` hours (the colony sim 15 000-45 000 RW ticks = 6-18 RW hours; speccer choice to keep the hour count, not the tick count: same game-hour feel).

### 2. The roll
`Body::tick` counts `infect_in` down by the elapsed hours (only while the injury exists). When it reaches 0: if the injury was **tended**, `p = infect_p x (0.85 - 0.8 x min(q, 1.0))` (0.85 at quality 0 down to 0.05 at quality 1.0); untended `p = infect_p`. On success the injury gets `infection = Some(Infection { severity: 0.0, immunity: 0.0, tended_q: None, tended_left: 0.0 })`. Either way `infect_in = None`.

### 3. Course (per hour, `h = hours/24` days)
```
if tended_left > 0: tended_left -= hours (min 0)         # tending lasts 12 h
if immunity > severity:   severity -= 0.7 x h            # immune (strictly greater; both start 0): it recedes
else:
    severity += 0.84 x h                                  # 0.035 per hour untreated
    if tended_left > 0: severity -= 0.53 x min(tended_q,1) x h   # net +0.31/day at quality 1
immunity += 0.6441 x h        # while sick (infection exists)
cured when severity <= 0 -> infection removed (immunity discarded)
dead  when severity >= 1.0 -> Death::Infection
```
Pain: each infection adds `0.3 x severity` to `Body::pain` (speccer choice, effect values unverified in the colony-sim pages fetched); `Colonist.sick` is true while any infection exists (`Body::needs_bed()`).
Infected wounds still heal normally (BP1-wiring row d); infection is separate.

### 4. Tending
`Body::needing_tend()` also lists an infected injury when `tended_left <= 0` (so it is retended about every 12 h: `tended_left = 12`). `Body::tend` on an infected injury also sets `infection.tended_q = q` and `tended_left = 12.0`. The wound's own bleeding tend is separate and permanent (as now). A doctor visit tends both in one go (RC4 `tend_all`).

### 5. Amputation cures
`surgery::remove` of a part removes that part's injuries and their infections (the stump wound it creates has 0% base). The report gets `cured_infection: bool`. A the colony sim note "unlikely above 97% severity" is not modelled (speccer choice: removal always works as a surgery).

## Data model

```rust
pub struct Infection { pub severity: f32, pub immunity: f32, pub tended_q: Option<f32>, pub tended_left: f32 }
// Injury gains (all #[serde(default)]):
pub infect_p: f32, pub infect_in: Option<f32>, pub infection: Option<Infection>,
// Body gains: pub fn infection_load(&self) -> f32 (max severity), pub fn needs_bed(&self) -> bool,
// Death::Infection, Death::name() "died of infection"
// Body::hurt(.., ctx: HurtCtx { cleanliness_factor: f32 }) new arg (callers: damage, tests)
```
`body.rs` keeps the types; the rules live in new `src/core/infection.rs` (`roll_chance`, `step(&mut Injury, hours, rng) -> InfectionEvent`, constants) so body.rs only calls into it.

## Owned files (exclusive)

* `src/core/infection.rs` (new), `src/core/tests/infection_tests.rs` (new, `#[path]` inside infection.rs)
* `src/core/body.rs`, **only** these hunks (after BP1-wiring and RC4 merged): `struct Injury` (three fields), `enum Death` + `death()` (Infection), `Body::hurt` (roll chance), `Body::needing_tend`, `Body::tend`, `Body::tick` (one call into `infection::step`), `Body::pain`, new `needs_bed`
* `src/core/camp.rs`, **only** `Colonist.sick` update line in `social`
* `src/core/surgery.rs` is not touched here (BP2 owns it; BP2 implements the `cured_infection` report field after this merges, listed in its spec)

## UI

Colonist page sheet (`body_sheet::infection_lines`, own fn in BP1-wiring's file): "Infection: 34% (tended)" in red when >50% severity; Jade on the patient bed. Death message "died of infection".

## Assets

None.

## Unit tests (`infection_tests.rs`)

1. `chance_table`: Cut 15, Burn 30, Bite 30, Blunt 0, stump 0, fitted 0; indoor halves; sterile 0.32.
2. `tended_factor`: q 0 -> 0.85, q 1.0 -> 0.05, q 0.5 -> 0.45.
3. `timer_6_to_18h` (seed sweep stays in range).
4. `untreated_course`: severity after 24 h = 0.84 (immunity 0.6441 < severity, so no recede); dies at hour 28.6 +/- 0.1 (1/0.84 days = 28.57 h).
5. `treated_q1_net_0_31`: severity after 24 h = 0.31 (while tended window renewed).
6. `immune_recedes`: immunity > severity -> -0.7/day.
7. `tend_expires_after_12h_and_is_listed_again`.
8. `amputation_removes_infection`.
9. `old_save_without_infection_fields_loads`.
10. Seeded integration: 50 Cut wounds untreated -> infected fraction within 15% +/- 10 points.

## PC test step

With `/foundry body hit` make a Cut on a colonist outdoors, leave untended 1 day, read "Infection" on the colonist page, let the doctor tend it, watch the percentage fall; screenshot both states.

## Dependencies

BP1-wiring (Body in the camp, `Rest`), RC4-medical (tend flow). Cleanliness from rooms.rs (fallback 1.0). Frostbite waits for TS1.
