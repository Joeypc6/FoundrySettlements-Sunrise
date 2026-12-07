# B-1 thoughts: one scale rule and the generic timed-thought engine

Rows: FEATURES 38 (traits and mood, re-based), 66 (MB1 catharsis/insult thoughts move onto the engine, done in B-7), 69 (RM2, moves onto the engine in B-5). Proposed new row **NEW-B1** "Thoughts: timed mood thoughts with stack rules and trait nullifiers" (integrator assigns the number).
Research: `specs/research/B-people.md` section 0 (scale), 3.4 (engine), 10 step 2. Lead decisions O1 (all the colony sim mood numbers x2) and "generic timed thoughts are step 2".

## Conventions every B lane uses (defined here)

* **Mood scale (O1).** Foundry mood is -100..100, the colony sim 0..100. Every the colony sim *mood number* (a thought's value, a trait's mood offset) is stored **raw** (as the wiki prints it) and multiplied by `thoughts::SCALE = 2` where it is summed. Levels convert as `mood = 2 x percent - 100` (35% -> -30). Opinion numbers (-100..100 in the colony sim too) are **not** scaled.
* **Time scale.** A Foundry day is 24 000 ticks, a the colony sim day 60 000. Day counts are copied as days; the colony sim *tick* counts are multiplied by **0.4** (`thoughts::RW_TICKS = 0.4`). `mind.rs::BreakKind::duration` already follows this (40-60k the colony sim ticks = 16-24k Foundry ticks), so the research doc's "3 durations differ" finding (research B 2.3) is wrong: all 13 durations match.
* **Sources:** every number in a B spec carries a source: a wiki page (`colony-sim wiki: <Page>`), a MineColonies file (`MC/` = `com/minecolonies/` under `<minecolonies-src>\src\main\java\`), the Foundry file it is already in, or **[unsourced]** (no number was found; the value is a named, tunable constant) or **[Foundry choice]**.
* **Integrator hooks.** `camp.rs`, `screens.rs`, `engine/commands.rs`, `engine/world.rs` and `tests.rs` are touched by several themes. No lane owns them: a lane lists its hook lines (call sites, struct fields, `mod`/`World` trait methods) under "Integrator hooks" and the integrator applies them in lane order. Shared registries named by the lead (lang, creative tab, `mod.rs`) are edited by the integrator too.

## Behaviour

### The engine (`src/core/thoughts.rs`, new)
* `ThoughtDef { key: &'static str, en: &'static str, raw: i32, span: u64, stack_limit: u8, stack_mult: f32, nullified_by: &'static [Trait] }` as `const` items; `key` is the lang key `thought.foundry_settlements.<key>`.
* `Thought { key: String, raw: i32, until: u64, source: Option<u32> }` saved; `ThoughtBook { list: Vec<Thought> }` saved on the colonist with `#[serde(default)]`, capped at 64 entries (oldest expired first).
* `ThoughtBook::add(def, now, traits)`: refuses when a trait of `nullified_by` is present; same-key entries stack up to `stack_limit` (oldest dropped past it). `add_raw(key, raw, span, ...)` for thoughts with a computed value (room impressiveness, B-5).
* `ThoughtBook::total(now, traits) -> i32` (Foundry points): per key, the n-th active stack is worth `raw x stack_mult^(n-1)`; the sum of all keys is multiplied by `SCALE`. `lines(now)` returns `(Line, value)` for the colonist's info sheet; `prune(now)` drops expired entries.
* Defaults: `stack_limit` 1, `stack_mult` 0.9 **[unsourced for the Thoughts page; 0.9 is the Social page's stated opinion stack multiplier (colony-sim wiki "Social") and the Mental break page's "-33 at 10 stacked insults" (5 x (1-0.9^10)/0.1 = 32.6) confirms it for insults]**. Defs with another multiplier name it (organ harvest 0.75, catharsis 0.5).
* Catharsis def: raw +40, 3 days, stack 5, **mult 0.75 (changed 2026-12-06, see B-7; totals 80/140/185/219/245)**: was 0.5 with totals 80/120/140/150/155 = `mind.rs::catharsis_total` (source: colony-sim wiki "Mental_break" "+40 for 3 days, stacking up to 5 times with diminishing returns"; the 0.5 ratio is Foundry's, already tested).

### Mood sum (hook in `camp.rs` ~2190)
`mood = clamp(people::mood + traits::mood_offset + room_mood.mood + recreation + guilt + mind.mood_effect + garments + thoughts.total(now, traits), -100, 100)`. `Camp.guilt` stays until B-3 removes its last writer; `mind.buffs` stays until B-7 converts it; both keep working beside the engine in the meantime (no double count: B-1 adds no def that those two also produce).

### Trait scale fix (`traits.rs`)
`mood_offset` returns raw the colony sim points today (Sanguine +12, Optimist +6, Pessimist -6, Depressive -12, Tortured Artist -8, Night owl +8/-5, Undergrounder +-3, Ascetic +3, Greedy -8, Jealous -8, Recluse table, Bloodlust +12 for 4 days). They are **multiplied by 2** at the return (Sanguine +24 ...), one `* thoughts::SCALE` on the sum, so the match arms keep the wiki's numbers (source: colony-sim wiki "Traits"; Foundry file `traits.rs:370`). `break_threshold` is not changed here (B-7 re-bases the thresholds).

## Data model
* New saved field `Colonist.thoughts: ThoughtBook` (`#[serde(default)]`; old saves have none).
* `ThoughtDef` constants live in the lane file that uses them (`prison`/`jail` in B-3, `death_thoughts.rs` in B-4, `room_mood.rs` in B-5, `mind.rs` in B-7); `thoughts.rs` holds only the engine, `SCALE`, `RW_TICKS` and the catharsis def.

## UI / menus
* The colonist screen and Jade tooltip mood tooltip list `lines(now)` under the existing mood line (one lore line per thought: "Slept outside: -8"). Hook in the colonist screen builder (`screens.rs`, integrator).
* Debug: `/foundry thoughts <name>` lists them; `/foundry thought <name> <key> [raw]` adds one (op level 2). Hook in `engine/commands.rs`.
* Lang: `thought.foundry_settlements.catharsis`, `.thoughts_header`, `message.foundry_settlements.thoughts_none`, German by the generator.

## Owned files (exclusive)
- `src/core/thoughts.rs` (new)
- `src/core/tests/thoughts_tests.rs` (new)
- `src/core/traits.rs` (the `mood_offset` scale and its in-file tests)
- Integrator hooks: `mod.rs` (`pub mod thoughts;`), `tests.rs` (`mod thoughts_tests;`), `camp.rs` (field, mood sum, `ThoughtBook::prune` in the social pass), `screens.rs` (mood lore), `engine/commands.rs` (debug), lang.

## Unit tests (`thoughts_tests.rs`, VM)
1. `scale_is_two`: a raw +4 thought adds 8 to the total.
2. `stack_multiplier`: 3 insult stacks (raw -5, mult 0.9) total `round(2 x (5 + 4.5 + 4.05))`; 11th stack replaces the oldest (limit 10).
3. `expiry`: a thought is gone at `until`, `prune` removes it, `total` ignores expired entries before pruning.
4. `nullified_by_trait`: a def with `nullified_by: [Psychopath]` is refused for a psychopath, added for others.
5. `catharsis_matches_old_total`: five catharsis adds give 160, 280, 370, 438, 490 (was 160, 240, 280, 300, 310 at mult 0.5) (= 2 x `catharsis_total(n)`).
6. `cap_64`: the 65th add drops the oldest expired, else the oldest.
7. `save_round_trip_and_old_save`: JSON round trip; a colonist JSON without `thoughts` loads empty.
8. `trait_offsets_doubled`: Sanguine `mood_offset` = 24, Optimist 12, Pessimist -12, Depressive -24, Recluse alone (camp 1) = 24 (existing assertions in `traits.rs` updated).

## PC test step (the PC test script, mode `people`, step P1)
Camp with 2 colonists. `/foundry thought Ada slept_outside` (added as raw -4 for 1 day); the colonist screen mood line drops by 8 and its lore shows "Slept outside: -8"; `/foundry thoughts Ada` prints it; wait past expiry with the tick fast-forward of `tools/pc-scenario-h2.md` and the line is gone (`evidence/people-p1.png`).

## Dependencies
None. B-3, B-4, B-5, B-7 and B-11 hang off it.
