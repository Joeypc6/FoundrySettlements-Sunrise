# F57-fisher: rod, vanilla fishing loot, MineColonies levels

Rows: FEATURES 57 (Fisher, Partial).
Sources: `specs/research/A-buildings.md` section 3; MineColonies `core/entity/ai/workers/production/agriculture/EntityAIWorkFisherman.java`
(constants read, lines 70-130; logic 585-720).

## Header: stale rows, correct state (verified 2026-12-06)

- FEATURES 57 says "fishing from the shore (cod, salmon, pufferfish, tropical fish) until the larder is full". Correct today:
  `core/chores.rs:36 fish_for(roll)` picks 4 fixed fish; fish jobs start only while the camp's food is below `chores.rs:12`'s threshold
  (not MineColonies' "until 10 fish in the inventory"); `modules.rs` `NEEDS` asks for `minecraft:string` as a Tool; `engine/world.rs:940 catch`
  never ran on the PC.
- MineColonies' fisher does **not** need string: it needs a **fishing rod** (`ModEquipmentTypes.fishing_rod`, level wood-or-gold up to the hut's
  max equipment level; `getRodSlot()`, line ~268).

## Decision (lead decision 2026-12-06)

Rod required, vanilla fishing loot table, MineColonies levels.

## Behaviour (numbers from `EntityAIWorkFisherman.java` unless "lead decision")

- **Tool:** the fisher must hold a `minecraft:fishing_rod` (any durability). `NEEDS` row for fish: item `minecraft:fishing_rod`, kind `Tool`, qty 1,
  per-hut (not scaled by tier). No rod: status "No Tool (fishing rod)" (existing "No Tool (x)" mechanism, FEATURES 27) and a request raised.
  The rod is damaged 1 per catch (MineColonies `damageItemInHand(..., hook damage)`; hook damage is 1 for a fish; Foundry uses 1) and replaced from
  stock when broken (existing tool-wear code).
- **Water:** needs a water block within `MIN_DISTANCE_TO_WATER = 3` blocks of the stand spot (line 100); search range `SEARCH_RANGE = 50` blocks around the
  hut for ponds (line 115); keep at most `MAX_PONDS = 20` known ponds (85); a new pond is looked for with chance `CHANCE_NEW_POND = 0.05` (120);
  complain if the best pond is farther than `SUBOPTIMAL_POND_COMPLAINT_DISTANCE = 12` (80): status line "Pond is far".
  A pond must be water (not shore sand): stand spot is the nearest standable block at distance <= 3 from water. Max `MAX_ROTATIONS = 6` stand attempts (110).
- **Cast timing:** while fishing the AI ticks every second (`TICKS_SECOND`, line 175); on each check `FISHING_TIMEOUT = 5` ticks is the delay; the catch roll is
  `nextInt(FISHING_SKILL_CHANCE(10) + secondarySkill/5) <= CHANCE(2)` (lines 592-594): chance = 3/(10 + skill/5), skill is the secondary skill
  level (Focus). Foundry: replace the fixed `FISH_TICKS` timed stage by a timed cast of `FISH_TICKS` ticks followed by this roll every 5 ticks until it hits
  (so skill shortens the wait), with the vanilla bobber thrown sound `FISHING_BOBBER_THROW` when the rod is cast (client-visible hook if the engine has one;
  else no sound).
- **Catch:** loot = the vanilla fishing table `minecraft:gameplay/fishing` (fish, junk, treasure) with luck = the fisher's **primary** skill level
  (line 700: `withLuck(primarySkill)`), the held rod as tool, the colonist as killer. MineColonies adds a *bonus* table `fishing/bonus<level>` per hut
  level (`ModLootTables.FISHERMAN_BONUS`, levels 1-5); the bonus tables are not in the source tree (datagen), so **bonus loot = not copied**; the hut level
  affects only: max rod level and (Foundry) nothing else. Flag: row is "vanilla table 1:1 minus bonus tables".
  Each caught item adds 1 XP orb to the colonist's XP... Foundry has no orbs: add `XP_PER_CATCH` as profession XP (existing XP path), value
  `XP_PER_CATCH` from the file (not read; use 1 profession-XP unit; flag).
- **Storage:** caught items go to the fisher's inventory; he stops fishing when he carries `MAX_FISHES_IN_INV = 10` fish (line 105) and walks to the hut to
  deposit into the stockpile. Replaces "until the larder is full".
- **Setting `S_CATCH`** (any/cod/salmon/tropical/pufferfish): kept but now a *filter*: non-matching catches are still caught (loot table) and kept, matching
  ones are counted first; value `any` = no filter. (MineColonies has no such setting; Foundry extra, harmless.)
- Cooks cook raw fish (existing).
- Research effects for the fisher: handled by H2-research-tree.md (no fisher-specific effect used here).

## Data model

`ChoreFish { pond: Pos, stand: Pos, carrying: u8 }` replaces `JobKey::Fish { pos }`'s payload; `Action::Fish { water }` unchanged.
Engine: `World::catch(id, water)` becomes `World::fish(id, water, luck: f32, tool: ItemId) -> Vec<Stack>` (roll the loot table on the server).
Tests use the mock world returning a fixed table.

## Owned files

- `src/core/chores.rs`: only the fish block (`fish_for`, the fish-job generator at 129-162, stage at 326) — **no other spec edits `chores.rs`**.
- `src/core/fishing.rs` (new: ponds, stand spot, roll, carry cap), `src/core/fishing_tests.rs` (new).
- `src/engine/world.rs`: only `fn catch` (rename `fish`) — no other spec edits it.
- `src/core/modules.rs` `NEEDS` row for fish (one row, owned here; H2-requests-resolvers.md rewrites `NEEDS` into typed payloads **after** this lands).
- `src/core/camp.rs` Action::Fish handler at ~1874 only.

## UI / menus

Hut page shows "Rod: yes/no", "Carrying: n/10", status lines. No new screen.

## Assets

None (rod item is vanilla).

## Unit tests

- `fisher_without_a_rod_shows_no_tool_and_asks_for_one`.
- `fisher_walks_to_water_within_three_blocks_and_complains_past_twelve`.
- `catch_chance_follows_three_over_ten_plus_skill_over_five` (statistical on a seeded RNG, or exact via the pure fn `catch_p(skill)`).
- `fisher_stops_at_ten_fish_and_deposits`.
- `loot_comes_from_the_fishing_table_with_luck_equal_primary_skill` (mock world records luck argument).
- `rod_wears_one_per_catch_and_is_replaced_from_stock`.

## PC test step (the PC test script)

Hut with water 6 blocks away: give a rod to the stockpile, hire a fisher; after at most 10 minutes (config) the stockpile gains >= 1 item
from the fishing table (any: junk allowed; check inventory diff) and the rod damage is > 0. Evidence: before/after `/foundry stock` text.

## Dependencies

None. Must land before H2-requests-resolvers.md touches `NEEDS`.
