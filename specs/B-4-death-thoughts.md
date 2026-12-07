# B-4 death thoughts: deaths, losses, witnesses and organ harvest as mood

> **REVIEW 2026-12-06:** B-corpses asks this lane for two more defs: `witnessed_outsider_death` (-3 raw, 1 d, stack 1) and `witnessed_family_death` (-6 raw, 6 d, stack 1) (wiki-verified outsider; family from B-corpses [Th]). Add them to `death_thoughts.rs` with tests. Stack/mult values in the table below were corrected against the wiki.

Rows: FEATURES 13 (death leaves a memorial; now also a mood effect), 38. Proposed new row **NEW-B14** "Death, loss and harvest thoughts". Consumes the B-3 `JailEvent` queue for prison thoughts.
Research: `specs/research/B-people.md` 3.4 (death thoughts), `specs/research/C-body.md` row "Organ harvest mood" (line 32) and section 90. Conventions: `B-1-thoughts.md`. Lead decision: harvesting body parts only through an explicit player Operations bill (theme C owns the bill; this lane only defines the mood hit and the function the bill calls).

## Behaviour

### Defs (raw values, doubled by the engine; source colony-sim wiki "Thoughts" unless noted)
| Thought | Raw | Days | Stack (mult) | Who gets it | Nullified by |
|---|---|---|---|---|---|
| Colonist died | -3 | 6 | 5 (0.75) | every colonist | Psychopath **[unsourced which traits]** |
| Witnessed ally death | -5 | 2 | 5 (0.75) (wiki-sourced 2026-12-06; was 0.9 [unsourced]) | colonists within 24 blocks (line of sight not checked) | Psychopath, Bloodlust **[unsourced]** |
| My friend died | -10 | 20 | 5 | colonists whose standing to the dead is Friend (or Friendly until B-11 merges them) | Psychopath |
| My rival died | +10 | 10 | 5 | colonists whose standing is Rival | none |
| Traveler died | -12 | 10 | 5 | every colonist when a **guest** (wanderer, refugee, visitor, survivor) dies in the camp's care | Psychopath |
| Colonist lost (kidnapped / missing for good) | -6 | 6 | 5 (0.75) | every colonist | Psychopath |
| Rescued (the colonist brought back) | +18 | 30 | 5 (0.75) | the rescued colonist | none |
| My friend lost / My rival lost (a kidnapping that outlasted its window, B-downed) | -10 / +10 | 20 / 10 | 5 | friends / rivals | Psychopath for the friend one |
| Colonist banished (a wanderer rejected, B-8) | -3 | 6 | 5 (0.75) | every colonist | none |
* "Colonist died -3 6 d / witnessed -5 2 d / traveller -12 10 d / friend -10 20 d / rival +10 10 d" are research B 3.4 from the Thoughts page; "Colonist lost -6 6 d (5, 0.75)", "My friend lost -10 20 d", "My rival lost +10 10 d", "Traveler left behind -12 10 d", "Rescued +18 30 d", "Colonist banished -3 6 d" are the Thoughts page table read on 2026-12-06. Family rows (-8..-20 over 30 d) are not built (no family system; O11).
* **Organ harvest** (numbers from research C, the colony sim Thoughts/Organ harvesting): *colony thought* "Someone's organ was harvested" -5 raw, 7.5 days, stack 5 mult 0.75, every colonist of the camp; *victim thought* "My organ was harvested" -30 raw per organ, 7.5 days **[unsourced duration; C gives 75% stacking, up to 5 times]**, stack 5 mult 0.75; *observer* "Saw a corpse" -4 raw, 0.5 day, stack 3 (needs corpses, theme C D6, not built); "Rotting corpse" -6 raw. Psychopath and Bloodlust: no colony thought; a Bloodlust **doctor** gets +4 raw "Enjoyed the operation" 7.5 days. Cannibal trait does not exist; skipped.
* Harvest applies only to the explicit Operations bill: `Camp::note_harvest(victim: Option<ColonistId>, prisoner: bool, faction: Option<u8>, doctor: ColonistId, now)` is the one entry point theme C's bill calls after a successful harvest. It adds the colony thought to all colonists, the victim thought if a colonist, the doctor thought, and (prisoner of a non-hostile faction) `factions.change(faction, -20)` per Factions page "organs/limbs without cause".

### Hooks
* `Camp::on_colonist_died(dead, witnesses, now)` is called from the existing death code (memorial). It adds died/witnessed/friend/rival thoughts by `Bonds::standing` and distance.
* `Camp::on_guest_died(guest, now)` from `guest_lost`; B-8 adds the faction penalty, this lane only the "Traveler died" thought.
* `Camp::on_colonist_lost(c, now)` (called by B-downed on a kidnapping that outlasts its rescue window).
* `Camp::consume_jail_events(now)` converts the B-3 events to thoughts (executed guilty/innocent, released, sold, escaped, was imprisoned, traveler arrested) with the defs owned by B-3's `jail.rs` constants (this lane only calls them; no def duplicated).

## Data model
Defs are `const ThoughtDef`s in `death_thoughts.rs`; instances live in `Colonist.thoughts` (B-1). No new saved structure. `memory::EventKind::SawDeath` stays (memory only).

## UI / menus
Thoughts appear in the colonist screen mood lore (B-1). Chat line `message.foundry_settlements.colony_mourns` ("%s's death weighs on the camp") once per death. Lang keys `thought.foundry_settlements.*` for each def, German by generator.

## Owned files (exclusive)
- `src/core/death_thoughts.rs` (new), `src/core/tests/death_thought_tests.rs` (new)
- Integrator hooks: `mod.rs`, `tests.rs`, `camp.rs` (the three `on_*` call sites, the `consume_jail_events` call after `jail_tick`, deletion of the `guilt` field and sum once B-3b has landed), lang.

## Unit tests
1. `colonist_died_hits_all_but_psychopaths`: -3 x2 for 6 days.
2. `witness_radius_and_stack`: two witnesses at 10 and 40 blocks; only the near one; three deaths stack x0.75 (-5, -3.75, -2.8 raw; also `colonist_died` stacks 5 at 0.75).
3. `friend_and_rival`: friend -10 for 20 days, rival +10 for 10 days; a stranger gets only the colony thought.
4. `guest_death_traveler_thought` -12 x2 for 10 days.
5. `harvest_thoughts`: colony -5 stack 5 with 0.75; victim -30; psychopath none; Bloodlust doctor +4; prisoner of a civil faction -20 goodwill.
6. `jail_events_become_thoughts`: each `JailEvent` yields the B-3 table values.
7. `banished_and_lost_and_rescued` values and spans.
8. `old_save_loads`.

## PC test step (mode `people`, step P4)
Two colonists and a third who dies to a husk: `/foundry thoughts` on a survivor shows "Colonist died" and "Witnessed death" with doubled values; kill a guest (wanderer) and see "Traveler died" (`evidence/people-p4.log`).

## Dependencies
B-1 (engine). Consumes B-3 events (so B-3 first), B-2 for the harvest faction penalty. Theme C owns the harvest bill and corpses.
