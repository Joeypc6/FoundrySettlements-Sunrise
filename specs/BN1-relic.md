# BN1-relic: relic arm, leg, eye (exotic, not craftable)

Rows: FEATURES 64, 82 (BN1, BN2 tier). Research: C-body section 1; the colony sim Relic arm / Relic eye / Relic leg pages (fetched 2026-12-06). Merge after BN1-bench-research.

## Lead decisions applied (2026-12-06)

* Relic parts (arm, leg, eye) are added to `bionics.rs` with the colony sim numbers; **not craftable**: trader / exotic sources only.

## Behaviour

### 1. Items (the colony sim numbers)
| id | slot | efficiency | the colony sim |
|---|---|---|---|
| `foundry_settlements:relic_arm` | Arm | 1.50 | "part efficiency 150%" (each adds 25% manipulation over a natural arm; two = 150%, one with a natural arm = 125%) |
| `foundry_settlements:relic_leg` | Leg | 1.50 | 150% moving part efficiency |
| `foundry_settlements:relic_eye` | Eye | 1.50 | 150% sight part efficiency |

Efficiency 1.5 is what `State::Fitted.efficiency` carries; the "+25%/+12%" figures of the pages follow from the existing capacity sums (`sum_eff` / `chain`) with no extra code; a unit test pins them.
Market value 2 800 silver in the colony sim: the trader price is **2 800 / 30 = 93 -> 90 emeralds** (speccer choice: the existing trader price scale in traders.rs is emeralds for silver / 30, to be confirmed against `traders.rs` constants by the implementer; if a different scale exists, use the scale and keep the ratio to a bionic arm).
**Sources (no crafting):** (1) the wandering exotic trader's stock (traders.rs: exotic list, 1 in 8 visits carries one part, never more than one of each at once; speccer choice), (2) rare loot from the `ancient` structure/loot tables (ancient city chests: weight 1 in the ancient_city chest table; data `loot_table`), (3) the advanced "quest" rewards when the quest system exists (not now). No recipe, no bench entry, not in `craftable`.
**Self-repair:** the colony sim relic parts heal themselves; here a fitted relic part removes injuries on itself at 0.5 HP per hour (speccer choice; the page says only "repairs itself over time").
**Install (the colony sim):** needs Medicine skill 5 and 2 herbal-or-better medicine (BP2 reads `Tier::Relic` -> skill 5, two medicine items instead of one), 2 500 ticks (41.7 s) of work; a failed operation **destroys** the part (`consumed = true`, already the install failure rule). Removal: 2 000 ticks (33.3 s), 1 medicine, no skill (BP2 sets via the same table). Gate: the "Relic" topic (BN1-bench-research) must be researched to install; without it the Operations page shows "Needs Relic research".

### 2. Tier enum
`bionics::Tier` gets `Relic` after `Advanced` (order: Wooden < Simple < Bionic < Advanced < Relic). `Advanced` efficiency changes 1.50 -> 1.35 (BN1-bench-research table) so Relic is the top tier. `Def { research: "" }` for relic (not craftable anyway); `bionics::craftable` filters `tier == Relic` out explicitly. DEFS length 15 -> 18.

### 3. Visual tier
BN2-model draws Relic as gold/white with glow (own cuboids per slot), eye glow violet-white. This spec only supplies the ids and tier.

## Data model

`Tier::Relic`, three `Def` rows (ingredients `&[]`, `work_secs: 0`, `skill: 5` meaning *install* skill for non-craftables; documented in the struct), `bionics::is_craftable(def) -> bool`, `bionics::install_skill(def) -> u32` and `install_medicine(def) -> u32` (1 for all, 2 for Bionic and above; the colony sim relic 2). Tests of `BP2` call these instead of matching on Tier.

## Owned files (exclusive)

* `src/core/bionics.rs`: `Tier::Relic`, three rows appended, `DEFS` length, the two helper fns (after BN1-bench-research merged)
* `src/core/traders.rs`: only the exotic stock entry (three ids and prices)
* `data/foundry_settlements/loot_table/chests/ancient*.json`: only if the file exists; one extra pool entry at weight 1 (else deferred)
* Assets: `assets/foundry_settlements/items/relic_*.json`, `models/item/relic_*.json`; icons: the three do not fit the 4x4 bionics sheet of `specs/ART-part-icons.md` (15 items fill 15 of 16 cells; a fourth job would exceed its 42-credit cap), so **speccer choice: derive them procedurally** (`tools/` script recolours the bionic case to gold/white with a faint glow mark; no credits, no gore); lang via generator
* `src/core/tests/relic_tests.rs` (new, `#[path]` inside bionics.rs)
* `src/core/camp.rs`: only a tiny hunk in `part_aging` (self-repair of fitted relic parts: 0.5 HP/hour; function owned by BP2, this hunk sits after BP2 merged; two-line addition)

## UI

Tooltip: "Relic arm: efficiency 150%", "Cannot be crafted". Trader page lists them with price. Colonist Operations page shows install gate text.

## Assets

Three item models/icons, as above.

## Unit tests (`relic_tests.rs`)

1. `relic_not_craftable` (`craftable` returns none of the three at any skill/research).
2. `efficiency_1_5_and_pairing`: two relic arms -> manipulation capacity 1.5 vs natural 1.0 (the page's 150/125/75 table: relic + missing left arm = 0.75, + natural = 1.25, + relic = 1.5).
3. `install_skill_5_and_two_medicine`.
4. `failed_install_destroys_part`.
5. `self_repair_half_hp_per_hour`.
6. `trader_stock_lists_relic_rarely` (seeded 200 visits: between 5% and 20% carry one).
7. `tier_order`.

## PC test step

Debug-give a relic arm (`/give`), research Relic, order Install on a colonist who lost an arm at a hospital bed with 2 herbal-or-better medicines, screenshot the success and the tooltip; (the gold/white model view is BN2's step).

## Dependencies

BN1-bench-research (tiers, TOPICS), BP2-operations (install flow, medicine counts), BN2-model (looks), traders.rs (exists).
