# Research C: body parts, injuries, medicine, surgery, bionics

Scope: FEATURES rows 62-65 (BP1, BP2, BN1, BN2) and RC4 hospitals. Docs only, written 2026-12-06 against main d376ca06.
Sources: Foundry code (paths below), MineColonies source `<minecolonies-src>\src\main\java\com\minecolonies\...` (GPL-3.0, abbreviated `MC:`), colony-sim wiki pages (numbers only, fetched 2026-12-06, several pages are flagged "stub / needs fact-check" by the wiki; those are marked **unverified**).

## 0. Summary of the state

`src/core/body.rs` (1179 lines) and `src/core/bionics.rs` (75) are a complete pure-Rust model with unit tests (`body_tests.rs`), and **nothing outside `core` calls them**. Confirmed by grep: `body::` / `bionics::` appear only in `body.rs`, `body_tests.rs`, `bionics.rs`. The camp still runs on the game entity's single health value:

- `Camp::social` (`src/core/camp.rs:2156`) sets `c.health = w.health(c.id)` and the mood reads `h / m`.
- `World::health` / `World::treat` (`src/core/mod.rs:647/652`, engine `src/engine/world.rs:654/660`) wrap vanilla `living.health` / `living.heal`.
- `Work::plan_doctoring` (`src/core/work.rs:335`) makes a `JobKey::Treat` job for anyone under `INJURED = 0.7` (work.rs:13), `Detail::Treat` (work.rs:499) gives one medicine item for a flat heal (`MEDICINES`, work.rs:19; x1.5 with the Medicine research, camp.rs:1950).
- RC4 hospital: `Camp::hospital_beds` (camp.rs:2571), `has_doctor` (2583), `plan_sickbed` (2587), `Colonist.sick/sickbed` (camp.rs:307-310, `serde(skip)`).
- Items exist as assets (`assets/foundry_settlements/items/part_heart.json`, `peg_leg.json`, models, lang en/de, creative tab). Item icons are NOT final (see section 7).
- No `Body` field on `Colonist`, no infection anywhere (`grep infect|disease` finds only the `sick` flag), no fabrication-bench block (`bionics::BENCH` is just a string), no research topic for Prosthetics/Bionics/Advanced (`camp.rs:447 TOPICS` has 8 topics, none of them), `Look` (citizens.rs:28) has no body/limb field.

## 1. Numbers: the colony sim vs Foundry (differences to settle)

