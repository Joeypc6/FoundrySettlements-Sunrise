# B-2 factions: four saved neighbour factions and the goodwill table

Rows: FEATURES 78 (RC2 traders: faction table replaces `TradeState.goodwill`), 79 (RC3 events), 54 (RC1: release and capture goodwill). Proposed new row **NEW-B12** "Factions: 4 neighbours per colony, goodwill, status, drift".
Research: `specs/research/B-people.md` section 7. Conventions (scale, time, sources, integrator hooks): see `B-1-thoughts.md`.
Lead decision: 4 saved neighbour factions per colony; replaces `TradeState.goodwill`.

## Behaviour

### The factions (seeded from the camp seed at founding)
| Slot | Kind | Start | Natural range | Behaviour | Source |
|---|---|---|---|---|---|
| 0 | Civil settlement | 0 | -50..50 | traders; drifts toward range | colony-sim wiki "Factions" (civil unions -50..50) |
| 1 | Civil guild | 0 | -50..50 | traders | same |
| 2 | Rough union | -85 | -100..-80 | hostile start; can be improved to neutral at 0 | same (fierce tribes -100..-80) |
| 3 | Pirates | -100, locked | -100 | permanently hostile, source of raids, no goodwill from release/gifts | same (pirates and savage tribes locked at -100) |

Each has `name` (picked from a 24-name const list per kind in `factions.rs`, like `traders::NAMES`; **[Foundry choice]**).

### Status (hysteresis, Factions page)
* Hostile at goodwill <= -75. A hostile faction becomes neutral at >= 0.
* Neutral becomes ally at >= +75; an ally stays ally until it falls to <= 0 (then neutral).
* `Status { Hostile, Neutral, Ally }` is stored (not derived) so the hysteresis holds.

### Drift (Factions page): per day, above the natural maximum goodwill falls by **0.4**; below the natural minimum it rises by **0.2**. Goodwill is stored as `f32` and shown rounded. Locked factions never move.

### Goodwill table (one `pub fn` or const per row; all in `factions.rs`)
| Event | Change | Source |
|---|---|---|
| Release a healthy prisoner of F | +12 (+15 if it moves goodwill toward F's natural level); none for locked factions | Factions + Prisoner pages |
| Fulfil a trade request | +12 | Factions |
| Trade | +1 per 500 silver traded | Trade/Factions |
| Gift while goodwill < 0 | +1 per 40 silver | Factions |
| Gift 0..75 | diminishing: linear taper from 1 per 40 to 1 per 160 **[unsourced shape]** | Factions (endpoints only) |
| Gift >= 75 | +1 per 160 silver | Factions |
| Return a rescued member healthy | +16 | Factions |
| Call a caravan | -15, once per faction per 4 days | Trade |
| Damage a member | ranged damage x1.5, melee damage x2 (goodwill points per Foundry HP point **[unsourced scale; 1:1 tuning]**) | Factions |
| Kill an allied visitor | -5 | Factions |
| Strip a downed member | -40 | Factions |
| Take organs/limbs without cause | -20 | Factions |
| Arrest a visiting member / capture a neutral or allied member | goodwill set to min(current, -76), status Hostile | Factions + Prisoner |
| Kill the lead trader | -20 (Foundry's current value; wiki gives none) | `traders.rs:586` |
* **Emerald ratio (O12):** `SILVER_PER_EMERALD = 10` **[Foundry choice from O12: 1 goodwill per 50 emeralds]**; so gifts are 1 per 4 emeralds below 0 and 1 per 16 at 75+.
* **Visit chance (Trade page):** by non-hostile factions of the 4: 0 -> 0%, 1 -> 60%, 2 -> 73.3%, 3 -> 86.7%, 4 -> 100%. Pirates are locked hostile, so the best case is 86.7%; `visit_chance(non_hostile)` implements the table as is.
* **Trader kinds per faction:** civil settlement: bulk, exotic, slaver; guild: bulk, exotic; rough union (when not hostile): combat; pirates: none **[Foundry choice; wiki only names the kinds]**.

## Data model
* `Faction { id: u8, name: String, kind: FactionKind, goodwill: f32, status: Status, last_call: Option<u64>, trade_rest: u32 }` (`trade_rest` = emeralds traded not yet worth a point); `FactionBook { list: Vec<Faction>, drift_day: u64 }`.
* API: `FactionBook::new(seed)`, `from_legacy(old_goodwill: i32)` (old 0..100 -> `old - 50` clamped to the civil range, written to both civil slots; default 50 -> 0), `change(id, delta, now) -> Status`, `set_at_most(id, -76)`, `daily(now)` (drift), `non_hostile()`, `visit_chance(n)`, `can_call(id, now)`, `call(id, now) -> bool`, `add_trade(id, emeralds)`, `gift(id, emeralds) -> f32`, `hostile_ids()`.
* Saved on the camp as `Camp.factions: FactionBook` (`#[serde(default)]`, empty -> `ensure(seed, trade.goodwill)` on first tick). `TradeState.goodwill` is removed by B-6.

## UI / menus
None here: the Neighbours section is built by B-6 (`traders.rs::page`). `/foundry factions` debug (list) and `/foundry goodwill <faction> <n>` (op level 2) as integrator hooks in `engine/commands.rs`.
Lang: `faction.foundry_settlements.kind_*` (4), `.status_*` (3), `message.foundry_settlements.faction_hostile`, `.faction_ally` ("%s is now hostile/allied"), German by the generator.

## Owned files (exclusive)
- `src/core/factions.rs` (new)
- `src/core/tests/faction_tests.rs` (new)
- Integrator hooks: `mod.rs`, `tests.rs`, `camp.rs` (field + `ensure` + daily call), `engine/commands.rs`, lang.

## Unit tests (`faction_tests.rs`)
1. `seed_is_deterministic_and_has_four`: same seed -> same names/kinds; slot goodwills 0, 0, -85, -100.
2. `status_hysteresis`: -80 hostile; -30 still hostile; 0 neutral; 75 ally; 40 still ally; 0 neutral again; -75 hostile.
3. `drift`: civil at 60 loses 0.4/day to 50; at -60 gains 0.2/day; rough union at -95 stays; pirates never move.
4. `release_table`: +12; +15 when moving toward natural (rough union at -85 -> -70); locked gets 0.
5. `gift_curve`: 40 silver below 0 = +1; at 75+ 160 = +1; monotone taper between.
6. `trade_adds_per_500_silver`: 49 emeralds -> 0 (rest 49), then 1 emerald -> +1.
7. `visit_chance_table`: 0/60/73.3/86.7/100 %.
8. `call_cooldown`: first call -15, second within 4 days refused, after 4 days allowed; locked cannot be called.
9. `arrest_sets_hostile`: a neutral at +10 -> <= -76 Hostile; an already lower value is kept.
10. `legacy_migration`: old goodwill 50 -> civil slots 0; 100 -> 50; 0 -> -50.
11. `save_round_trip_and_empty_default`.

## PC test step (mode `people`, step P2)
Found a camp; `/foundry factions` prints four neighbours; `/foundry goodwill <civil> 80` -> "now allied" chat line; `/foundry goodwill <civil> -80` -> "now hostile"; reload the world and the list is identical (`evidence/people-p2.log`).

## Dependencies
None (pure). B-3, B-6, B-8, B-9, B-downed consume it.
