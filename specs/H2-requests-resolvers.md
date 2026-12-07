# H2-requests-resolvers: the request system, resolver chain, child requests, real delivery

Rows: FEATURES 80 (H2, Partial), 16 (Hauler), 40 (couriers), RM4 (71) as a consumer. MINECOLONIES-PLAN H2 "requests and delivery".
Sources: `specs/research/A-buildings.md` section 8d; MineColonies `api/colony/requestsystem/**`, `core/colony/requestsystem/**`,
`api/util/constant/RSConstants.java:11-16` (priorities), `BuildingRequestResolver.java` (`attemptResolveForBuilding`).

## Header: stale rows, correct state (verified 2026-12-06)

- FEATURES 80 says "request & delivery board (Requests page)" which reads as delivering. Correct: `RequestBoard` (`core/modules.rs:158-290`) has
  `raise / fulfil / cancel / list / claim / release / snoozed / forget / prune`, but **nothing calls `claim`** outside tests. The left click on a request
  (`screens.rs:408`) calls `board.fulfil(id, u32::MAX, now)`: it marks fulfilled and **moves no item**. So "delivery" does not exist; only the board and `sync_requests`
  (huts raise `Lacks` requests from `NEEDS`, 17 rows, every 100 ticks, `EVERY`).
- No `board.raise` with `Decor`/`Wants` exists outside tests (RM4, see RM4-acceptance.md).
- `Camp::wants` stock targets and the courier job between sites (row 40, Done, PC-tested) are a **separate older** logistics system; this spec keeps them and
  maps `wants` onto the `MinimumStack` payload (below), not replacing the courier job.

## Decision (lead decision 2026-12-06)

Copy MineColonies' resolver chain with these priorities: buildings **200**, warehouse **150**, crafters **125**, retry **50** (3 retries, every 1200 ticks), player **0**.
Use **typed payloads and child requests**. **Haulers actually deliver.** (RM4 is implemented on the board by another thread; this spec only keeps the interfaces it needs.)

## Behaviour

### Request object
```
Request { id: u32, requester: Requester, payload: Payload, state: State, parent: Option<u32>, children: Vec<u32>,
          deliveries: Vec<u32 /*request ids of Delivery children*/>, resolver: Option<ResolverId>, created: u64, retries: u8, next_try: u64, result: Option<Stacks> }
Requester = Hut(wp) | Colonist(id) | Camp
```
**States** (13, `RequestState` in MineColonies): Created, Reported, Assigning, Assigned, InProgress, Resolved, FollowupInProgress, Completed, Overruled,
Cancelled, Received, Finalizing, Failed. Foundry keeps all 13 names (serialised), uses the **transitions of MineColonies' manager**: Created -> Assigning (manager picks a resolver) ->
Assigned -> InProgress (resolver attempts) -> Resolved (items reserved/delivery created) -> Received (items arrive) -> Completed. Cancelled / Overruled / Failed are terminal.
Reported = shown to the player (player resolver). The id of today's board status maps: Open = Created/Assigning/Assigned/InProgress/Reported, Claimed = a
Delivery child InProgress, Fulfilled = Completed, Cancelled = Cancelled.

### Payloads (`requestable/`: A-buildings.md 8d)
`Stack { item, count }` | `StackList { items, count }` | `Tool { kind: ToolKind, min_level, max_level }` | `Food { count }` | `Burnable { count }` |
`MinimumStack { item, min, max }` (from `Camp::wants`/min stock) | `RequestTag { tag, count }` | `Crafting { item, count, private: bool }` | `Delivery { stacks, from: Pos, to: Pos }` | `Pickup { stacks, at: Pos }`.
`Kind` of today's `RequestKind` (Item/Tool/Food/Decor) is retained as a **display kind**; Decor requests are `Stack`/`StackList` payloads with `Reason::Wants`.
`NEEDS` rows (17) become typed: the smith's `iron_ingot` + `coal` = `Stack`, a fisher's rod = `Tool(fishing_rod)`, cook's `wheat` = `Food`? (cook raises `Stack(wheat)`; spec author
keeps today's items; only the fisher/miner/farmer tool rows change to `Tool` with min level 0).