| Topic | the colony sim (page) | Foundry now | Note |
|---|---|---|---|
| Part HP | Body parts: torso 40, head 25, brain 10, eye 10, ear 12, jaw 20, spine 25, stomach 20, heart 15, lung 15, kidney 15, liver 20, arm 30, hand 20, finger 8, leg 30, foot 25, toe 8; neck 25, shoulder 30, bones 20-25 | `Kind::base_hp` body.rs:79: spine 20, stomach 25, liver 50, rest equal | Liver 50, stomach 25, spine 20 differ. Owner decision: keep (tuned) or match wiki. No neck, shoulder, bones, nose, tongue (deliberate simplification, 18 kinds). |
| Lost part effect | Eye -25% sight each, both = blind; lung/kidney -50% each; leg/arm -50% each; spine = moving 0; heart/liver/neck/head/brain/torso lethal | `Body::capacities` body.rs:646, `death` body.rs:686 (head/brain/torso/blood/heart/breathing/filtration) | Liver lethal in RW; Foundry kills via `filtration = liver * kidney`. Equivalent. |
| Healing | base 8 HP/day; + 4 resting on ground, +8 in bed, +14 hospital bed; tended +4 at quality 0 up to +12 at 100% (+0.08 per quality point). Page's own examples: 16 untended in bed, 23.2 tended 40% in bed, 34 tended 100% in hospital bed | `Body::tick` body.rs:768: `6.0 * rest * (0.6 if untended else 1+q)` HP/day, `rest` 2.0 in hospital | Different shape. Foundry hospital = x2, RW hospital = +14 of ~34. Decide whether to switch `tick` to RW's additive table (spec below). |
| Tend quality | skill-based (20% at lvl 0, 110% at lvl 10, 155% at 20) x medicine potency (none .3, herbal .6, medicine 1.0, advanced medicine 1.6); +0.1 hospital bed, +0.07 vitals monitor; self-tend x0.7; random x0.75-1.25; clamp to medicine max (none/herbal 70%, medicine 100%, glitter 130%). Tending stops bleeding at once regardless of quality | `Body::tend` body.rs:745: `(0.3 + 0.07*skill) * factor(.6/.8/1/1.3) * (0.8..1.2)` clamp .05..1.5 | Near enough; missing: bed bonus, self-tend x0.7, per-medicine cap. |
| Bleeding | damage x body-size factor; heart x5, neck x4; lost part = 2x max HP; tending stops it | `Damage::bleed_rate` body.rs:199, `bleed_rate()` | Foundry has no heart/neck multiplier. Minor. |
| Pain | damage x 1.25 (most); shock at 80% | `Body::pain` body.rs:620 | Check constants vs wiki when wiring. |
| Scar | chance = 2% x clamp((HP lost - 4)/10, 0, 1); 0 under 5 HP; cap 2% at 14 HP; brain damage always scars; artificial parts never scar | body.rs:`tick`: original >= 30% max HP and chance 0.3 -> scar 0.05, natural only | Foundry scars are far more frequent (30% of big wounds vs max 2%). Owner decision (gameplay: RW scars are rare). |
| Surgery success | skill 10%/60%/90% at lvl 0/5/10 (100% at 15) x manipulation x sight (<=1) x bed (bed 1.0, hospital 1.15, x quality) x cleanliness (0.6 at -5 .. ~1.018 sterile; outdoors 0.6 and extra x0.85) x light (down to 0.75 dark) x medicine potency (none .3 / herbal .6 / medicine 1 / glitter 1.6) x operation multiplier; cap 98%; min 2% failure | `surgery::success_chance` body.rs:1020: `(0.35 + 0.065*skill) * bed(1/.9/.75/.6) * (0.7+0.3*light) * medicine(.7/.85/1/1.15) * op` | Foundry is gentler (floor 35% at skill 0 vs 10%; medicine .7 vs .3). RW: remove 1.2, install 1.0, harvest 1.2 (all "multiplier" values on the Surgery page; the wiki states "install 100, remove 120, harvest 120"). Foundry remove 1.0/0.9. No cleanliness input yet (rooms.rs gives cleanliness). Decision: match RW or keep gentler. |
| Failure | minor / catastrophic / ridiculous; chance of instant death on failure (probabilities not on page) | `botch` body.rs:1025: 30% max HP cut + 10% chance of 25 damage | OK as an approximation. |
| Infection | per wound: bite/burn 30%, frostbite 25%, shredding 20%, other bleeding 15%, missing/blunt 0%; x(0.85 at tend quality 0 down to 0.05 at 100%) if tended; cleanliness: normal floor 50%, sterile 32%, outdoors 100%; timer 15 000-45 000 ticks after eligibility; severity +0.84/day untreated (+0.035/h), treatment slows by up to 0.53 (net +0.31 at 100%); immunity gain +0.6441/day while sick; immune -0.7/day; fatal at severity 1.0; treat about every 12 h; amputation cures (unlikely above 97%) | **not implemented** | See gap IN1. |
| Artificial parts | peg leg 60%, wooden hand 60%, prosthetic arm 50%, prosthetic leg 85%, bionic arm/leg/eye/ear/heart/stomach 125%, cochlear 65%, bionic spine 100%. Install needs Medicine skill 3 (wooden) to 5 (implants); research only needed to craft; bionics "plasteel + advanced components", prosthetics steel + components, improvised wood | `bionics::DEFS` bionics.rs:36-52: peg leg .6, wooden hand .5 (RW .6), simple arm .8 (RW .5), simple leg .8 (RW .85), cochlear .9 (RW .65), bionic spine 1.25 (RW 1.0), bionic eye/ear/heart/stomach/arm/leg 1.25, advanced 1.5 (relic-like, RW cannot craft) | Several efficiencies differ; materials are mapped to vanilla items (iron, gold, redstone, diamond, netherite) which is fine. Owner decision: match RW values or keep. Crafting bench/skill/work numbers per item are NOT on the fetched wiki pages (**unverified**; Foundry's own numbers stand). |
| Organ harvest mood | someone's organ harvested: -5 to every same-faction pawn, 7.5 days, up to 5 stacks, stack multiplier 0.75; the victim ("my organ harvested"): -30 per organ, 75% stacking, up to 5 times; observes corpse -4 (0.5 d, 3 stacks); rotting corpse -6; Psychopath and Bloodlust: no issue, Bloodlust doctor +4; Cannibal dislikes it; Ideology "organ use acceptable" cancels (not relevant, no Ideology) | `surgery::mood_cost` body.rs:962: prisoner patient -15, colonists -4 for 14 days; DeadColonist colonists -3 for 7 days; colonist/stranger corpse 0 | Differs. Needs the trait hooks (psychopath/bloodlust/cannibal exist in `traits.rs`? check theme B). Owner decision. |
| Hospital room | role score 0 if it holds a prisoner bed or no medical bed, else 100 000; hospital uses impressiveness + cleanliness stats; hospital bed = 1.15 surgery factor; cleanliness bands: <-1.1 very dirty, -1.1..-0.4 dirty, -0.4..-0.05 slightly dirty, -0.05..0.4 clean, >=0.4 sterile; sterile tile +0.6 | `rooms.rs` (RM1) already scores Role::Hospital from the wiki; `Camp::hospital_beds` still uses the building plot, not the room | See RC4 below. |

(Hospital-bed tend bonus +0.1 and vitals monitor +0.07 come from the Surgery page's tend-quality section. Hospital bed healing +14 and the heal table from the Injury page. Not on the pages fetched: vitals monitor block stats, medical-care policy; mark **unverified**.)

## 2. MineColonies equivalent (what to copy for the Foundry flow)

- **Hospital** (`core/colony/buildings/workerbuildings/BuildingHospital.java`): registers every bed in the building (`bedMap`, lines ~55, 151-173; foot-half resolves to head pos), `patients` map of `Patient` files with state NEW / REQUESTED / TREATED (`core/entity/ai/workers/util/Patient`), `registerPatient(bedPos, citizenId)`.
- **Healer** (`core/entity/ai/workers/service/EntityAIWorkHealer.java`): states DECIDE, REQUEST_CURE, CURE, FREE_CURE, CURE_PLAYER, WANDER (lines 77-84). DECIDE (line ~96) creates patient files for sick citizens inside the building, then per patient: NEW -> asks for cure items (`REQUEST_COUNT = 16`), REQUESTED -> cures if items present, TREATED -> check. Cure takes `MAX_PROGRESS_TICKS = 30`; XP `BASE_XP_GAIN = 2`; also heals players near the hospital (`getHealth() < max - 10 - 2*level`) and wanders to remote patients under 10 health within `level*40` blocks.
- **Illness** (`core/entity/citizen/citizenhandlers/CitizenDiseaseHandler.java`): `SEEK_DOCTOR_HEALTH = 6.0` (of 20), `DISEASE_FACTOR = 100000/3` x config modifier (one in 5 x 10 000 per 60-tick check), no disease while citizen count <= initial count or if healer; `IMMUNITY_TIME = 20*60*90` ticks (90 min) after cure, x10 with vaccines research, half when not cured in bed; contagious on collision (1%; masks research halves it; vaccines double cooldown); diseases are data (`data/minecolonies/colony/diseases/*.json`: influenza rarity 100 cure carrot+potato, measles, smallpox rarity 1 cure honey bottle + golden apple).
- **Sick behaviour** (`core/entity/ai/minimal/EntityAISickTask.java`): go to the best hospital, `REQUIRED_TIME_TO_CURE = 60`, 20 bed attempts, minimum distance 10 to hospital; `sleepsAtHospital` flag.
- There is **no surgery, body-part or prosthetic** feature in MineColonies. BP/BN is purely the colony sim-derived; MineColonies only supplies the hospital building, healer job/model (`core/client/model/MaleHealerModel.java`, `FemaleHealerModel.java`) and the sickness loop.

Foundry already copies the hospital-bed + doctor-treats-patients-in-bed idea (RC4). It does NOT copy the cure-item request flow, immunity after cure, contagion or the research gates MC has (masks, vaccines: `DefaultResearchProvider.java`).

## 3. Gaps, with hook points

### BP1: wire the Body into the colony

What exists: `Body::new/damage/hurt/capacities/work_speed_for/move_speed_factor/health_fraction/needing_tend/tend/tend_all/tick/death` (body.rs), documented intended wiring in the module header (body.rs:9-16).

Missing and hooks:
1. **Storage.** Add `pub body: body::Body` and `pub body_rng: Rng` to `Colonist` (camp.rs ~295-325), `#[serde(default)]` so old saves load (Body::default is a healthy body). Prisoners are Colonists with `prisoner: Some(..)` (camp.rs:318) so they carry a body too (needed for harvest).
2. **Damage in.** The game's entity health still decides death and the hurt flash. Two options (owner decision D1): (a) mirror: each `social` pass (camp.rs:2144, every `SOCIAL_EVERY = 200` ticks) read the entity's health drop since last pass and call `Body::damage(rng, amount, kind)` for that delta; kind from the last damage source (engine `World::strike` world.rs:1062 and the vanilla hurt event); the entity health is then re-set from `Body::health_fraction()` so one value stays. (b) hook the colonist's `hurt` event in the engine and apply per-hit. (b) is exact but needs a hook; ask the Sunrise API owner (see MISSING-APIS.md). Recommend (a) first.
3. **Health out.** `Camp::social` line 2156: replace `c.health = w.health(c.id)` by `c.health = Some((body.health_fraction() * max, max))` or keep `(h, m)` and add a `body` fraction; `people::mood(.., frac, ..)` (camp.rs:2158-2169) then reads the body. Also `work.rs plan_doctoring` line 343 `w.health(c.id)` must read the body fraction (so `INJURED = 0.7` is `health_fraction() < 0.7`; the doc comment in body.rs:718 says exactly that).
4. **Time.** `Body::tick(rng, hours, rest)`: call from `Camp::tick` once per game hour (24000 ticks/day, so 1000 ticks/hour; see `HUNGER_PER_TICK` camp.rs:63). `rest` = 1.0 normal, bed from the sleeping task, hospital bed 2.0 (or the RW additive table).
5. **Capacities in.** In `Camp::dispatch` / `step` (camp.rs:1161 loop, `step` uses `dt`), multiply work progress by `body.work_speed_for(class)` (class by job: Doctor/Smith/Cook = `Careful`, hauler = `Hauling`, rest `General`; the enum is in body.rs:326). A person at `is_downed()` (consciousness < 30%) does no job and is carried to a bed (events.rs downed-survivor code already carries downed survivors: `events.rs:500`, reuse it for downed colonists). Engine side: walking speed by `move_speed_factor()` (engine `world.rs` navigation; needs an attribute or movement-speed hook).
6. **Death.** `Body::death()` -> kill the entity (engine kill hook) and record the cause for the death message ("died of heart failure").
7. **Rot interface to theme E.** Only `Storage` (Open 1.0, Container 0.5, Cold 0.0) exists (body.rs:799). Theme E (TS1 temperature) should provide `fn storage_for(pos) -> Storage`: Cold when the container's room/air temperature is below freezing (also a frozen-corpse case). Part items and corpses tick with `PartItem::tick_days(days, storage)`; the camp must keep a list of part items in stockpiles (stack NBT `age_days`) or store a creation tick on the stack; the item stack in the Sunrise API needs a custom data component (check) or store ids in the camp's own table.

### BP1/IN1: infections (new)

Not present anywhere. Needed pieces (the colony sim numbers above):
- `Injury` gets `infection: Option<f32>` (severity 0-1) and `infect_at: Option<tick>`; in `Body::hurt` roll the base chance per `Damage` (cut/stab/bullet "other bleeding" 15%, burn 30%, blunt 0) x tended-quality factor (0.85 -> 0.05) x room cleanliness (50% normal, 32% sterile, 100% outdoors) with a delay 15 000-45 000 ticks.
- `Body::tick`: severity +0.035/h untreated minus up to 0.53/day with tending quality, immunity +0.6441/day while sick; infection death at 1.0 (new `Death::Infection`).
- Tending resets the "tended" timer: RW needs a tend about every 12 hours for an infection (so `tended` must become a timestamp, not a permanent Option).
- Surgery option: amputate (remove) an infected extremity cures it (success unlikely above 97% severity).
- MineColonies-style contagion and "disease" are a separate system (MC `CitizenDiseaseHandler`, colony-wide illness with cure items) and is NOT the same thing; owner decision D2: do we ship the colony sim wound infection only (recommended; ties to temperature, cleanliness) or also an MC-style illness with cure items (carrot/potato for influenza, etc.).
- Hooks: `Colonist.sick` (camp.rs:307) = `body.needs_bed()` (health < 0.7 or open infection); `plan_sickbed` camp.rs:2587 unchanged.

### RC4: hospitals (finish)

Done: hospital beds from the Doctor workplace plot, sick colonists go to a free hospital bed, doctors treat only bed patients, x2 rest heal.
Missing:
1. `Camp::hospital_beds` should use the RM1 room (`rooms.rs` Role::Hospital: valid when it has a medical bed and no prisoner bed) rather than the whole building plot, and the hospital bed block should be a distinct block/tag (`foundry_settlements:hospital_bed`? currently any bed inside the plot counts). Owner decision D3.
2. Room cleanliness and light at the bed feed `surgery::Setting` (light, bed) and tend quality.
3. Doctors tend **per injury** with `Body::needing_tend` instead of one flat medicine heal: change `Detail::Treat { medicine, heal }` (jobs.rs:140) to `Detail::Treat { medicine }` and `Action::Treat { patient, item, quality }` (jobs.rs:189). In `Camp::do_action` (camp.rs:1944) call `body.tend_all(rng, skill, Medicine::of_item(item))` where `skill = colonists[i].skill(Work::Doctor)`; consume one medicine item per tend session; keep the MEDICINES list (work.rs:19) mapped through `Medicine::of_item`; keep the `Medicine` research x1.5 (camp.rs:1950) as a +0.3 quality bonus or drop it (decision).
4. Medical care policy (which medicine for whom): the colony sim has it; Foundry should default "best that is not wasteful" (advanced medicine only for lethal/bleeding, none for minor); optional; **unverified** (not fetched).
5. MineColonies adds: a doctor treats the player (`CURE_PLAYER`, range `level*40`); optional extra (`plan_doctoring` skips players now); and a status message ("no medicine") where MC creates a stack request (`createRequestAsync`, EntityAIWorkHealer.requestCure). Foundry already shows `Reason::WaitingFor`.
6. PC verification pending (FEATURES RC4 "PC check pending").

### BP2: surgery flow and UI

Core: `surgery::remove`, `surgery::install`, `success_chance`, `mood_cost`, 14 natural part items, rot.
Missing: everything that makes a colonist actually do it.
- **Who orders it.** Proposal (owner decision D4): the player orders operations on a patient from the colonist's info screen (`src/core/screens.rs`, screen model; add a "Health" tab listing parts, injuries, missing parts, installed items, with buttons "Remove ...", "Install ...") or via `/foundry surgery <name> <part> remove|install [item]`. An order becomes a `JobKey::Operate { patient, part, op }` (new variant next to `JobKey::Treat`, jobs.rs:45) that only a doctor with `Work::Doctor` skill >= 3 (RW: 3 for wooden parts to 5 for implants) may take, performed in a hospital bed by `Detail::Operate`/`Action::Operate`, with the required item fetched from the stockpile (reuse `self.fetch` as in work.rs:501). The patient must be lying in a hospital bed first (the sick-bed flow), the doctor does it while the patient sleeps/lies, light from `rooms`.
- **Consent.** Colonists consent (current rules: lethal removals refused, `Refusal::Lethal`); prisoners may die; the colony-sim wiki says nothing about consent beyond faction anger for guests/prisoners; Foundry's consent rule is its own: a colonist with mood < X or the "Bloodlust/psychopath" trait... (owner decision D5; defaults: colonist must be willing = no break, and it is never auto-ordered).
- **Bills / repeat orders.** the colony sim uses "bills" at workstations; for the hospital: a bill list on the hospital's doctor hut (owner picks D4). Minimal: queue stored in `Colonist.ops: Vec<PendingOp>`.
- **Prisoner organ harvest.** `Patient::Prisoner` path exists; mood hit now -15 patient (a prisoner's mood feeds RC1 break timer) and -4 for colonists for 14 days. Needs a colonist-wide `memory.record(EventKind::OrganHarvest)` (camp.rs memory, `EventKind::Treated` exists as the pattern at camp.rs:1956) and trait gating. Concrete RW numbers: -5 to all colonists, 7.5 days, up to 5 stacks at 0.75 multiplier; the victim -30 per organ; Psychopath/Bloodlust ignore it; Bloodlust doctor +4. The prisoner is hostile faction: RW says harmful ops on guests/prisoners anger the faction (our `Faction` anger from RC1).
- **Corpses.** `Patient::Corpse/DeadColonist`: dead colonist bodies must leave a "body" object (no entity left for the drop); needs an engine "corpse" item/container so a doctor can harvest from it within `ROT_DAYS = 4`. Decision D6.
- **Spoilage / storage.** Natural parts stored in a chest rot at half rate, cold none; hooks per BP1 point 7.
- **Items.** Part items are registered as items; each item stack must carry `hp` and `age_days`: see item component question above (Sunrise API check: `custom_data` component or separate stack ids `part_heart` plus an NBT-less "fresh/stale/rotten" tier by 3 item ids? A simpler fallback: 3 ids per part (fresh/stale/rotten) swapped by the camp when the stack ages in a known container; decision D7).

### BN1: fabrication bench, research, crafting

Core: `bionics::DEFS` (15 items with ingredients, `work_secs`, `skill`, `research`), `craftable`.
Missing:
1. **Block.** `foundry_settlements:fabrication_bench` (bionics.rs:25) does not exist as a block (no blockstate/loot/model). Needs: block + item + model + recipe + texture, placed in a Smith hut blueprint (building.rs list at line 65 `("blacksmith","smith")`) as a workstation; `Camp` registry (`rt.desks` pattern for research desks, camp.rs `plan_research` work.rs:359) to discover benches; a `JobKey::Craft` variant for bench recipes (existing `JobKey::Craft` work.rs:279 is the smith's table; add `Detail::Fabricate { def }`, stages fetch ingredients then `Stage::timed(at, Action::Fabricate, work_secs * 20)`), output through the normal "put item" path.
2. **Research gating.** Add topics to `TOPICS` (camp.rs:447): "Prosthetics" (`WOOD`), "Bionics", "Advanced Bionics" (names are the ids in `bionics.rs:31-33`; note `simple_prosthetic_*` and `cochlear_implant` currently use research `WOOD = "Prosthetics"`). Cost proposal (MC research tree / ours): Prosthetics 60, Bionics 120, Advanced 240 points (**unverified**: RW research costs were not on the fetched pages; owner decision D8). Gate `JobKey::Craft` like camp.rs:2359 (`JobKey::Craft => has("Metallurgy")`); `bionics::craftable(&|t| research.has(t), skill)` filters.
3. **Install by surgery** (BP2).
4. **Mood/identity.** RW: body purist/modder traits (counts of enhancements). Optional hook `traits.rs`; owner decision D9 (theme B).
5. **JEI/guide:** recipes (bench) must show in the guide page (`engine/guide_pages.rs`) and Jade; lang keys exist for 14 items check `lang/en_us.json`.

### BN2: visuals on the citizen model

Current: `Look` (citizens.rs:28) has no limb data; `apply_rules` (citizens.rs:133) toggles named parts from `citizen_models.json` rules; `layer` (citizens.rs:202) builds head/hat/body/right_arm/left_arm/right_leg/left_leg first, the job parts hang off them.
Plan:
- Add `Look.body: u32` bitmask (wire field, `#[derive(Wire)]`): per limb a 2-bit state: 0 natural, 1 missing, 2 wooden/prosthetic, 3 bionic (and a bit for bionic eye, eye missing/patch, ear). 2 bits x (arm L/R, hand L/R, leg L/R, foot L/R) + eyes/ears.
- Build in `look` assembly (citizens.rs:829): a function `body_bits(c: &Colonist) -> u32` reads `c.body.parts[i].state` (`State::Missing`/`Fitted{item,..}` body.rs:178) by side.
- Client apply after `apply_rules` (citizens.rs:133): missing arm/leg -> hide `right_arm`/`left_arm`/`right_leg`/`left_leg` child part (set `visible = false` and all its children, including worn armour for that slot if the armour renderer reads the same parts: `armour_model` citizens.rs:237; must hide the armour piece covering a missing limb too); missing hand -> shorten (hide lower 4 px: a separate "hand" cube would be needed, else leave visible); peg leg -> draw an extra thin box (2x8x2 plain wood texture) as an added child of the leg at the leg's lower half and hide the leg's own lower half; bionic limb -> same box in steel grey with a blue light pixel; eyes -> face overlay via the hat layer (same mechanism as `draw_red_eyes`, citizens.rs:540: hat layer drawn with a dedicated texture).
- Textures: a small atlas `entity/citizen/limbs.png` (wood, steel, blue light), made by the Higgsfield method (credited in NOTICE) and hand-fixed; do not copy the colony sim art (only the idea).
- Work-gear interplay: `meta`/working parts hang off the arm part (their `parent` chain, `ModelDef.parts[].parent`), so a missing arm must also hide the held item; MineColonies models parent the tool to the hand, so tests are needed.
- Risks: citizen models are 128x64 (`DATA` "texture":[128,64]) with a body-part-specific UV; added geometry needs its own `ModelPart` tree.

## 4. Art direction for icons (MINECOLONIES-PLAN.md BN2, user 2026-12-06, summarised for specs)

- No gore. Natural parts are NOT drawn as organs. Every part item is the **same closed, rounded, two-layer flat case** seen at a 3/4 angle with a dark outline.
- Muted colour coding by category: organs sand/tan, limbs warm brown, senses sage green-grey. At most a tiny clean symbol on the lid. No flesh, blood, anatomy.
- Simple wooden prosthetics (peg leg, wooden hand): a plain wooden rod.
- Bionics: the same case in grey/steel, optionally a small blue light.
- Production: Higgsfield GPT Image 2 sheets, cut to 16x16 and hand-fixed, prompts "16x16 pixel art, flat, no gore". Budget about 6 jobs (42 credits) total including clothing textures; ask the coordinator before more.
- Model visuals on the citizen (BN2): in the citizen model's own style; textures by the Higgsfield method (credited in NOTICE).
- Current icons: `assets/foundry_settlements/textures/item/` has no part_/bionic textures (grep on that folder found none); items reference models only. Icons are a todo.

## 5. Owner decisions to confirm

- D1 Damage path: mirror entity health into Body (A) or hook hurt per hit (B).
- D2 Illness: the colony sim wound infection only, or also MineColonies-style colony illness with cure items.
- D3 Hospital definition: room (RM1) vs building plot; dedicated hospital bed block.
- D4 Who orders operations: player on the health screen / command / doctor hut bill queue.
- D5 Consent rule for colonists and for letting the doctor harvest; mood hits (RW: -5 colony, 7.5 d; -30 victim; trait immunities) vs Foundry current (-15/-4/14 d).
- D6 Corpses as harvestable objects: engine support needed.
- D7 How part items carry hp and age (stack data vs 3 ids).
- D8 Research costs for Prosthetics/Bionics/Advanced (RW research numbers not verified).
- D9 Body purist/modder traits.
- D10 Number tuning: keep Foundry's gentler surgery/scar/efficiency values or switch to the colony sim's (tables in section 1).
- D11 Medical policy (default medicine usage) and vitals monitor block (not researched, **unverified**).

## 6. Suggested build order

1. BP1 storage + social/health wiring (items 1-4, 6) behind a config flag, unit test via `FakeWorld` (src/core/tests.rs:198).
2. RC4 per-injury treat (jobs.rs / work.rs / camp.rs:1944).
3. Capacities into dispatch and engine walk speed.
4. Infection (IN1) once cleanliness comes from rooms.
5. Surgery order + `Detail::Operate` + health screen.
6. Fabrication bench block + research + craft job.
7. BN2 model visuals + icons.
8. Theme E: `Storage` provider for rotting part items.
