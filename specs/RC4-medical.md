# RC4-medical: hospital room, per-injury doctoring, medicine policy

Rows: FEATURES RC4 (hospitals), feeds 62-63. Research: `specs/research/C-body.md` sections 2 and 3 (RC4). Written 2026-12-06 against main 4f366eb.
Status: hospital beds come from the Doctor workplace plot (`Camp::hospital_beds`, camp.rs:2590), the doctor gives one flat medicine heal (`Detail::Treat{heal}`), no per-injury tending. Depends on BP1-wiring (Body in Colonist); merge after it.

## Lead decisions applied

* **lead decision 2026-12-06 (alignment):** tend quality, medicine potency, hospital bed bonus use the colony sim numbers (BP1-wiring table rows d-f).

## Behaviour

### 1. Hospital = a room (speccer choice D3)
`Camp::hospital_beds` returns the beds of every `rooms` room with `Role::Hospital` (rooms.rs:316: has a bed, no cots, hospital building flag), not the whole building plot. A bed counts as a hospital bed only inside such a room; no new bed block (speccer choice: the colony sim's hospital bed is a bed type, Foundry's distinguishing is the room; a dedicated block is deferred, listed in FEATURES as a follow-up).
Room stats feed the tend and surgery: `Setting { light, cleanliness }` read from the room at the bed (rooms.rs already has cleanliness and light per room; if unavailable defaults light 1.0, cleanliness 0.0).
Hospital bed bonuses: tend quality +0.1; rest `Rest::Hospital` (+14 HP/day); surgery bed factor 1.15 (BP2).

### 2. Doctor tends per injury
* `Detail::Treat { medicine: String }` (the `heal` field is removed), `Action::Treat { patient, item, quality }` (jobs.rs:140, 190); `JobKey::Treat { patient }` unchanged.
* Stages: fetch medicine (existing `self.fetch`, work.rs:501), walk to the patient's bed, `Stage::timed(at, Action::Treat, 30)` **per wound** in `needing_tend()` order (worst bleeder first; 30 ticks each, speccer choice, ~1.5 s), consuming 1 medicine item per visit (not per wound; the colony sim uses one medicine per tend action on a patient, the visit tends all wounds, as `Body::tend_all` already does).
* `Camp::do_action(Treat)`: `body.tend_all(&mut c.body_rng, doctor_skill, Medicine::of_item(item), TendCtx { bed_bonus, self_tend })`; `doctor_skill = colonists[d].skill(Work::Doctor)`; `self_tend` when doctor == patient (x0.7). Records `EventKind::Treated` (existing, camp.rs ~1956).
* Needing-tend test: `plan_doctoring` (work.rs:335) picks patients with `!body.needing_tend().is_empty()` (untended wounds; infections added by BP1-infection) instead of `health < INJURED = 0.7`. A patient is tended **where they lie** if bleeding and downed; otherwise the sick-bed flow brings them to a hospital bed first (existing `plan_sickbed`), the doctor works the bed patients (existing rule kept).
* Research "Medicine" (camp.rs:1950 x1.5 heal) becomes **+0.1 tend quality** (speccer choice: keeps the topic useful, additive like the hospital bed; the x1.5 no longer has meaning with per-injury tending). Topic text in `TOPICS` ("doctors heal half as much again") changes to "doctors tend 10 points better" (camp.rs TOPICS row; BN1-bench-research appends rows elsewhere in the same const: see its spec).

### 3. Medicine policy (speccer choice, the colony sim's policy unverified)
Default "best that is not wasteful", `fn choose_medicine(body, stock) -> Option<Medicine>`:
* life-threatening (consciousness < 0.5 or `blood < 0.4` or any infection severity > 0.5): best available (advanced medicine allowed);
* any bleeding or infection or untended total wound hp >= 5: medicine, else herbal;
* otherwise (minor): herbal or none (no item consumed, `Medicine::None`).
`MEDICINES` list (work.rs:19) stays and is mapped by `Medicine::of_item`. A missing-medicine status uses the existing `Reason::WaitingFor`.

### 4. Misc
* Doctors may tend the player (MineColonies `CURE_PLAYER`) - **not** included (non-goal; MineColonies mechanics only where the colony sim has none, and the player has vanilla healing).
* Debug command `/foundry body hit <name> <damage type> <amount>` and `/foundry body list <name>` (injuries, parts), engine/commands.rs.

## Data model

`Detail::Treat { medicine: String }`, `Action::Treat { patient: u32, item: String, quality: f32 }` (the quality filled at do-time). `body::TendCtx { bed_bonus: f32, self_tend: bool }` is defined in body.rs by BP1-wiring (declared there so RC4 only calls it; BP1-wiring's alignment row e lists the signature `tend(rng, part, injury, skill, medicine, ctx)`).

## Owned files (exclusive)

* `src/core/jobs.rs`: only the `Treat` variants of `Detail` and `Action`
* `src/core/work.rs`: `plan_doctoring`, the `Detail::Treat` expansion (line ~499), `MEDICINES` list, new `choose_medicine`
* `src/core/camp.rs`, **only**: `hospital_beds`, `has_doctor`, `plan_sickbed`, `Action::Treat` in `do_action` (~1944), the Medicine research bonus line (~1950); BP1-wiring owns the other camp.rs items
* `src/engine/commands.rs` (the two `/foundry body` subcommands)
* `src/core/tests/medical_tests.rs` (new, declared inside work.rs via `#[path]`)
* `src/core/rooms.rs`: **read only** (no edits)

## UI

* Colonist page: `body_sheet::wound_lines` (RC4's own fn in BP1-wiring's file) adds "Untended wounds: N" and "Medicine: <policy result>"; Jade line on a patient bed ("Patient: <name>, N wounds").
* Status line for the doctor: "Tending <name> (3/5)".

## Assets

None.

## Unit tests (`medical_tests.rs`)

1. `doctor_tends_all_wounds_one_medicine`: 3 wounds, one item consumed, all `tended`.
2. `plan_doctoring_skips_tended`; `plan_doctoring_targets_untended_below_full_health`.
3. `hospital_beds_only_in_hospital_room` (room with cot -> none; bed + hospital flag -> counted).
4. `choose_medicine_table`: minor -> none/herbal; bleeding -> medicine; blood 0.3 -> glitter.
5. `self_tend_is_0_7` (exact factor on a seeded roll) and `hospital_bed_adds_0_1`.
6. `medicine_research_adds_0_1`.

## PC test step

Build a hospital room (bed + lamp, no cots), injure a colonist (`/foundry body hit`), watch the doctor fetch medicine, tend wound by wound; screenshot the doctor at the bed and the colonist page "Untended wounds: 0".

## Dependencies

BP1-wiring (Body, `tend` signature, `Rest`); rooms.rs (RM1, exists); `Medicine` research (exists).
