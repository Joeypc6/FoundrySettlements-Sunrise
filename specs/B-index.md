# Theme B (people, mind, trade, raids): index, ownership, order, owner decisions

Written 2026-12-06 from `specs/research/B-people.md`, `FEATURES.md`, `MINECOLONIES-PLAN.md` (RC1, RC2, RC3, MB, RM2) and Foundry main `4f366eb`. Docs only; no code changed, nothing committed. Lead decisions O1, O2, O8 and the others in the brief are applied, not reopened.
Every spec has: rows, owned files, numbers with a source, unit tests, PC check, dependencies. Marks: **[unsourced]** (no number found, named tunable constant), **[proposed]** / **[Foundry choice]** (a Foundry decision, tunable).

## Lanes in order

| # | Spec | What | Files owned (exclusive) | Depends on |
|---|---|---|---|---|
| 1 | `B-1-thoughts.md` | scale rule (x2, time x0.4), generic timed thoughts, trait mood x2 | `thoughts.rs`, `tests/thoughts_tests.rs`, `traits.rs` | none |
| 2 | `B-2-factions.md` | 4 saved neighbour factions, status, drift, goodwill table | `factions.rs`, `tests/faction_tests.rs` | none (parallel with 1) |
| 3a | `B-3-prison.md` stage a | carry persistence, never drop a captive, O2 break rule, `JailEvent` queue | `jail.rs`, `prison.rs`, `jail_tests.rs` | none (**start immediately**, data-loss bug) |
| 4 | `B-downed.md` (pure files first) | downed-or-dead roll, raid morale/flee, kidnap rules, corpse event type | `downed_fate.rs`, `raid_ai.rs`, `tests/downed_fate_tests.rs`, `tests/raid_ai_tests.rs` | B-2 for faction types only |
| 3b | `B-3-prison.md` stage b | faction link, prison thoughts, arrest, cell mood, jailbreak hook | (same files as 3a, same owner) | B-1, B-2 |
| 5 | `B-4-death-thoughts.md` | death, loss, witness, harvest thoughts; consumes `JailEvent`s | `death_thoughts.rs`, `tests/death_thought_tests.rs` | B-1, B-3 |
| 6 | `B-5-room-mood.md` | finish RM2 (barracks column, outside -4, table/raw food, onto the engine) | `room_mood.rs`, `tests/room_mood_tests.rs` | B-1 |
| 7 | `B-6-trade.md` | faction caravans, call a caravan, item classes, goodwill by value; **moves event tests to `tests/events_tests.rs`** | `traders.rs`, `trade_tests.rs` (+creates `events_tests.rs`) | B-2 (B-3 for `sell_prisoner`) |
| 8 | `B-7-mental-breaks.md` | thresholds -30/-60/-90, weights, population ramps, 6 new break types | `mind.rs`, `break_visual.rs`, `tests/mind_tests.rs` | B-1 (B-3 for jailbreak) |
| 9 | `B-8-events.md` | wanderer 24 h window, guest factions, MC Tavern model, `Role::Kidnapped` | `events.rs`, `tests/events_tests.rs` (after B-6) | B-2, B-4, B-6 |
| 10 | `B-9-raids.md` | MC night scheduler, raid level, size formula, adaptive 15%/5%, faction raiders | `raids.rs`, `tests/raids_tests.rs` | B-2, B-downed (raid groups) |
| 11 | `B-downed.md` (wiring) | death-on-down tick, flee/kidnap/ransom/rescue site running, hostile downed visuals | (same files as step 4, same owner) | B-3, B-4, B-8, B-9, `C-downed-colonists.md` |
| 12 | `B-10-inspirations.md` | inspiration roll, 6 types, Tortured Artist payoff | `inspiration.rs`, `tests/inspiration_tests.rs` | B-1, B-7 (B-3, B-6 params) |
| 13 | `B-11-social.md` | timed opinions, interactions, social fights, friend threshold 20 | `social.rs`, `people.rs`, `tests/social_tests.rs` | B-1 (B-3, B-7, B-8 hooks) |

Parallel start: 1, 2, 3a and the pure part of `B-downed` have no mutual file or code dependency.
Same-owner two-stage lanes (3a/3b, downed pure/wiring) keep the "no shared file" rule: one owner per file for the whole theme.

## Proposed FEATURES rows (final numbering in REVIEW.md section 4: NEW-B1..B15 = rows 94..108)
NEW-B1 thoughts engine (B-1) / NEW-B2 break weights, ramps, extra types (B-7) / NEW-B3 events window, Tavern (B-8) / NEW-B4 raids (B-9) / NEW-B5 inspirations (B-10) / NEW-B6 social (B-11) / NEW-B7 downed-or-dead roll, NEW-B8 raider flight, NEW-B9 kidnapping and ransom/rescue, NEW-B10 downed hostile shown, NEW-B11 corpse events (B-downed) / NEW-B12 factions (B-2) / NEW-B13 prisoners persistent + arrest (B-3) / NEW-B14 death thoughts (B-4) / NEW-B15 trade by faction (B-6).
Existing rows touched: 13, 38, 39, 47-49, 54, 66, 67, 69, 78, 79. Row 69 (RM2) is already Partial in `FEATURES.md` (`room_mood.rs` landed); `MINECOLONIES-PLAN.md` still says "todo" and research B predates it: `B-5` is only the remainder. FEATURES 84-93 are already proposed by theme A and C; use these NEW-B labels until the lead renumbers.

