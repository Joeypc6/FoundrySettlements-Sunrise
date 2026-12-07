# BP2-operations: surgery orders, bills, harvest, transplant items

Rows: FEATURES 63 (BP2). Research: `specs/research/C-body.md` section 3 (BP2) and section 1. Written 2026-12-06 against main 4f366eb. Merge after BP1-wiring, RC4-medical, BP1-infection.

## Lead decisions applied (2026-12-06)

* **D4/D5:** operations are ordered by the player with an "Operations" bill on the colonist screen (and on the prisoner page). **No consent mechanic** (the colony sim). The colony sim mood penalties.
* **D7:** part items carry hp and age in an item data component (like garment quality, AP-quality-stack).
* **alignment:** surgery floor, surgery success, harvest mood are the colony sim's (table below).

## Behaviour

### 1. Bills (D4)
`Colonist.ops: Vec<OpBill>` (`#[serde(default)]`), `OpBill { id: u32, part: PartRef, op: OpKind, item: Option<String> }`:
`PartRef { kind: Kind, side: Side, index: u8 }` (index-stable across saves, resolved with `Body::find`), `OpKind { Remove, Harvest, Install }`.
Max 5 open bills per colonist. The player adds a bill on the **Operations page** (below), removes it with right click. `Install` bills name the item (a natural part from the stockpile or a prosthetic/bionic).

### 2. The job
`JobKey::Operate { patient: u32, bill: u32 }` (new, next to `Treat` in jobs.rs), `Work::Doctor`. Planned by `Work::plan_operations` when a bill is open and:
* the patient is in a hospital bed (existing `plan_sickbed` is extended: a patient with a bill goes to a free hospital bed; prisoners are carried by the warden/haul code the same way as the sick; a corpse bill needs the corpse container, D6 below);
* the doctor has `skill >= required` (the colony sim: install wooden 3 .. implants 5; Remove 0; **speccer choice**: install Simple prosthetic 4, natural part install 5; Bionic/Advanced/Relic 5);
* for Install, the item is in the stockpile or on the patient (`self.fetch`).
`Detail::Operate { bill }`, `Action::Operate { patient, bill }`; stages: fetch item, walk, `Stage::timed(at, Action::Operate, work_secs x 20)` with `work_secs`: Remove/Harvest 30 s, Install natural 45 s, Install prosthetic = `def.work_secs / 6` clamped 30-80 s (speccer choice; the colony sim relic install 2 500 ticks = 41.7 s, removal 2 000 ticks = 33.3 s, the page numbers used for the relic row).
Medicine items consumed (herbal or better): `bionics::install_medicine(def)` for installs (relic 2, the colony sim "2 herbal-or-better for install"; every other install 1, speccer choice), 1 for a removal; `choose_medicine` (RC4) picks the grade; no medicine -> `Reason::WaitingFor`. Operation result calls `surgery::remove` / `surgery::install` with the setting below; the output item (removed part) is `give`n to the stockpile with the data component.

