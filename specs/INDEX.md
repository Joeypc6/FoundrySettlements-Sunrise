# Spec batch A (buildings and colony management): index, ownership, order

> **Cross-theme (REVIEW 2026-12-06):** the combined merge order, file-collision table and final FEATURES numbering are in the spec review; where this index says "no two specs edit the same lines", read it per function (line numbers are stale, main is `a49bf9a5`), and lanes edit their own hook lines in shared files.

Written 2026-12-06 from `specs/research/A-buildings.md`, MineColonies `b7c26b766b914ee4bd94093e3c5f6b69732153ac`, Foundry `4f366eb`.
Every spec starts with a "stale rows, correct state" header. Decisions marked "lead decision 2026-12-06" are the lead's; unmarked numbers are cited to a MineColonies file or marked "Foundry-own / flagged".

## Specs

| Spec | Row(s) | One line |
|---|---|---|
| `CFG-rules.md` | 91 (new) | one `Rules` struct + `/foundry config`: colony distance, claim size, abandonment, debug speeds |
| `H1-styles.md` | 56 | import the H1 huts in all 22 other styles; .smod under 40 MB else 6 best styles + medievaloak |
| `H1-stable.md` | 56 | medievaloak's stable borrowed from the closest wooden style (palette score), 5 levels |
| `B2-style-picker.md` | 93 (new) | style screen: colony default (left) and one-shot per next order (right), authors/credits |
| `F57-fisher.md` | 57 | rod required, vanilla fishing loot with luck, MineColonies constants (pond 3/12/50, 10 fish, 3/(10+skill/5)) |
| `H2-worker-counts.md` | 30, 80 | MineColonies worker table (1 per hut; school/univ 2L, barracks L, towers 1, gatehouse 2, couriers 2L) |
| `H2-research-tree.md` | 23, 80 | 217 nodes from `DefaultResearchProvider.java`, time 72 x 2^(depth-1) units of 500 ticks, wave-1 effects |
| `H2-permissions.md` | 84 (new) | 5 ranks, 31 actions with MineColonies defaults, op bypass, members migrate to Officer |
| `H2-requests-resolvers.md` | 80, 16, 40 | request states, 5 resolvers (200/150/125/50/0), child requests, real hauler delivery (`JobKey::Fetch`) |
| `B3-construction.md` | 85 (new) | staged builds (solid, non-solid, decor), repair/remove orders, priority, builder claim, builder mode |
| `B3-colony-distance.md` | 92 (new) | 128-block Euclid + claim-range rules (already matched at defaults); config-driven; own sites too |
| `M1-work-orders.md` | 86 (new) | work-order page: priority up/down, cancel (confirm), builder; `/foundry orders` |
| `M1-townhall-overview.md` | 87 (new) | town hall tabs: overview (citizens, buildings, orders, requests, research, log, stats), colonists, permissions, settings |
| `T2-plots.md` | 90 (new) | plots: existing code + preview documented; style-union reserve, release, zone rule, `/foundry plots` |
| `W1-abandoned.md` | 88, 89 (new) | Reactivate screen with biome names/stories; inactivity abandonment (off by default); fully abandoned = open permissions |
| `F35-machines-interface.md` | 35 | mod blocks stay decoration; `MachineRole` interface for M5 (empty); PC run per mod |
| `RM4-acceptance.md` | 71 | acceptance criteria only (10 items) for the RM4 implementation in flight |
| `TS4-part-blocks-held-spoilage.md` | NEW-TS4 (77, 75) | body parts carried and placed as blocks (10/16, never in containers), held parts rot 4x faster unless in a freezer room, food spoils in Sim hands and player inventories (players 4x slower); sealed-case look (gore OFF) |

## Merge order (dependencies)

1. `CFG-rules` (everything reads `Rules`).
2. `H1-styles` -> `H1-stable` -> `B2-style-picker`.
3. `F57-fisher` -> `H2-worker-counts` -> `H2-requests-resolvers` (needs the NEEDS rows and the courier counts).
4. `H2-permissions` (owns `claims.rs`) -> `B3-colony-distance` -> `W1-abandoned`.
5. `B3-construction` -> `M1-work-orders`; `T2-plots` after `B3-construction`.
6. `H2-research-tree` (importer + data first, then effect arms one PR each; BUILDER_MODE arm after `B3-construction`).
7. `M1-townhall-overview` last of the UI (links to all pages; hides missing ones).
8. `F35-machines-interface` and `RM4-acceptance` independent.
9. `TS4-part-blocks-held-spoilage`: after `TS3-icebox` and `BP2-operations` (see REVIEW section 3, step 7), before `B-corpses`.

