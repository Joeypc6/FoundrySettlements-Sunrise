# Completion plan: all counted FEATURES rows Done (2026-12-07)

Owner target: the full mod, every row Done. Counted rows: 114 (rows 1-115 minus row 35, deferred). Status: 59 Done, 54 Partial, 1 Todo, 1 Deferred, so **59/114 = 52%**.

## (a) Code done, only PC evidence missing: 36 rows

56 huts, 57 fisher, 58 underwear, 59 layers/quality, 61 tailor, 62 per-part health, 63 surgery, 64 prosthetics,
65 limb looks, 66 mental breaks, 67 break visuals, 68 rooms, 69 room mood, 70 beauty, 71 decor requests,
72 sculptures, 75 rot, 76 exposure, 77 freezer and part refusals, 78 trade, 79 events, 80 hut modules,
81 missing-part looks, 82 part models, 83 clothing over parts, 84 rescued, 87 observed corpse, 89 corpse rot,
90 rot stink, 92 corpse in room, 93 corpse saves, 98 fire model and F4, 99 fire config, 101 crawling,
104 filth effects (relog), 108 repair detection (RP2). (The minimap rows moved to group d.)

Plan: batched PC sessions on the main base, 3-5 rows per world, 10 min a run, one slot. Recipes exist for about
half; the rest get exact step lists from the lead before the run.
Estimate: about 11 runs, about 23 with setup reruns, so **6-7 PC-slot hours**.

## (b) Code still missing: 13 rows

| Rows | Needs | Worker-hours |
|---|---|---|
| 97 raids running, 88 raider corpses, 86 raid kidnapping | RAIDS R3, R4b, R6-R10 (R2, R4, R5 merged; R3, R4b torches and fire archers, R6, R7 running) | 20-25 |
| 96 evolution inputs, 100 factions (goodwill events, window, stored roster) | FACTIONS-EVO WS/F2 (merging), U1, S1, S2 (running), S3-S4 | 12-15 |
| 110 prison-camp, rescue and ransom markers, abandoned colonies | KIDNAP K1-K10, W1 (after R6 and S1) | 18-22 |
| 103 filth sources, 105 cleaning ranks, 106 sterile tiles, 107 gore stains | FILTH FL2, FL4, FL5, FL6 (running), FL8 | 8-10 |
| 60 tainted armour mood and preference, 85 banish button, 94 grave text and hut list | three small slices | 3-4 |
| 108 to full repair (work, windows, raiders) | REPAIR RP5-RP6 (running; RP3, RP4 merged) | 6-8 |

Merged: REPAIR RP3/RP4, RAIDS R2/R4/R5, and VILLAGES V1.
Running: R3, R6, R7, FILTH FL2/FL4/FL5/FL6, FACTIONS WS/F2 (merging), U1, S1, S2, RP5/RP6, R4b (torches and fire archers), V2, V6, the golem stopgap, and ANIMALS S0.

Total originally **about 70-85 worker-hours**, run as 3-4 parallel lanes, so about 20-25 wall-clock hours,
plus about 8-10 PC-slot hours for their proofs.

## (d) Other-mod integrations: 6 rows

| Row | Integration | Left | Estimate |
|---|---|---|---|
| 109, 111, 112 | Frontier (colony areas, knowledge gate, visited faction colonies) | local Frontier owner build on 846e8b1944 (running), Foundry built with it, PC run per `recipes/map-frontier.md` including `/locate` | 1-2 worker-h, 1 PC-h |
| 113 | Carry On | merge `foundry/carryon`, build with the local Carry On 0.6 fork, PC run (carry a downed colonist, a prisoner, refusals) | 1 worker-h, 0.5 PC-h |
| 114 | Traveler's Titles | merge `foundry/travelers-titles`, local Traveler's Titles 0.6 build with the region API, PC run (enter, relog inside, second world) | 1-2 worker-h, 0.5 PC-h |
| 115 | Jade hut cards and toggles | finish `foundry/jade-plugin` (in progress), merge, PC run with Jade | 2-3 worker-h, 0.5 PC-h |

Row 110 (event markers) stays in group b: its missing markers need KIDNAP and W1.
The integrations lead owns 113-115; it merges through root, and row numbers 113-115 are fixed on main.

## (c) Deferred: row 35 (owner, 2026-12-07)

The owner took row 35 out of the target for now. With the integration rows, the full mod is **114 rows**, and Done % is Done / 114. There is no work on row 35.

### Was: blocked outside Foundry

35 mod buildings: needs Powah, AE2, GT steam, Tinkers, Blood Magic, Ender IO and Sunny Evolution built on the same
Sunrise base as Foundry (our ports are on 814d486/ba1f24e). It is done once those ports move to main.

Not blocking a row but open with Sunrise: #8296 (block_ignite for flint and fire charges), #8297 (prime TNT),
#8298 (path max rise), #8292 (loot chest refusal), #7757 (biome temperature). Each has a Foundry fallback.

## (e) Programme rows (not in the /114)

| Group (rows) | Spec | Slices | Worker-hours | PC-hours |
|---|---|---|---|---|
| ANIMALS (116-136) | `specs/ANIMALS.md` | Wave 1: S0 (running), A1, T1, M1, A2, H1, A3, N1; Wave 2: G1, ART1, R1, J1, H2, H3, H5, B1, C1, U1, F1; Wave 3: R2, H4, U2, K1; Wave 4: H6, G2 | about 218 (174 slice h + 25% review) | about 27 |
| INFESTATION (140-149) | `specs/INFESTATION.md` | Wave 6: I0, I1, I2, I3, I4, I5, I6, I7, IG1, IART1 | about 80 (64 slice h + 25% review) | about 10 |
| MOBS (150-167) | `specs/MOBS.md` | Wave 5: P0, T0, P1, P2, P3, P4, P5, P6; Wave 7: D1, D2, D3, D4; Wave 8: G1, G2, G3, G4, G5, G6; Wave 9: X1, MJ1, MG1, ART1 | about 215 (172 slice h + 25% review) | about 30 |
| VILLAGES (190-199) | `specs/VILLAGES.md` | V1 (merged), V2 (running), V3, V4, V5, V6 (running), V7, V8 | 62 (V1: 9) | 5.5 (V1: 0.5) |

Spec totals: ANIMALS **about 218 worker-h and 27 PC-h**; MOBS + INFESTATION **about 295 worker-h and 40 PC-h** (215 + 80 worker-h, 30 + 10 PC-h); VILLAGES **62 worker-h and 5.5 PC-h** (programme total: **about 575 worker-h and 72.5 PC-h** across 59 rows).

Release gates:
- ANIMALS wave 1 does not reach players before guide slice `G1` lands.
- The Carry On branch (`foundry/carryon`) is not released with animals on before `C1` lands.

## Order

1. PC (a) runs first, batched (batch 4 is running now on next130).
2. (b) and programme seams in parallel: REPAIR RP3/RP4, RAIDS R2/R4/R5 and VILLAGES V1 are merged; RAIDS R3/R4b/R6/R7,
   FILTH FL2/FL4/FL5/FL6, FACTIONS WS/F2 (merging) and U1/S1/S2, REPAIR RP5/RP6, VILLAGES V2/V6, the golem stopgap,
   and ANIMALS S0 are running (R6 and S1 unblock KIDNAP K1-K10 and W1).
3. Done % is reported at each milestone.