### 3. Setting and success chance (aligned to the colony sim Surgery page)
```
chance = clamp( skill_f x manipulation x sight x bed_f x clean_f x light_f x potency x op_f , 0.0, 0.98 )
skill_f:  s <= 5: 0.10 + 0.10 s      (0.10 at 0, 0.60 at 5)
          s >  5: 0.60 + 0.06 (s-5)  (0.90 at 10; 100% at 15 is out of range, Foundry skills stop at 10)
manipulation, sight: the doctor's capacities, each min(1.0)  (Body::capacities, BP1-wiring)
bed_f:    hospital bed 1.15, other bed 1.0; no bed -> Refusal::NoBed (the colony sim needs a bed; Ground/Spot removed)
clean_f:  linear between cleanliness -5 -> 0.6 and +0.6 (sterile) -> 1.018 (clamped); outdoors 0.6 x 0.85 = 0.51
light_f:  0.75 + 0.25 x light (0..1)           (the colony sim "down to 0.75 in the dark")
potency:  none 0.3, herbal 0.6, medicine 1.0, advanced medicine 1.6
op_f:     Remove 1.2, Harvest 1.2, Install 1.0 (all installs, regardless of tier)
```
Corpse operations keep success 1.0. (Midpoints of `clean_f` are an interpolation, wiki gives only the ends: **speccer choice**.)
Failure (`botch`) unchanged (30% max HP cut, 10% extra 25 damage; RW's three failure classes unverified).

### 4. Changes vs the old numbers (every one)
| item | before | after |
|---|---|---|
| skill factor | `0.35 + 0.065 s` (35% at 0) | 10% at 0, 60% at 5, 90% at 10 |
| medicine factor | 0.7/0.85/1.0/1.15 | 0.3/0.6/1.0/1.6 |
| bed | hospital 1.0, bed 0.9, spot 0.75, ground 0.6 | hospital 1.15, bed 1.0, none refused |
| light | `0.7 + 0.3 light` | `0.75 + 0.25 light` |
| remove | 1.0 (limb) / 0.9 | 1.2 |
| install | 0.8-1.0 by tier | 1.0 |
| cleanliness, manipulation, sight | absent | added |
| harvest mood | prisoner -15, colonists -4 (14 d); dead colonist -3 (7 d); stranger corpse 0 | below |

### 5. Mood (the colony sim Organ harvest numbers)
`MoodHit { patient: f32, colonists: f32, days: f32 }`:
* **Living prisoner** (Remove/Harvest of a living non-colonist): victim thought "my organ harvested" **-30 per organ**, stacks x0.75 each, max 5 stacks; every colonist "knows organ harvested" **-5**, 7.5 days, stacks x0.75, max 5.
* Colonist's own medical removal (with a Remove bill on a free colonist): no mood effect (consensual in the colony sim terms; **speccer choice**).
* **Dead colonist's body** harvested: colonists -5 (the same "knows" thought), 7.5 d.
* Stranger/enemy corpse: 0.
* Observing a corpse -4 for 0.5 day (3 stacks) and a rotting corpse -6 are theme-E/RM1 room-mood items (not here).
* **Traits:** Psychopath and Bloodlust colonists ignore the "knows" thought; Bloodlust doctor +4 for the operation (`traits.rs` has `T::Bloodlust`, `T::Psychopath`); there is no Cannibal trait: not implemented. No Ideology.
* Prisoner faction anger: a harmful op on a prisoner records `EventKind::OrganHarvest` and feeds the existing prisoner resistance/faction anger (prison.rs); exact amount = existing `Attacked` pattern, **speccer choice**: +1 anger step per organ.
`Memory` gets `EventKind::OrganHarvest { who: String }` (people.rs, owner of EventKind lines for this spec only).

### 6. Corpses (D6 speccer choice)
A dead colonist leaves a **body item** `foundry_settlements:colonist_body` (single stack, component `foundry_settlements:body` = `{ name, parts: Vec<(Kind, Side, index, hp_frac)>, died_day }`) dropped at the death place and picked up by haulers into the "Morgue" stockpile or any chest; stranger bodies are produced the same way when an enemy dies near a colony (`foundry_settlements:stranger_body`). A doctor with an Operate bill on a body item works it in a hospital bed as a **corpse patient** (no living body entity); age_days from `died_day`; rot `ROT_DAYS = 4.0` (existing). Engine work: `World::spawn_body_item`. If this engine work cannot ship in the same milestone, corpse operations are disabled (the code path is behind `Patient::Corpse` and tests still run) - flagged for the lead.

## Data model

* `Colonist.ops: Vec<OpBill>`; `PartRef`; `OpKind`; `surgery::Refusal::NoBed`; `Report.cured_infection` (BP1-infection).
* **Item component (D7)** `foundry_settlements:part` (custom data component, persistent, synced): `{ hp: f32 (0..1), age_days: f32, quality? none }` stored as a compound with floats `hp` and `age`; the camp keeps no ledger. Aging: a part stack's `age` is advanced by the camp once per game hour for every stack in known containers (`Storage::Open` in a player inventory/ground, `Container` in chests, `Cold` from TS1's `storage_for`), through `World::stack_components(pos) -> Vec<..>`/`set_stack_component` (new, defaults). Same two-function fallback as AP-quality-stack: `minecraft:custom_data` `{"foundry_part": {"hp": f, "age": f}}` if a custom component type cannot be registered. Functions: `pub fn part_component(item: &PartItem) -> PartData`, `pub fn part_from_component(id: &str, data: Option<PartData>) -> PartItem` (None = fresh, hp 1.0, age 0).
* Tooltip lines: `Condition: Fresh|Stale|Rotten` (colour green/yellow/red), `Health: N%`, `Age: x.x days` (natural parts only).

