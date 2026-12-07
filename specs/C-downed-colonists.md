# C-downed-colonists: colonists go DOWNED, not dead

Rows: new proposals (below). Research: `specs/research/C-body.md` (`DOWNED_BELOW`, `Capacities::is_downed`, `events.rs:500` downed-survivor rescue). Written 2026-12-06 against main 4f366eb. Merge after BP1-wiring and RC4-medical, before BP1-infection (merge order in BP1-wiring).
Theme B owns the **death roll for non-colonists and kidnapping** (`B-downed.md`, not written when this spec was made): referenced, not duplicated.

## Lead decisions applied (2026-12-06)

* Our own Sims go DOWNED, not dead, when body capacities say so: consciousness below `DOWNED_BELOW`, no working legs, or blood loss. The entity must no longer die at 0 HP.
* Death only through the colony sim's causes: blood loss, a destroyed vital part, or the downed death roll (B-downed.md).
* Other colonists carry a downed colonist to a hospital bed, the doctor going first (RC4).
* Visuals: the colonist lies on the ground; "Downed" shows in Jade, the tooltip and the citizen screen.

## Behaviour

### 1. When a colonist is downed
`downed::status(&Body) -> Downed { is: bool, why: Why }` (pure, new `src/core/downed.rs`):
* `consciousness < DOWNED_BELOW (0.30)` (existing constant; blood loss reaches it through `capacities()` blood term `blood/0.6`, pain too, so **blood loss downs before it kills**);
* `moving < 0.15` (no working legs: both missing, or spine gone; **speccer choice**: 0.15 is the colony sim's "minimum to be capable" for a capacity, taken from memory, unverified on the fetched pages; test pins the constant `MIN_MOVING`);
* `Why { Consciousness, Legs, BloodLoss }` for the message (BloodLoss when `blood < 0.6` is the lowest of the three terms).
Evaluated after every hit batch (BP1-wiring `apply_hits`), every body hour, and after surgery. Downed is **derived**, not saved; the entity is put in the lying pose and the task dropped when it turns true, stood up when false again (hysteresis: leaves downed only above `DOWNED_BELOW + 0.05` consciousness and `moving >= 0.2`, speccer choice to stop flicker).

### 2. No death at 0 HP
Entity health is mirrored from the body (BP1-wiring D1): `World::set_health(id, max(frac, 0.1) x max)` while `body.death()` is None, so the vanilla entity never reaches 0 on its own. Two engine pieces (MISSING-APIS candidates):
* **`World::protect_from_death(id, true)`** hook: cancel a lethal hurt on a colonist entity (preferred); the hit is still delivered to `drain_hits` first, so the body takes it.
* **Fallback** until the hook exists: entity health is kept in `[0.5, 1.0] x max` (mapped `0.5 + 0.5 frac`), so no single hit under 50% of max health can kill; larger single hits (a creeper) are a known gap, flagged in STATUS.
Only `Camp::kill_colonist(id, Death)` ends a colonist: **blood** (`blood <= 0`), **destroyed vital part** (heart, lungs, liver/kidney filtration, brain, head, torso: `Body::death()`), and the **downed death roll**: when a downed colonist is hit again, `B-downed.md`'s roll decides (fn `downed_roll(hit, &Body, rng) -> bool` provided by theme B; until it exists the roll is a stub returning false so colonists never die from it; the stub lives in `downed.rs` and is replaced by B's function, interface: `fn downed_roll(amount: f32, kind: Damage, max_hp_frac: f32, rng) -> bool`). **Accessors theme B calls (REVIEW 2026-12-06; B-downed uses the name `Camp::colonist_downed(id) -> bool`, which this spec did not define):** `Camp::colonist_downed(id)` = `rt.downed.contains(id)`; `Camp::kill_colonist` pushes a `CorpseEvent` (`CorpseKind::Colonist`, cause `Blood`/`VitalPart`/`DownedRoll`) through `Camp::push_corpse_event` (B-downed section 6) so B-corpses sees every colonist death. Kidnapping of downed colonists by raiders is theme B's too (an event handler may remove a downed colonist; `Camp::colonist_taken(id)` is only declared here).
`Death::name()` message "died of ..." unchanged (BP1-wiring).

