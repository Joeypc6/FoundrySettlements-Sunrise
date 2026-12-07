# M1-townhall-overview: the town hall as one window with tabs (overview, stats, permissions, settings)

Rows: new FEATURES row 87 (UI: town hall overview); MINECOLONIES-PLAN M1 town hall.
Sources: research A section 6; MineColonies `core/client/gui/townhall/` (14 classes; `WindowMainPage`, `WindowInfoPage`, `WindowStatsPage`, `WindowCitizenPage`,
`WindowPermissionsPage`, `WindowSettings`), layouts `resources/assets/minecolonies/gui/townhall/layout{actions,info,stats,citizens,permissions,settings}.xml`.

## Header: stale rows, correct state (verified 2026-12-06)

- Research A section 6 says to "confirm contents against `WindowMainPage`". Confirmed: `WindowMainPage` is the **Actions** tab (layout `layoutactions.xml`, ids `name`, `rename`, `build`,
  `colonyStylePicker`, `textureStylePicker`, `nameStylePicker`, `colorPicker`, `bannerPicker`, `map`, `mercenaries`, `patreon`, `resettexture`): colony name, rename, **style button** (`BUTTON_COLONY_SWITCH_STYLE`
  shows the colony's structure pack), banner/colour/texture pickers, map, mercenary hire. It is **not** a statistics overview.
- The "overview" numbers are on `WindowStatsPage` (`layoutstats.xml`: `totalCitizens`, `citizensAmount`, per-interval `stats` list from the colony statistics manager with `intervals`) and the
  order list + events on `WindowInfoPage`. So the MineColonies overview is three tabs, not one page.
- Foundry now: `camp_page` (`core/screens.rs:186`) is a colonist roster only (title "%s - %s/%s colonists"), plus `Screen` tabs reached from a nav bar; there is **no** overview of buildings, orders,
  happiness, requests, research. `HallView` (`core/hall.rs:122`) has `camp, cap, works, colonists, huts, note, focus`.

## Behaviour

Town hall window with five tabs (nav bar, existing `p.nav(...)` pattern):

1. **Overview** (Foundry's synthesis of Info + Stats; **one chest page**), slots with lore, all computed on the server into `Overview` (below):
   - Colony: name, style (click -> B2-style-picker.md), founded day, owner, claim radius.
   - Citizens: count/cap, jobless count, children none (Foundry has none), average mood (existing `people::mood_line`), lowest-mood colonist name (click opens it), injured count.
   - Buildings: total huts, by type list (top 9, lore "baker L3, farm L2 ..."), under construction count, unstaffed huts count (hut with fewer workers than max).
   - Work orders: open orders count, the first 3 with progress (click opens WorkOrders, M1-work-orders.md).
   - Requests: open requests at the player resolver (H2-requests-resolvers.md), "n at the player, m in progress".
   - Research: active researches "name 38%" (up to researchers count), done count / 217 (H2-research-tree.md).
   - Happiness and events: last 5 colony messages (deaths, raids, arrivals, level-ups) from a ring buffer `camp.log` (new; capped 50; each line has the day).
   - Stats (WindowStatsPage `intervals`): counts per day in the last 1 / 7 / 30 days of: colonists arrived, died, buildings finished, items hauled, blocks placed. Interval selector slot cycles.
2. **Colonists**: the existing roster (`camp_page`), unchanged (MineColonies `WindowCitizenPage`).
3. **Permissions**: `Screen::Permissions` (H2-permissions.md).
4. **Settings**: `Screen::Rules` shows the camp's config values of CFG-rules.md (read-only for non-owners).
5. **Orders / Hut list**: `Screen::WorkOrders` (M1-work-orders.md) and the hut list (`Screen::Orders` workplace row).
Excluded (research A: "skip unless asked"): alliances, mercenaries, colony delete/reactivate (reactivation is W1-abandoned.md), banner/colour/texture pickers, map.

## Data model

`core/overview.rs` (new): `pub struct Overview { name, style, founded_day, citizens: (u32 count, u32 cap, u32 jobless, f32 avg_mood, Option<ColonistId> lowest, u32 injured), buildings: {total, under_construction, unstaffed, by_type: Vec<(String,u8 maxlevel,u32 n)>}, orders: {open, first3: Vec<(id,String,percent)>}, requests: {player, running}, research: {active: Vec<(String,percent)>, done: u32, total: u32}, log: Vec<(u32 day, Line)>, stats: [Stat; 5] }` with `pub fn overview(camp: &Camp, live: &Live, day: u32) -> Overview` (pure).
`Camp.log: VecDeque<(u32, Line)>` (capped 50; `serde(default)`) and `Camp.stats: Stats { days: BTreeMap<u32,[u32;5]> }` (kept 30 days) appended by one-line calls `camp.note(Line)` / `camp.stat(Stat::Arrived)` placed at the existing event sites (arrival, death, building complete, haul complete, place):
the call sites are listed in the PR; the **only** edits to `camp.rs` by this spec are those one-line calls and the two struct fields.

## Owned files

- `src/core/overview.rs`, `src/core/overview_tests.rs` (new).
- `src/core/screens.rs`: `Screen::TownHall`, `overview_page` and tab nav (marked block); the `camp_page` function stays as the Colonists tab (title unchanged).
- `src/core/hall.rs`: `HallView` gains `overview: Option<Overview>` (`serde(default)`), the one edit.
- `src/engine/townhall.rs`: the "open the town hall screen" path opens `Screen::TownHall` (the `use_without_item` branch for **owned** halls only; the ownerless branch is W1-abandoned.md).
- Lang keys prefix `screen.foundry_settlements.overview_*`.

## UI / menus

As above; icons: banner (colony), villager egg (citizens), bricks (buildings), writable book (orders), paper (requests), enchanted book (research), clock (stats), name tag (log). Each slot's lore has the numbers; clickable slots open the linked page.

## Assets

None.

## Unit tests (`overview_tests.rs`)

- `counts_citizens_jobless_and_lowest_mood`.
- `buildings_by_type_and_unstaffed` (a hut with 0 of 1 workers counts).
- `orders_and_requests_are_counted` (player-resolved vs running).
- `log_is_capped_at_fifty_and_keeps_the_latest`.
- `stats_sum_by_interval` (1 / 7 / 30 days, days outside are dropped).
- `overview_round_trips_through_json` (it travels in `HallView`).

## PC test step (the PC test script)

On the shared test camp (>= 4 colonists, 2 huts, 1 open order): open the town hall block; the Overview tab shows the numbers matching `/foundry status` (colonists, huts, orders) — compare screenshot text with `/foundry roster` and `/foundry workplaces` chat output;
click "Permissions" and "Work orders" tabs and confirm each opens (screen titles).

## Dependencies

H2-permissions.md, M1-work-orders.md, H2-research-tree.md, H2-requests-resolvers.md, CFG-rules.md (tab targets; each can ship the tab later: missing targets are hidden). B2-style-picker.md for the style slot.
