# B-10 inspirations: the good side of mood

Rows: FEATURES 66 (the Tortured Artist payoff), 47 (RPG). Proposed new row **NEW-B5** "Inspirations: roll, types, effects". Later lane (lead: "inspirations come in a later lane").
Research: `specs/research/B-people.md` 2.4.5 (colony-sim wiki "Inspiration"). Conventions: `B-1-thoughts.md`.

## Behaviour

### Roll
* Only while mood is **above 49% of 0..100**: Foundry mood `> -2` (`2 x 49 - 100 = -2`, B-1 scale rule; O6 follows O1).
* Mean time between inspirations `MTB = 410 - 400 x m` days, `m = (mood + 100) / 200` (0..1): mood 0 (m 0.5) -> 210 d, mood 60 (m 0.8) -> 90 d, mood 100 -> 10 d (wiki). Checked at the same cadence as breaks (`mind::CHECK_EVERY` 150 ticks): `chance = 1 - exp(-150 / (MTB x 24000))`.
* One inspiration at a time; none while a break is active. Inspirations last **8 days** (192 000 ticks), or until used where "next" is stated.
* **Which one:** weighted by the colonist's skill in the related work. The colony sim weights by passion (none 1, minor 2.5, major 5; creativity uses Artistic passion only). Foundry has no passions, so **[proposed]**: related profession level >= 8 -> weight 5, >= 5 -> 2.5, else 1.

### Types (wiki table; "needs" mapped to profession levels [proposed], the colony sim skill 3 = Foundry level 3)
| Type | Effect | Needs | Built here |
|---|---|---|---|
| Work frenzy | work speed x1.8 | none | yes: multiplier in work progress (hook) |
| Go frenzy | move speed x1.4 | not Slowpoke trait | yes if `World::set_move_speed` exists (default no-op; hook), else shown only |
| Inspired creativity | next item +2 quality levels (or until finished) | Sculptor/Smith/Builder level 3 | yes: `creativity_levels(c) -> u8` read by the sculpture lane (theme E, RM5) and `garment_crafted` (theme D) |
| Inspired recruitment | next prisoner recruited regardless of resistance | Warden/Social level 3 | yes via B-3 `recruit_roll(.., forced)` |
| Inspired trade | +18% trade price | Social level 3 | yes via B-6 `bonus` (1.18) |
| Inspired surgery | doubles surgery success (98% cap) | Doctor level 3 | `surgery_mult(c)` provided; theme C calls it |
| Shoot frenzy | +8 shooting accuracy | not Brawler/non-violent | not built (no accuracy model) |
| Inspired taming | next animal tamed | Animals 3 | not built (no taming) |
* **Tortured Artist:** after a break ends, 50% chance of Inspired Creativity (not after run wild or catatonic) (wiki). The trait payoff `T::TorturedArtist` -8 raw mood already exists.

### Applying
`Inspiration { kind, until, uses_left }` on `Colonist.mind` is **not** used (mind.rs is B-7's): saved as `Colonist.inspiration: Option<Inspiration>` (integrator field). `Camp::inspiration_mods(c, now) -> Mods { work: f32, walk: f32, quality: u8, surgery: f32, trade: f64, recruit: bool }` is the one read point; hook lines apply them at work progress, the sculpture/crafting quality roll, the recruit roll and the trade price.

## Data model
`Inspiration` saved; `inspiration.rs` holds `roll`, `weights`, `Kind`, `Mods`, constants.

## UI / menus
Colonist screen line "Inspired: work frenzy (6 days left)" and a chat line "%s is inspired!"; Jade status. Lang `inspiration.foundry_settlements.*` (6), German by generator.

## Owned files (exclusive)
- `src/core/inspiration.rs` (new), `src/core/tests/inspiration_tests.rs` (new)
- Integrator hooks: `mod.rs`, `tests.rs`, `camp.rs` (field, roll call at the break check, work-speed and recruit hooks), `screens.rs` (line), `sculpture.rs`/`garments.rs`/`body.rs` call sites belong to those themes (each adds one call to `inspiration_mods`), lang.

## Unit tests
1. `no_roll_at_or_below_minus_two`; `mtb_points`: mood 0 -> 210 d, 60 -> 90 d, 100 -> 10 d (to the nearest day).
2. `one_at_a_time_and_none_in_break`.
3. `weights_by_level`: level 8 weight 5, 5 -> 2.5, 4 -> 1.
4. `requirements_filter_types`: Social 2 cannot get recruitment or trade; Slowpoke cannot get go frenzy.
5. `lasts_eight_days`; `creativity_used_after_one_item`.
6. `tortured_artist_after_break`: 50% (seeded 10 000), none after run wild/catatonic.
7. `mods_values`: work 1.8, walk 1.4, quality +2, surgery x2 capped at 0.98, trade 1.18, recruit forced.
8. `save_round_trip`.

## PC test step (mode `people`, step P10)
`/foundry inspire Ada work` -> Ada's work speed visibly higher (a log of items/minute before and after) and her sheet shows "Inspired: work frenzy"; `/foundry inspire Bram trade` -> a trade price 18% better (`evidence/people-p10.log`).

## Dependencies
B-1 (engine), B-7 (break end hook for Tortured Artist), B-3 (`recruit_roll(forced)`), B-6 (`bonus`). Theme E/D/C call sites are one-liners.