### 3. Rescue
* A downed colonist is added to `Camp.rt.downed: Vec<ColonistId>` (serde skip) and **the first free doctor goes first**: RC4's `plan_doctoring` already tends a bleeding, downed patient where they lie (stabilise: one tend visit that stops bleeding); a second job then carries.
* `JobKey::Rescue { patient: u32 }` (jobs.rs, new), `Work::Haul` for a hauler or any colonist with Doctor priority; priority order: **doctor stabilise -> rescue carry**; both are claimed through `claims.rs` so two colonists do not take the same patient. If no doctor exists the nearest free colonist carries without tending.
* Carry: the existing downed-survivor carry code (`events.rs:500` `rescue_scan`, generalised into `Camp::carry_downed(i, patient, dest)`) with `Action::Carry { patient, to }`; destination = a free hospital bed (`hospital_beds()`, RC4 room-based) else the patient's own bed (`plan_sickbed`) else the nearest bed; the patient is laid on the bed (`World::lay_in_bed(id, pos)`, existing sleep teleport) and enters the sick-bed flow (RC4: tended, rest `Hospital`). Carry speed 0.8 x the carrier's move speed (speccer choice).
* There is no rescue timer: a downed colonist left alone bleeds through the body (blood death) unless tended; tending stops it.
* Prisoners (`Colonist.prisoner`) downed are carried to a prison bed by the warden flow (existing); wardens use `Rescue` with the cell as destination (speccer choice).
* Hostile or player attacks on a downed colonist keep working (vanilla targeting); the downed roll (theme B) is where they can die.

