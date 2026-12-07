# BN1-bench-research: fabrication bench, research gates, crafting job, efficiency alignment

Rows: FEATURES 64 (BN1). Research: `specs/research/C-body.md` section 3 (BN1) and section 1. Written 2026-12-06 against main 4f366eb. Merge after BP2-operations (installs) and before BN1-relic.

## Lead decisions applied (2026-12-06)

* **alignment:** efficiencies and costs follow the colony sim (table below); research topics Prosthetics / Bionics / Advanced / Relic go through the H2 research gate (`src/core/modules.rs` `TREE`).
* **fabrication bench = new block.** Relic is not craftable (BN1-relic).
* Icons: Higgsfield per the BN2 art direction (cases; bionics grey/steel; wooden rods for simple prosthetics); budget and pipeline belong to `specs/ART-part-icons.md` (budget and pipeline), **not duplicated here**.

## Behaviour

### 1. The block
`foundry_settlements:fabrication_bench` (id from `bionics::BENCH`): a 1x1x1 workstation block (model: iron table top, small vise and a bench lamp; 3 cuboids; shape full block height 0.9), item + creative tab entry, loot drop itself, **hand recipe** (shaped, speccer choice): iron_block x1 + iron_ingot x4 + redstone x2 + smithing_table x1. The bench itself is not research-gated (a player can always place it); crafting jobs are.
Discovered by the camp scan next to `desks` (camp.rs:518/1284): `rt.benches: Vec<Pos>` (serde skip), only inside the camp's zones.

