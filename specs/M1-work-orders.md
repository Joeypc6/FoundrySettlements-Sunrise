# M1-work-orders: the work-order list with priority, cancel and builder

Rows: new FEATURES row 86 (UI: work-order list); MINECOLONIES-PLAN M1.
Sources: research A section 6; MineColonies `core/client/gui/townhall/WindowInfoPage.java` + `resources/assets/minecolonies/gui/townhall/layoutinfo.xml`
(ids `workOrderList`, `name`, `pos`, `work`, `assignee`, `plus`, `minus`, `delete`, `eventsList`), `core/client/gui/WindowClipBoard.java`,
`modules/building/WorkOrderModuleWindow.java`, `AbstractWorkOrder.java:49-168` (id, priority, claimedBy, type, level).

## Header: stale rows, correct state (verified 2026-12-06)

- Research A says the work-order list lives in `WindowClipBoard` (the clipboard item) and `WorkOrderModuleWindow`. The town hall's **Info** page (`WindowInfoPage`, `layoutinfo.xml`)
  is also the order list: each row shows name, position, work type, assignee, plus/minus (priority) and delete; below it the colony **events** list. Research A section 6 listed the
  town hall pages but not that Info is the order list.
- `orders_page` (`core/screens.rs:356`) today: up to 18 unfinished orders as `minecraft:bricks` icons with "n of m blocks placed" and the position, **no click**, then zones (18-35) and
  workplaces (36-44). No priority, cancel or claim exists (B3-construction.md adds the model).

## Behaviour

- Each unfinished order is one row (3 slots in a chest-grid): icon by kind (bricks = build, anvil = upgrade, hammer/iron_pickaxe = repair/remove: `Kind`), name "#id <name> (level n)", lore:
  position, "Stage: Solid 40/83", priority, builder ("Ada" or "waiting for a builder"), first missing item ("needs 12 oak_planks").
  - Slot 1 (the icon): **left click** priority +1, **right click** priority -1 (min -9, max 99; MineColonies `plus`/`minus`), the list re-sorts (highest priority first, then id).
  - Slot 2: barrier = **cancel** (left click; MineColonies `delete`). Cancelling: unplaced parts are dropped from the order; blocks already placed stay; staged items and carried cargo return to
    the stockpile; the plot is released; a cancelled upgrade leaves the previous level intact (the reserve is released only if no workplace remains). A confirmation (second click within 5 s
    on the same barrier, lore changes to "click again").
  - Slot 3: colonist head/name tag of the claiming builder (display only, click opens the colonist page).
- New command `/foundry orders` prints the same as chat lines (it does **not** exist today: only `/foundry order <id>`, a one-order report, does, as does `/foundry menu <what>` which opens screens); extend `foundry order <id>` with the optional words `priority <n>` and `cancel`: `Command::new("foundry order <id:integer(1,1000000)> <action:word> [value:integer(-9,99)]")` as a second registration.
- Permissions: needs `MANAGE_HUTS` (H2-permissions.md) to change priority or cancel; everyone with `ACCESS_HUTS` can view.
- The list is **per camp** (the screen's camp). A colony with several sites shows the orders of the camp whose town hall opened the screen.
- Events list (`eventsList`): out of scope here; the colony message log is M1-townhall-overview.md.
- Clipboard item: not copied (MineColonies' clipboard opens the list anywhere; Foundry uses the town hall page, the builder's hut page and the command). Flag: lead may add the item later.

## Data model

None new: reads `BuildOrder.priority/kind/stage/claimed_by` (B3-construction.md). Client commands: `Click::OrderPriority { id, up: bool }`, `Click::OrderCancel { id }`
(new enum variants appended to `Click` in a block marked `// M1-work-orders`).
`Screen::WorkOrders` (new variant) page builder `work_orders_page(camp, live)`.

## Owned files

- `src/core/work_orders_ui.rs` (new: `work_orders_page`, click apply functions) and `src/core/work_orders_ui_tests.rs` (new).
- `src/core/screens.rs`: the new enum variants and the `Screen::WorkOrders` match arm in `apply`/`page` **only** (INDEX.md: one marked block per spec); `orders_page` loses its order rows
  (slots 0-17 moved to the new page) and gains a "Work orders" button; the zone and workplace rows stay (owned by this spec for that function).
- `src/engine/commands.rs` new registrations `foundry orders` and the `foundry order <id> <action> [value]` form, in one marked block at the end of `all()`'s vec (no other spec edits them).
- `src/engine/screens.rs`: nothing (the engine renders any `Page`).

## UI / menus

As above. Page title "%s - work orders". Paging: 5 rows x 3 orders = 15 orders per page with the existing `nav`.

## Assets

None (vanilla item icons).

## Unit tests

- `list_sorts_by_priority_then_id`.
- `left_click_raises_right_click_lowers_and_clamps`.
- `cancel_returns_staged_items_and_keeps_placed_blocks_and_needs_a_second_click`.
- `manage_huts_is_required_to_change_but_not_to_view` (permissions mock).
- `builder_shows_the_claiming_colonist_and_waiting_otherwise`.
- `first_missing_item_is_shown`.

## PC test step (the PC test script)

Order two buildings (workshop and a hut), open `Screen::WorkOrders` (`/foundry menu orders`), click order B's icon three times: B moves first, `/foundry order <id>` shows priority 3 and the builder
works B first (first placed block is B's, timestamp earlier). Cancel A: the order disappears and the plot is free (a third order on A's plot succeeds). Evidence: screenshot + chat log.

## Dependencies

B3-construction.md (fields), H2-permissions.md. Parallel with M1-townhall-overview.md (which links to it from its tab bar).