### 4. Visuals and UI
* **Lies on the ground:** `Look.pose` (AP/recreation `Pose::Lie = 3`) is set to Lie for a downed colonist (server `looks()` hunk owned here: `if downed { pose = 3 }`; the recreation pose is overridden by downed). Eyes closed / "downed" face reuses MB2's `brk` break visual: none (no new mental-break visual).
* **GORE patch (`GORE-setting.md`; gameplay identical in both modes):** the lying pose, name tag, Jade and sheet lines are the same in both modes. Only the pictures differ, chosen on the client:
  * **Gore ON (default):** a downed colonist with `Look.blood >= 1` (blood < 0.8 of full) drips (`gore::bleed_fx`: 1 drop per bleeding wound every 20 ticks, max 4) and leaves `foundry_settlements:blood` decals (RM3-wiring, server-placed, 1 per cell, trail while carried: the carrier's path cells under a *bleeding* patient, max 1 per 3 blocks); wound decals and the blood stain on the lying model (`Look.wounds`/`Look.blood`); each new hit while downed plays the blood burst.
  * **Gore OFF:** same pose, no drips, no particles, no wound decals; the blood decals show as grey-brown dirt smudges; the colonist lies plainly. A short "bandaged" look is not added (`Look.blood` is ignored).
  * Test `downed_visual_parts_per_mode` (VM): same downed body with blood 0.5 and 2 wounds -> ON `[stain_1, wound_*, drips 2]`, OFF `[]` plus pose Lie in both; `downed_gameplay_same_in_both_modes` (rescue, tend, death roll results equal; the mode is not an input of any `Camp` method). PC: downed shot in both modes (extends the step below).
* **Jade:** entity provider line `Downed (consciousness 22%)` (red) and, once on a bed, `Resting in a hospital bed`; `src/engine/jade.rs`.
* **Tooltip/name:** the colonist's name tag suffix `" (downed)"`, and the hover tooltip line; roster row status `Downed` replaces the doing line.
* **Citizen screen:** sheet line `Downed: consciousness N% (blood N%)` or `Downed: cannot walk`; implemented in `body_sheet.rs` (below).
* **Chat/log:** one colony message when a colonist goes down ("<name> is down") and "<name> was carried to a bed".

### 5. Sheet lines (collision rule)
To stop three specs editing the same `colonist_page` vector: BP1-wiring creates `src/core/body_sheet.rs` with `pub fn lines(camp, c) -> Vec<Line>` (called from one hunk in screens.rs `colonist_page`) and the pain/consciousness lines; each later spec adds its **own function** in that file and one call line inside `lines()`: RC4 `wound_lines`, C-downed `downed_lines`, BP1-infection `infection_lines`. screens.rs `colonist_page` is edited once (BP1-wiring).

## Data model

* `downed::{Downed, Why, MIN_MOVING = 0.15, LEAVE_MARGIN}`; `Camp.rt.downed`; `JobKey::Rescue`, `Detail::Rescue`, `Action::Carry`; `World::protect_from_death`, `World::lay_in_bed`, `World::set_pose` (defaults provided).
* `Look.pose` already exists (no new Wire field).

## Owned files (exclusive)

* `src/core/downed.rs` (new), `src/core/tests/downed_tests.rs` (new, `#[path]` inside downed.rs)
* `src/core/jobs.rs`: only the `Rescue` / `Carry` variants; `src/core/work.rs`: new `plan_rescue` only
* `src/core/camp.rs`, **only**: `update_downed` (new, called after hits/social/tick), `kill_colonist`, `carry_downed`, `Action::Carry` in `do_action`
* `src/core/events.rs`: `rescue_scan` carry code factored out into `Camp::carry_downed` (the survivor path calls it; behaviour unchanged)
* `src/core/body_sheet.rs`: `downed_lines` and its call line only (file owned by BP1-wiring)
* `src/engine/world.rs`: three methods; `src/engine/jade.rs`: downed line; `src/engine/citizens.rs`: **only** the pose override line in `looks()` (a one-line hunk; after APV and with BN2's owned hunks kept separate)

## UI

As section 4. Lang keys from `line!` defaults; German via generator ("niedergestreckt").

## Assets

None (the lying pose exists).

## Unit tests (`downed_tests.rs`, VM, `FakeWorld`)

1. `downed_by_consciousness`: a body at consciousness 0.29 is downed, 0.31 not; hysteresis (0.34 still downed, 0.36 up).
2. `downed_by_no_legs`: both legs missing -> `Why::Legs`; one leg missing, not downed.
3. `downed_by_blood_loss`: blood 0.15 -> downed and `Why::BloodLoss`, blood 0.0 -> dies (`Death::Blood`).
4. `no_death_at_zero_hp`: a hit that takes the vanilla entity to 0 does not call `kill`; `set_health` floor respected; fallback band `[0.5,1.0]`.
5. `vital_part_destroyed_kills`; `heart_missing_kills` (the colony sim causes).
6. `downed_roll_stub_never_kills_until_b`; `downed_roll_hook_called_when_hit_while_downed` (a test double).
7. `rescue_doctor_first_then_carry`: two colonists (a doctor, a hauler), downed patient bleeding -> doctor tends (bleeding stops), hauler carries; claims prevent a double carry.
8. `carry_targets_hospital_bed_then_own_bed`.
9. `pose_lie_when_downed_and_clear_after`; `job_dropped_when_downed`; `prisoner_goes_to_cell_by_warden`.
10. `jade_and_sheet_lines_present` (core `downed_lines` contents).

## PC test step

Spawn a colonist, `/foundry body hit <name> sword 40` x until downed (or put it at low blood); confirm it lies on the ground and the name tag/Jade/screen say Downed; watch the doctor stabilise it and another colonist carry it to the hospital bed; screenshot lying, the Jade line, the screen, and the bed.

## Dependencies

BP1-wiring (body in camp, health mirroring, `body_sheet.rs`), RC4-medical (hospital room, tend where bleeding), `events.rs` carry code (exists), theme B `B-downed.md` (roll and kidnapping), claims.rs (exists).

## FEATURES rows (proposals, numbers continue after 83; the integrator renumbers)

| # | Area | Feature | Status | Evidence |
|---|---|---|---|---|
| 84 | Body | Body wired into the camp: damage by type, health = body fraction, capacities drive work and walk speed (BP1-wiring) | Todo | |
| 85 | Body | Wound infection, the colony sim numbers (BP1-infection) | Todo | |
| 86 | Body | Per-injury doctoring, hospital room, medicine policy (RC4-medical) | Todo | |
| 87 | Body | Operations bills, harvest, transplant items with hp/age (BP2-operations) | Todo | |
| 88 | Body | Fabrication bench, Prosthetics/Bionics/Advanced/Relic research, crafting job (BN1-bench-research) | Todo | |
| 89 | Body | Relic arm, leg, eye: exotic, not craftable (BN1-relic) | Todo | |
| 90 | Body | Colonists go downed instead of dying; death only by blood, vital part, or the downed roll; rescue to a bed (C-downed-colonists) | Todo | |
| 91 | Body | Downed shown: lying pose, Jade, tooltip, citizen screen | Todo | |
| 92 | Body | Armour and clothing react to missing parts and prosthetics; no boots without legs; no armour credit for missing parts (BN2-model) | Todo | |
| 93 | Body | MineColonies-style illness with cure items (ILL-illness-stub), later | Todo | |