### Resolver chain (priority high to low; manager tries each until one takes the request)
| Resolver | Priority | Takes the request when | Source |
|---|---|---|---|
| BuildingResolver | **200** | another hut's **spare** inventory (items not reserved by that hut's own requests/`NEEDS`) holds the stacks; else, for part, a child request for the remainder | `BuildingRequestResolver.attemptResolveForBuilding` (`InventoryUtils.hasBuildingEnoughElseCount`, minus `reservedStacksExcluding(request)`) |
| WarehouseResolver | **150** | a warehouse (or a stockpile zone when no warehouse exists: Foundry rule, flagged) holds the stacks | RSConstants |
| CraftingResolver (private/public) | **125** | a crafter hut that knows the recipe (`recipes` setting on, hut is workplace of a crafting work) and has/can request ingredients | RSConstants |
| DefaultResolver | 100 | -- | RSConstants (no Foundry equivalent; omitted) |
| RetryingResolver | **50** | the request failed to resolve: waits `RETRY_DELAY = 1200` ticks, retries up to `MAX_RETRIES = 3` times, then Failed -> the player | RSConstants |
| PlayerResolver | **0** | last resort: appears on the Requests page; the player hands items in (as today) or cancels | RSConstants |
| Delivery / Pickup / Deliverymen resolvers | (their own) | take `Delivery` and `Pickup` payloads: assign to a hauler/courier | `deliveryman/*` |

"Spare inventory" in Foundry: items counted by `World::container(pos)` over the containers inside each hut's bounds (hut chests) and the stockpile zone. A hut's own needs are
`hut_needs(camp, wp, have)` (already computed) and are reserved first.

### Child requests
When a resolver can resolve only part (e.g. 16 logs asked, 6 spare), it resolves 6 and creates a child `Stack(10 logs)` with `parent = id`. The parent turns `Resolved` and finishes
only when all children are Completed or Cancelled (parent -> FollowupInProgress while children run). A crafting resolver creates one child per missing ingredient, then a
`Crafting` job; completing it puts the product in the crafter's chest and creates a `Delivery` child to the requester. Depth cap 4 (Foundry guard; not in MineColonies) to avoid cycles.

### Delivery (haulers actually deliver)
1. A resolved request with a source (hut chest or warehouse) creates a `Delivery { stacks, from, to }` request, assigned to a hauler or courier (`Work::Haul`; the warehouse's
   couriers = `2 x level`, H2-worker-counts.md). Sort: the nearest idle hauler first.
2. Job `JobKey::Fetch { request }` (new variant; **not** `JobKey::Deliver`, which already exists for build staging, `camp.rs:1455`; `core/jobs.rs` region owned here): stage list = walk to `from`, `World::take(c, from, face, item, n)`, walk to `to`,
   `World::put(c, to, face, item, n)`; each step can partly succeed (a partial `take` or `put` splits the stack; the rest stays on the request).
3. The request becomes `Received` only after `put` returns the count; then `Completed`. Not on the click.
4. Failures: hauler dies/unloads -> `release`, request returns to Assigned with the carried stacks dropped into the stockpile or restored at `from` (existing `cargo` drop rules);
   source emptied (someone took it) -> back to Created (resolvers run again); `to` destroyed (hut removed) -> Cancelled with its children, carried stacks returned;
   chunk unload (row 12) -> job suspended and resumed with the request id (claims revalidated).
5. Save/load: `requests` serialised in the camp (existing `RequestBoard` save), version bump with `serde(default)`; running deliveries resume.
6. The player left-click "hand in" on the Requests page moves **real items** from the player's hand/inventory into the requester's chest (or the hut chest) through the engine
   (`Click::Request` handler) instead of marking fulfilled; a request with zero items on the player stays open.