## Owned files (exclusive)

* `src/core/surgery.rs` (new): the `pub mod surgery` block moved out of body.rs unchanged plus the numbers above; `body.rs` keeps one line `pub use super::surgery;` so `body::surgery::` paths in tests and callers still compile; **BP2 owns that single final hunk of body.rs** (delete the module, add the re-export) and nothing else in body.rs
* `src/core/body_tests.rs`: only the tests that use `surgery::` / `success_chance`; moved to `src/core/tests/surgery_tests.rs` (new)
* `src/core/part_items.rs` (new: component functions, tooltip lines, aging step)
* `src/core/jobs.rs`: only `JobKey::Operate`, `Detail::Operate`, `Action::Operate`
* `src/core/work.rs`: `plan_operations` (new) and the `Detail::Operate` expansion; RC4 owns the rest of the file
* `src/core/camp.rs`, **only**: `Colonist.ops`, `Action::Operate` handling, `plan_sickbed` extension for bills, `Camp::part_aging`
* `src/core/screens.rs`: the new `Screen::Operations(id)` page and `Click::Op` variants plus the prisoner-page button; no other page
* `src/core/people.rs`: `EventKind::OrganHarvest`
* `src/engine/screens.rs` (renders the new page via the existing generic page renderer if no change is needed, else only the dispatch lines), `src/engine/world.rs`: the three world methods (`spawn_body_item`, `stack_components`, `set_stack_component`); `src/engine/part_item.rs` (new: component registration + tooltip, one `register` call added by the integrator)

## UI

* **Operations page** (`Screen::Operations(id)`, reached from the colonist page by an "Operations" button; and from the prisoner page row): left column lists the body: each part kind with side, state (Natural / Missing / Fitted <item>), hp %, injuries; click a part -> options row: *Remove*, *Harvest* (living prisoner), *Install natural*, *Install prosthetic* (cycles through items the colony has that fit the slot; item shown with its condition). Right column = the open bills (right click = delete). Each button shows the predicted success chance for the best available doctor and a red line on Lethal ("would kill").
* Lethal Remove on a colonist is refused (`Refusal::Lethal`, kept; the colony sim also blocks the colonist case, **unverified**); on a prisoner it is allowed with a confirm click.
* Lang keys from `line!` defaults; German via generator.

## Assets

Page icons reuse existing item models. Part item textures are `specs/ART-part-icons.md`'s (budget handled there, not duplicated). New item `colonist_body` / `stranger_body`: model + texture + lang entries, **plain flat sack icon** drawn procedurally by `tools/` (no AI credits, no gore).

## Unit tests (`surgery_tests.rs`, `part_items_tests.rs`)

1. `success_table`: skill 0/5/10 with all else 1.0 -> 0.10 x 1.15 ... exact products; cap 0.98; medicine none 0.3.
2. `no_bed_refused`; `hospital_bed_1_15`; `outdoors_0_51`.
3. `remove_1_2_vs_install_1_0`.
4. `mood_prisoner_minus30_colonists_minus5_7_5_days`; `psychopath_and_bloodlust_ignore`; `colonist_own_removal_no_mood`; `stack_x0_75_max5`.
5. `lethal_removal_refused_for_colonist_allowed_for_prisoner`.
6. `bill_resolves_part_after_save_load`; `max_5_bills`.
7. `item_component_roundtrip`; `missing_component_is_fresh_hp1`; `aging_rates_open_container_cold`; `rotten_install_refused`.
8. `corpse_age_from_died_day`; `doctor_skill_gates` (wooden 3, simple 4, bionic 5; remove 0).
9. `old_surgery_tests_still_pass_after_move` (the `use super::body::surgery` path).

## PC test step

Build the hospital, order via the Operations page: Remove a prisoner's kidney (watch -30/-5 moods on the colonist cards, the item in the stockpile with tooltip Condition/Health), then Install it into a colonist who lost one; screenshot the page with the success chances, the item tooltip and the mood line.

## Dependencies

BP1-wiring (Body in the camp), RC4-medical (hospital room, `choose_medicine`, `TendCtx`), BP1-infection (`cured_infection`), D7 component API (fallback exists), engine body-item spawn (D6, may slip).