## Shared files: who edits what
* **Named shared registries (lead):** lang (`assets/.../lang/*.json`, merged in one pass; every spec uses `line!` defaults and German by the generator), creative tab, `mod.rs` (one `pub mod` line per new file, alphabetical; plus the `World` trait methods listed below).
* **Shared files (LEAD DECISION 2026-12-06, final; overrides the earlier "integrator-only" proposal):** `camp.rs`, `screens.rs`, `engine/commands.rs`, `engine/world.rs`, `engine/jade.rs` and `tests.rs` are touched by several themes. Each lane edits **its own hook lines** in them; the integrator only resolves merge conflicts. The "Integrator hooks" lists in each spec are therefore that lane's own edits. Hunks are located by function name, not line number (line numbers in the specs are from main `4f366eb`; main is now `a49bf9a5`).
* **Cross-theme files read or called, not edited:** `rooms.rs` (E), `body.rs`/`downed.rs`/`BP1-wiring` (C: `B-downed` fills C's `downed_roll` stub with `pub use`), `sculpture.rs`/`garments.rs` (inspired creativity: one-line calls by their owners), `modules.rs`/`requests` (complaint timers parked).
* **New `World` trait methods (each default no-op, one definition):** `kill_creature`, `despawn`, `order_goto`, `freeze`, `set_downed_pose`, `recent_hits`, `drop_items`, `restore_colonist` (B-downed); `spawn_raid_party`, `difficulty` (B-9); `set_move_speed` (B-10, optional).
* **Test-file hand-over:** B-6 moves the event tests out of `trade_tests.rs` into `tests/events_tests.rs` as its first commit; B-8 owns that file afterwards.
* **Event queues:** `JailRt.events` (B-3, lives one camp tick, read by B-4 and B-11 without draining) and `Camp.rt.corpse_events` (B-downed, drained by the corpse spec).

## Corrections to the research doc found while specifying
1. **Break durations:** all 13 already match the wiki after the colony sim ticks x0.4 (60 000 -> 24 000 ticks/day); research B 2.3's "three differ" is wrong.
2. **RM2 is largely built** (`room_mood.rs`, 7 tests); only barracks column, outside -4, new meal/sleep thoughts and the engine move remain.
3. **Break thresholds** under O1: the minor threshold is -30 (35%), not -50; `-50/-71/-93` was a different mapping.
4. **MineColonies raid level** (research said untraced): `5 + skillSum/100` per adult, `5 + level^2/5` per building, `+3` per research, x population factor; defaults average 14 / minimum 10 nights, spawn modifier 60 (`B-9`).
5. **Wiki data read for the downed lane:** death-on-down base chances by population intent, difficulty factor, raid flee 40-70% / 10-15 h, "Colonist banished -3 6 d", "Colonist lost -6 6 d", "Rescued +18 30 d", "Traveler arrested -12 10 d".

## Parked (not specced; reasons)
* RC4 people side (complaint timers 7/14 days, "rescued me" opinion, assignment by hospital level): needs the H2 requests API (theme A) and C's hospital spec (`RC4-medical.md`).
* Romance, marriage, family (O11): deferred by the lead.
* Quests (bandit camp, peace talks), manhunter, mass insanity, infestations, ships, sapper/siege strategies: out of scope for a medieval start; the Events page's last 21k characters and the Quests page were not read.
* Corpses and graves: another writer; `B-downed.md` section 6 leaves the `CorpseEvent` hook.

## Owner decisions: ALL RESOLVED by the lead (2026-12-06, final; see REVIEW.md section 5). Items below keep their original wording with the resolution added.

## (historical) open decisions
1. **RESOLVED: keep -30/-60/-90 (mood x2).** **Break threshold balance (B-7).** O1 gives -30/-60/-90; mood is not the colony sim-calibrated, so breaks start earlier than at -50. Keep -30 and tune in the PC step, or keep -50 as a Foundry rule?
2. **RESOLVED: the roll applies to ALL non-colonist humanlikes (guests, traders, prisoners too); B-downed edited.** **Death roll scope (B-downed).** The lead asked for "non-colonist humanlikes"; the wiki rolls only for **enemy** pawns. Spec: hostile raiders only; neutral/allied guests and prisoners are never rolled. Confirm.
3. **Death roll formula (B-downed).** Base chance table is sourced; reading the difficulty rows as a multiplier, the population mapping and the weapon-tier/damage-type factors (0.5/1.0/1.5, blunt 0.5, burn 0.75) are **[proposed]**. Confirm or give values.
4. **RESOLVED: ransom AND rescue site both offered; the numbers stay [proposed].** **Kidnapping numbers (B-downed).** The wiki gives no numbers: 25% kidnappers, 40-block seek, no defender within 6 blocks, 4-day window, ransom `60 + 10 x level` emeralds, rescue site 2 + level/4 pillagers are all **[proposed]**. Is the rescue-site camp wanted, or ransom only?
5. **RESOLVED: default 24, configurable up to MineColonies' 80 (range 6..80).** **Max raiders default (B-9).** MC default 80, spec 24 for TPS. Choose.
6. **Silence on a wanderer (B-8).** Rejecting is -3 mood (sourced). Letting the 24 h pass costs nothing in the spec **[unsourced]**; the colony sim may treat it as a reject.
7. **RESOLVED: read 2026-12-06, tables filled in B-5 (dining/rec/hospital/prison cell).** **Wiki rows not readable (B-5).** Dining, rec, hospital and prison-cell thought tables were behind the page truncation; Foundry reuses the bedroom table. Someone should read the Thoughts page past character 100 000 before the PC step.
8. **RESOLVED: lanes edit their own hook lines (see Shared files above).** **Integrator-file convention** (above): confirm that `camp.rs`/`screens.rs`/`engine/*.rs`/`tests.rs` hook lines are applied by the integrator.
9. **Arrest of own colonists (O3):** specified as the last step of B-3b; the traveller/guest arrest is first. Drop the colonist case if the engine cannot move an existing colonist into a cell.