### Builder bills as requests
Building material hauling already works (`JobKey::Deliver { order, item, batch }` to the order's `staging`, `camp.rs:1455`, row 7 PC-tested) and **stays**. The request layer only adds
visibility and resolution on top: when the stockpile + staged + carried is below the order's remaining need for an item, raise one `Stack` request from `Requester::Hut(builder wp)`
(one per distinct item, quantity = the shortfall) so it shows on the Requests page, can be resolved by warehouse/crafting/another hut (priorities above) and reaches the player when
nothing can. When resolved, the stacks land in the stockpile (not directly in `staging`), and the existing Deliver jobs carry them. No change to `Deliver`.

## Data model / files

- `src/core/requests.rs` (new): `Request`, `State`, `Payload`, `Requester`, `RequestSystem { items, next_id }`, `trait Resolver`, `ChainRunner`, `tick(camp, world, now)`.
- `src/core/resolvers.rs` (new): the 5 resolvers + the Delivery resolver.
- `src/core/requests_tests.rs` (new).
- `src/core/modules.rs`: the **requests section only** (lines 14-343: `RequestBoard`, `Request`, `RequestStatus`, `Reason`, `raise`, `fulfil`, ..., `hut_needs`, `sync_requests`, `NEEDS`)
  moves into `requests.rs` (re-exported by `modules.rs` as `pub use`, so callers compile unchanged); settings/hiring/research sections are owned by H2-worker-counts.md and H2-research-tree.md.
- `src/core/jobs.rs`: new `JobKey::Fetch` variant and its stage builder; `src/core/camp.rs`: one call in `Camp::tick` to `requests::tick` and the Fetch handler (named block only).
- `src/core/screens.rs` `requests_page` and `Click::Request`; `src/engine/screens.rs` request item moving.
- RM4 uses only `RequestSystem::raise(Requester::Colonist(id), Payload::Stack/StackList, Reason::Wants(..))` and `cancel/complete` (stable interface listed in RM4-acceptance.md).

## UI / menus

Requests page lists top-level requests (not children) with state, resolver name and the child tree in lore ("2 of 6 delivered"); right click = cancel (children cancel); middle click (or
a "details" icon) opens the request detail with each child. Hut page row 5 = this hut's requests. Chat line when a request reaches the player resolver (Reported).

## Assets

State icons: reuse vanilla items (paper = created, clock = in progress, chest minecart = delivery, barrier = failed). No new textures.

## Unit tests (`requests_tests.rs`, pure: mock world with containers)

- `priorities_are_200_150_125_50_0` and `chain_tries_high_to_low`.
- `building_resolver_takes_spare_not_reserved` (hut A reserves 4 of its 10; B asks 8: gets 6, child for 2).
- `warehouse_beats_crafting_beats_retry`.
- `retry_runs_three_times_every_1200_ticks_then_goes_to_the_player` (exact tick numbers).
- `crafting_resolver_creates_children_for_missing_ingredients_and_a_delivery_child` (recipe `recipes` setting on).
- `hauler_takes_walks_puts_and_the_request_completes_only_after_put`.
- `partial_take_splits_the_request`, `hauler_death_reopens_the_request_and_returns_cargo`, `requester_destroyed_cancels_the_tree`.
- `player_hand_in_moves_real_items` (mock player inventory), `left_click_without_items_changes_nothing`.
- `save_round_trip_with_running_delivery`, `old_board_save_loads` (legacy statuses mapped).
- `builder_bill_requests_missing_items_only`.

## PC test step (the PC test script)

Camp with a stockpile holding 32 logs, a baker hut (needs wheat 4/level: raise by `NEEDS`), a hauler hired, and a warehouse-less stockpile zone: put 8 wheat in the stockpile.
Expect: within 10 min the baker's chest holds 4 wheat (`World::container`), the request shows Completed, the stockpile dropped by 4, and `/foundry menu requests` lists no open
baker request. Second check: ask for 16 wheat (stockpile has 6): 6 delivered, the child 10 sits on the player page.

## Dependencies

F57-fisher.md first (the `NEEDS` fish row). H2-worker-counts.md (courier count). B3-construction.md (bills) and RM4-acceptance.md consume this. Large: split in PRs
1) data model + resolvers + tests, 2) delivery job + save, 3) UI + hand-in, 4) builder bill shortfall requests.