### 2. Bench page and bills
Right-click the bench opens `Screen::Bench(pos)` (generic page): one row per recipe the colony may make (`bionics::craftable(research, best_smith_skill)`; recipes the colony can't make yet are shown greyed with the reason "Needs <topic>" / "Smith skill N"): icon, ingredients, work time. Left click = +1 queued, shift/right click = -1. Queue stored in `Camp.bench_bills: Vec<BenchBill { pos, item: String, left: u32 }>` (`#[serde(default)]`).

### 3. The job
`JobKey::Fabricate { bench: Pos }` (jobs.rs, `Work::Smith`). Planned by `Work::plan_fabricate` per bench with a bill, only for a Smith with `skill >= def.skill`. `Detail::Fabricate { item }`: stages fetch ingredients (existing `fetch`, multiple items), walk to the bench, `Stage::timed(bench, Action::Fabricate { item }, def.work_secs x 20 / smith_speed)` (speed = `body.work_speed_for(Careful)` x skill speed already in the camp), put result in the stockpile (existing put path). Output stack carries `foundry_settlements:part` component hp 1.0 (BP2). Gate: `JobKey::Fabricate => research.has(def.research)` in the research-gate match at camp.rs:2359 (same place as `JobKey::Craft => has("Metallurgy")`).
XP: the smith earns the existing craft XP; failure: none (the colony sim crafting quality does not exist here; bionic efficiency is fixed by tier).

### 4. Research
New topics appended to `TOPICS` (camp.rs:447; type changes `[...; 8]` -> `[...; 12]`) and nodes appended to `modules::TREE`:

| Topic | Points (Foundry scale) | the colony sim source | Requires | University | Unlocks |
|---|---|---|---|---|---|
| Prosthetics | 60 | 600 (Prosthetics, Research page) / 10 | Metallurgy | no | simple prosthetic arm, leg, cochlear implant recipes |
| Bionics | 200 | 2000 (Bionic replacements) / 10 | Prosthetics, Medicine | yes | bionic arm/leg/eye/ear/spine/heart/stomach recipes |
| Advanced Bionics | 320 | not in the colony sim; Foundry-original **speccer choice** (1.6 x Bionics) | Bionics, Township | yes | advanced bionic arm/leg/eye recipes |
| Relic | 400 | not craftable; **speccer choice**: studying the exotic parts | Advanced Bionics | yes | colonists may **install** relic parts (BN1-relic) |

Scale: the colony sim points / 10 matches how `TOPICS` already scales (Medicine 50 vs. RW Medicine ~500). `opens: &[]` (no huts). `peg_leg` and `wooden_hand` need **no research** (the colony sim: improvised wood; **change**: was "Prosthetics").

### 5. Efficiency alignment (the colony sim Artificial body parts page, every change)

| Item | Before | After | the colony sim |
|---|---|---|---|
| peg leg | 0.60 | 0.60 | 60% |
| wooden hand | 0.50 | 0.60 | 60% |
| simple prosthetic arm | 0.80 | 0.50 | 50% |
| simple prosthetic leg | 0.80 | 0.85 | 85% |
| cochlear implant | 0.90 | 0.65 | 65% |
| bionic arm / leg / eye / ear / heart / stomach | 1.25 | 1.25 | 125% |
| bionic spine | 1.25 | 1.00 | 100% |
| advanced bionic arm / leg / eye | 1.50 | 1.35 (BN1-relic) | no RW equivalent (Foundry tier) |

Recipes (ingredients, `work_secs`, `skill`) stay Foundry's own: **unverified** in the colony sim pages fetched (materials map to vanilla items). Install skill gates are in BP2 (3 wooden, 4 simple, 5 bionic and above).

### 6. Guide / Jade
Guide page "Prosthetics and bionics" lists the 18 recipes with the research and skill needs (`engine/guide_pages.rs`, one new page); Jade on the bench shows queue length and current job.

## Data model

* `Camp.bench_bills: Vec<BenchBill>`; `rt.benches: Vec<Pos>`; `JobKey::Fabricate`, `Detail::Fabricate`, `Action::Fabricate`; `Screen::Bench(Pos)`; `Click::Bench { item, delta }`.
* `bionics::Def.research: &'static str` may be `""` (ungated). `bionics::craftable` treats `""` as researched.
* TOPICS/TREE rows above.

## Owned files (exclusive)

* `src/core/bionics.rs` (efficiency/research edits now; BN1-relic edits only `Tier`, array length and the appended rows after this spec merges)
* `src/core/modules.rs`: **append-only** four `Node` rows at the end of `TREE` (shared with AP3; AP3 owns everything else; the integrator rebases the trailing hunk)
* `src/core/camp.rs`, **only**: `TOPICS` (four rows appended; RC4 edits the Medicine row text, BN1 only appends), `rt.benches` scan lines, the `JobKey::Fabricate` gate line (~2359), `bench_bills` field
* `src/core/jobs.rs`: `Fabricate` variants only; `src/core/work.rs`: new `plan_fabricate` and its `Detail` expansion only
* `src/core/screens.rs`: `Screen::Bench`, `Click::Bench`, `bench_page` (new fn); `src/engine/screens.rs`: dispatch lines
* `src/engine/guide_pages.rs`: one page; `src/engine/jade.rs`: bench provider
* Assets: `assets/foundry_settlements/{blockstates,models/block,models/item,items,textures/block}/fabrication_bench*`, `data/foundry_settlements/{loot_table/blocks,recipe}/fabrication_bench.json`, `tools/make_blocks.py` (one block entry, procedural texture); item icons for bionics/prosthetics come from the theme-D art spec
* `src/core/tests/bench_tests.rs` (new, `#[path]` inside bionics.rs)

## UI

Bench page as above; research page (screens.rs `research_page`) already lists topics from `TOPICS` and shows "Needs the X research first" via `study_blocked`; nothing new. Item tooltips of prosthetics: "Efficiency: 60%", "Fits: leg".

## Assets

Block model/texture (procedural). Item icons: **art direction (BN2 plan row): same closed rounded two-layer flat case, 3/4 angle, dark outline; bionics in the same case in grey/steel with an optional small blue light; simple wooden prosthetics a plain wooden rod; no gore.** Production and credit budget: `specs/ART-part-icons.md` (2 sheets + retries, <= 42 credits), not repeated.

## Unit tests (`bench_tests.rs`)

1. `efficiencies_match_table` (all 15 current ids).
2. `peg_leg_and_wooden_hand_ungated`; `simple_needs_prosthetics`; `bionic_needs_bionics`; `advanced_needs_advanced`.
3. `research_nodes_chain` (Prosthetics needs Metallurgy; Bionics needs Prosthetics + Medicine; Advanced needs Township; Relic needs Advanced) and `study_blocked` text.
4. `craftable_filters_by_skill`.
5. `fabricate_job_stages` (fetch all ingredients, timed stage = work_secs x 20).
6. `gate_blocks_job_without_research`.
7. `bench_bill_queue_save_roundtrip`.
8. `bench_recipe_present` (loot table, recipe, blockstate, model, texture, lang exist: like the underwear existence test).

## PC test step

Place a bench in the smith hut, research Prosthetics, queue 1 peg leg + 1 simple prosthetic arm on the bench page, watch the smith fetch and craft; screenshot the bench page (a greyed Bionics row with "Needs Bionics") and the finished items' tooltips.

## Dependencies

BP2-operations (part item component, install flow), modules.rs TREE (H2), existing `Work::Smith` and stockpile put path. Jade/guide infrastructure exists.