## Shared files: who edits what (no two specs edit the same lines)

| File | Spec and region |
|---|---|
| `src/core/camp.rs` | `B3-construction`: `BuildOrder` struct/impl (162-215), order-job generator (1363-1470), `order_report`; `T2-plots`: `place_order` plot/overlap lines (937-1000); `B2-style-picker`: one line `next_style.take()` in `place_order` and the field; `H2-permissions`: `members` field/`admits` and load migration; `H2-requests`: one `requests::tick` call and the Fetch handler; `F57-fisher`: Action::Fish handler (~1874); `M1-townhall-overview`: `log`/`stats` fields + one-line calls; `W1-abandoned`: fields + one `tick_away` call; `H2-research-tree`: effect call sites (place/break time, wear, XP, pace) |
| `src/core/modules.rs` | `H2-worker-counts`: body of `max_workers`; `H2-requests`: requests section (14-343, moved to `requests.rs`); `H2-research-tree`: research section (496-615, replaced); `F57-fisher`: one `NEEDS` row (before the requests move) |
| `src/core/screens.rs` | each UI spec adds its own `Screen`/`Click` variants in a block marked `// <spec id>`; `H2-research-tree`: `research_page`; `M1-work-orders`: `orders_page`; `H2-requests`: `requests_page` and `Click::Request` |
| `src/core/claims.rs` | **`H2-permissions` only**; `B3-colony-distance` adds one call into `colony_distance.rs` after permissions merges |
| `src/engine/commands.rs` | each spec adds its **own** `Command::new("foundry ...")` registrations in a block marked `// <spec id>` inside `all()`; existing arms: `foundry style` body (`B2`), `foundry found` distance lines (`B3-colony-distance`), `foundry invite`/`uninvite` bodies (`H2-permissions`) |
| `src/engine/townhall.rs` | `H2-permissions`: permission checks; `W1-abandoned`: only the ownerless branch (220-231) |
| `src/core/chores.rs`, `src/engine/world.rs` `catch` | `F57-fisher` only |
| `src/core/mod.rs` | one `pub mod <file>;` line per new file; order of lines alphabetical so merges never conflict |
| `src/core/hall.rs` | `M1-townhall-overview`: `HallView.overview` |
| `NOTICE` | `H1-styles` (style sentence), `H1-stable` (one word), `H2-research-tree` (icon credit), `B2` none |
| `assets/foundry_settlements/lang/{en_us,de_de}.json` | **lead merges in one pass**; every `line!(key, fallback)` in code carries its English fallback so no spec needs the lang file to compile or pass tests |
| `FEATURES.md` | **lead only**: rows 84-93 added, rows 35/56/57/80/71 re-worded as each spec says; the "Done: x / y" counter changes only with evidence |

## Current command surface (for PC steps)

Existing: `found, recruit, welcome, roster, info, hire, fire, priority, zone(s), unzone, build, order <id>, upgrade, workplaces, sites, jobs, stock, want, hall, menu [what], style, research, rooms, guide, invite, uninvite, machine, authorize, trade, sculpt` and more. **Not existing** (do not use in PC steps until their spec lands): `orders`, `requests`, `status`, `plots`, `rank`, `perm`, `config`, `abandon`, `repair`, `remove`. Use `/foundry menu requests` for the Requests screen.

## Corrections to research A made while writing

1. Research A 5 item 4: `BuildOrder.builders` is a placed-by memory list, not a claim (B3).
2. Research A 7: the plot overlay already exists in `core/preview.rs` (T2).
3. Research A 1: `station_block` is only used to *generate* the vanilla hut; no world-side detection exists (F35).
4. Research A 6/9: `WindowMainPage` is the Actions tab; names/stories are used by the Reactivate window, abandonment is explicit, the away timer is bookkeeping (M1-townhall-overview, W1).
5. Research A 8d: build staging deliveries already exist (`JobKey::Deliver`, PC row 7); only request-board delivery is missing (H2-requests).
