# REPAIR: damaged blocks stay as ghosts until rebuilt or cleared

Owner order: **"Burnt blocks should show as ghost blocks to be repaired by the players or the colonists ... or destroyed etc."**
Owner decision on drawing: **"Just draw it similar to the way we draw it for building preview."**
Written 2026-12-07 against main `bae508aa`, Sunrise pin `814d486a73389a36d02a4e5b1e04e43edd13a439`. Reviewed the same day (`REPAIR.review.md`); the lead's decisions are in section 12.
Companions: `FIRE.md` (F2, F5), `RAIDS.md` (R3, R4), `FILTH.md` (ash, rubble), `CFG-rules.md`.
Numbers marked [chosen] are Foundry's own.

**This spec replaces `FIRE.md` section 5's whole-building repair** (edited there too): burnt hut blocks no longer place the whole-blueprint `Camp::repair` order.
F5 keeps counting `burned[workplace]`; the repair itself is this spec's. (A whole-blueprint repair also breaks the player's own changes, because it puts back every block that differs.)

MineColonies has no per-block ghosts: its Repair button re-runs the whole building (`AbstractBuilding.requestRepair`), and by default explosions take no blocks in a colony at all (`turnOffExplosionsInColonies = DAMAGE_ENTITIES`, `ServerConfiguration.java:187`). Foundry keeps explosion damage (the owner's order) and keeps the hut window's full Repair.

## 1. What counts as damage

**Footprint:** the cells holding a blueprint part of a **standing** building: for each building origin, the newest finished order that is not a removal (`camp.orders`, `BuildOrder::part_pos`, both halves of two-part blocks), plus `camp.hall`. Footprints lie inside the claim (`check_plot`), so nothing outside a claim ever leaves a ghost. A cell where the player swapped the blueprint's block for another still counts: the ghost remembers what really stood there.

A building with an open build, upgrade, full repair or remove order records nothing: the order itself already redraws and replaces what is missing. (This spec's own ghost orders, 5.2, do not count: damage keeps being recorded.)

Blocks players added at positions the blueprint does not have leave no ghost.

**Damage** = a footprint block that is *gone* (the new state is air, replaceable, fire, water, lava, filth or `moving_piston`) by any hand but the colony's.

| Cause | Damage? |
|---|---|
| Fire (Foundry's and vanilla's), creeper, TNT (whoever lit it), raid breaking, wither, ghast, enderman, zombie door breaking, silverfish, pistons, flowing water or lava, commands, other mods' machines and fake players | yes |
| A player who is not Owner, Officer or Friend of this colony | yes (griefing) |
| Owner, Officer or Friend (`Permissions` rank) breaking it by hand | no (redesign) |
| Colonists at their own work, demolition, upgrades | no |
| `/setblock`, `/fill` removing a block, whoever typed it | yes (the hook cannot tell; undone with Clear, section 6) |
| A torch, door half, gravel and the like falling off because of one of the two "no" rows above | no |

Lightning removes no block itself; what it burns arrives as fire. A Neutral or Hostile player who is allowed to break (permission settings, op bypass) still leaves ghosts. Colonist tantrums and berserk fits break no blocks today; a later one that does must call `Camp::damage` (future seam, out of scope here).

**Turned in place is damage too (RP4, PC round 1764).** A footprint block that stays the same block but now stands another way leaves a `turned` ghost (`damage::reoriented`).

| Counts (how it was placed) | Does not count (use, neighbours, time) |
|---|---|
| `facing`, `axis`, `half`, `hinge`, `rotation`, `face`, `attachment`, `hanging`; `type` on slabs | `waterlogged`, `open`, `powered`, `lit`, `shape`, connection sides, `type` on chests, `extended`, `occupied`, `snowy`, `age`, `level`, counts and the rest |

* A fence gate counts only a change of axis: opening it from the other side flips its `facing`.
* A member's placement that turns a block (a second slab) is not damage; `/setblock` is, as for removals.
* A turned ghost needs no item. It clears when the block stands as recorded, or when the block is taken out and placed again (then the recorded state is set, as for any fill). A turned block that is then lost becomes an ordinary ghost holding the first state.
* The overlay draws it over the block that stands there.

**Never ghosted** (natural change or Foundry's own litter): fire, fluids, snow, ice, crops, saplings, grass and flowers not in a pot, leaves with `persistent=false`, filth, corpse markers, named graves. A change to another solid block (stripping, oxidation, grass to dirt) is not damage.

## 2. Record and storage

```rust
// core/damage.rs
pub struct GhostBlock { pub pos: Pos, pub block: String, pub props: Vec<(String, String)>,
                        pub item: Option<String>, pub building: Pos /*origin*/, pub cause: Cause, pub at: u64,
                        pub turned: bool /*serde(default)*/ }
pub enum Cause { Fire, Explosion, Raider, Mob, Player, Other }
pub struct DamageBook { pub ghosts: Vec<GhostBlock>, pub full_warned: bool,
                        pub paused: Vec<Pos> /*buildings whose ghost order a player cancelled*/ }   // Camp.damage, serde(default)
```

* `props` is the **full** state, read with `BlockMetadata::visit_properties` (world-oriented, never turned again).
* `building` is the origin, not a workplace id: residences and the hall have none.
* `item`: the standing blueprint part's item when the block matches it; else the block id with the wall variant folded (`wall_torch` to `torch`, `_wall_` to `_`, as `blueprint::same_block` does). No such item: the ghost is shown but colonists skip it.
* `cause` is for the window and chat only. Where the engine hook gives no cause, `Other`.
* A `Vec`, not a map keyed by `Pos` (JSON map keys must be strings); a runtime index by position is rebuilt on load.
* **One ghost per cell; the first record wins** (it holds the state before any damage).
* **Cap:** `repair_ghost_cap` per colony, default 1024 [chosen], about 150 KB of save. At the cap new damage is not recorded; owner and officers get one chat line until the book has room again. Lowering the cap trims nothing, it only stops new records.
* `paused` holds only origins that still have ghosts; new damage or a Repair click removes the entry.
* `damage::restorable(props)` keeps only `facing`, `axis`, `half`, `hinge`, `shape`, `rotation`, `face`, `attachment`, `hanging`, `open` and `type` (never `type=double`). Every server write of a recorded state and every ghost-order part uses it, so a repair never makes contents or fuel out of nothing (water from `waterlogged`, honey, composter or cauldron `level`, `lit`, candle or pickle counts, books, records).
* Block-entity contents (chests, signs, banners' patterns) are not kept: the block comes back empty.
* Old saves load with an empty book. A disbanded colony drops its book.

## 3. Detection and the source seams

Two ways in, one function:

```rust
impl Camp {
    /// Call BEFORE removing a footprint block. Records `at` (and a two-part block's other half; both or
    /// neither at the cap), reads its attached footprint neighbours' states and watches them for 40 ticks
    /// (watch list at most 256). False: not a footprint cell, or not recorded.
    pub fn damage(&mut self, w: &dyn World, at: Pos, cause: damage::Cause) -> bool;
}
```

New `World` method (default body `None`, so mocks build): `full_state(pos) -> Option<(String, Vec<(String, String)>)>`.

### 3.1 Seams Foundry's own damage calls

Foundry's writes happen while it holds its state, so the hook below treats them as the colony's. Its own destructive paths therefore call `damage` themselves.

| Source | Seam |
|---|---|
| Fire (all causes, raid fires included) | `core/fire.rs`, `Camp::fire_events`, arm `FireEvent::BurntOut`: `self.damage(w, *pos, Cause::Fire)` on the line before `w.burn_away(*pos, block)` |
| Raiders breaking blocks and doors (RAIDS R3) | `core/raid_move.rs`, immediately before each block or door removal: `camp.damage(w, pos, Cause::Raider)` |
| Raid torches and fire arrows (`core/raid_fire.rs`, R4) | **no call of its own**: it only calls `Camp::ignite_at(.., Cause::Raider)`; the blocks arrive through the `BurntOut` seam. Burning arrows that vanilla resolves arrive there or through the hook |

A TNT block that Foundry fire primes (`FireBook`, no camp at hand) is not recorded; no building blueprint holds TNT. Its blast is damage through the hook.

Attached blocks that pop off during those removals are caught by the watch: a watched cell that is gone within 40 ticks becomes a ghost, with the state read before the removal.

### 3.2 The catch-all: `block_changed`

`block_changed(dimension, pos, old, new, flags)` (at the pin: server side, listen only) reports every changed state written through `Level.setBlock`, synchronously, on the writing thread, before neighbour updates: explosions, mobs, vanilla fire, pistons, fluids, commands, other mods. It reports **no cause and no player**, and does not hear chunk loading or writes that bypass `Level.setBlock`. Who broke a block comes only from `break_block` plus `players().acting_player()`.

The handler, in `engine/damage.rs`, **never takes the state lock**:

1. Overworld, `old` and `new` differ in block, `pos` in the footprint snapshot (`RwLock<Arc<..>>`: cell to building origin, plus the ghost cells; rebuilt in `level_tick` when orders, the hall or the book change). Otherwise return.
2. `state::held()` on this thread: Foundry's own write. Return.
3. `pos` excused (below): return.
4. `new` is gone and `old` may be ghosted: push `(pos, building origin, old state, tick)` to a bounded queue (4096).
5. `new` matches a ghost at `pos`: push a "filled" note.

`level_tick` runs `run_deferred` first, then drains the queue under `with_state` and writes the books. The drain trusts the entry's building origin (a stranger breaking the town hall has already cleared `camp.hall`); it only drops entries of buildings that now have an open non-ghost order. **Queue overflow:** note the building origin in a small set; the next drain walks those buildings and records each missing, loaded blueprint part with the blueprint's state (this can bring back a block a member removed earlier; Clear undoes it).

Queue, excuses, snapshot and watch are statics: `server_stopped` empties them.

**Excused positions** (own small mutex, entries live 40 ticks, at most 1024, nothing calls the host while it is held):
* `lib.rs::break_block`, after `townhall::break_block` answered `Continue`: a member (section 1), taken from `acting_player()`, excuses `pos`. Membership is read from the claims snapshot `townhall` keeps; if it cannot be read, nothing is excused (a spare ghost is harmless and clearable).
* A gone block that is NonSolid or Decor (`construction::classify`) next to an excused cell, or WeakSolid above one, is excused too, and extends the excuse.
* Colony writes that cause later falls (gravel two ticks after a builder digs) excuse their cell the same way: `engine/world.rs` break and clear paths add it.

`explosion_detonate`, `living_destroy_block`, `lightning_strike` are not needed for records. `explosion_detonate` and `living_destroy_block` may only be used to set `cause`.

## 4. The ghost on screen (the build preview's path)

No new renderer. Repair ghosts are one more ghost source in `core/preview.rs` and `engine/preview.rs`.

The see-through draw works at the pin: `ModelInstance::with_color` with alpha below `0xFF` in `WorldDrawContext::draw_model_instances` draws sorted translucent, chests and banners included, and the preview already does this. **No missing API.**

| Where | Change |
|---|---|
| `core/preview.rs`, `struct Ghost` | add `#[serde(default)] pub repair: bool` |
| `core/preview.rs`, new `repairs_near(camps, at, filled, budget) -> Vec<Ghost>` | for **every** camp, one `Ghost` per damaged building within `RANGE`, nearest first: `origin` = the building's, `parts` and `palette` from its unfilled ghost cells (props as stored, no `rotate_props`), `plot` = the tight box of those cells, `repair: true`, `ok: true`, label `preview.foundry_settlements.repair` "Repair: %s (%s blocks)" |
| `core/preview.rs`, `probe` and every other `BuildOrder` literal | gain `ghosts: false` (RP3 adds the field, `serde(default)`; RP4 makes orders with it) |
| `core/preview.rs`, `orders_near` | filter `!o.done && !o.ghosts` (a ghost repair order, section 5, is not drawn twice) |
| `core/preview.rs`, `ghosts_near` | take the remaining budget as a parameter instead of starting at `MAX_ORDER_PARTS` |
| `engine/preview.rs`, `sync` | today only `camp_of(s, uuid, at)` is read, so strangers see nothing. First collect `repairs_near(&s.camps, ..)` (**everyone near sees repairs**), then the player's own orders with what is left of `MAX_ORDER_PARTS`; send both in the one `NET_ORDERS` list. Hashing, `RESEND` and the 40-tick pace are unchanged |
| `engine/preview.rs`, `got_orders` | colour by `g.repair`: model `0x90FF_B060`, outline `0xC0FF_A040` (amber) [chosen]; orders stay `0x80B0_D0FF` / white. `WorldDepth::Tested` |
| `engine/preview.rs`, `draw`, `prepare`, `MODELS` | unchanged: repairs share `MAX_DRAW`, `MAX_RESOLVE`, the model cache and the nearest-first sort |

`filled(pos, block)` is the closure `sync` already builds (`same_block`; an unloaded cell reads as unfilled). A ghost over ash, rubble or fire is drawn anyway. A ghost appears within 2 seconds of the damage.

## 5. Repair

### 5.1 Players

Placing the same block in any orientation (`blueprint::same_block`) fills the ghost, whoever places it, and costs only the block. The next drain then sets the recorded block and its `restorable` properties (section 2) at that cell, only if the cell still holds a `same_block` block (a dirt ghost filled with grass block stays grass). The handlers write nothing themselves. A `type=double` slab ghost is filled only once the cell is a double slab. Both halves of a door or bed clear together.
* A member (section 1) placing a **different** solid block there is redesigning: the ghost is cleared (`lib.rs::entity_place` notes the cell, only when `townhall::entity_place` answered `Continue`; the next drain clears it if the cell holds a non-replaceable other block, and cancels the building's ghost order so no builder tears the new block out).
* Anyone else's wrong block leaves the ghost; builders remove it as they repair (never a container or a named grave, as `put_block` already refuses).
* Placing a hut block on its own ghost restores it and **must not order a new building**: `engine/huts.rs::order_hut` returns when the book has that hut block at that cell (this covers the deferred path too).
* **Town hall ghost.** An explosion leaves `camp.hall` set, so `claims::founding` would refuse the replacement ("has its town hall"). In `engine/townhall.rs`, a town hall placed by a member on this colony's town hall ghost skips `founding_check`, and `found` only sets `camp.hall = Some(pos)`. Whenever a town hall ghost clears with the block there (player or builder), `camp.hall` is set again. The snapshot carries which cell is the hall ghost.

### 5.2 Colonists

Repair is ordinary builder work. The camp turns a damaged building's ghosts into a `BuildOrder`:
`kind: Kind::Repair`, `ghosts: true`, origin the building's, `rot: 0`, `staging: None` (builders fetch from stock themselves, as hut orders do), one `Part` per ghost (`at` = cell minus origin, `props` = `restorable`, `facing` from the `facing` property as `second_half`'s turn: south 0, west 1, north 2, east 3; only the first half of a door or bed), `reserve` the building's plot, blueprint `name` and `style` the standing building's. It is built directly, not through `place_order` (no overlap, research or restricted-zone checks for putting back what stood there).

Everything else is already there: `plan_builds` stages it (solid, attached, decoration), clears what is in the way (ash and rubble filth read as blocks, so they are dug out first), missing materials are requested, one builder claims it, and the work orders window lists it. Items come from colony stock like any builder order.

* **When:** with `repair_auto`, once the building has taken no damage for `repair_delay_seconds` and no fire burns near it, and only for ghosts in the settlement's home area (#897, `FILTH.md` 6.1). A player's own repair order works anywhere. Without it, from the Repair button (section 6).
* **Fire:** "near" = any fire record within 8 blocks of the building's bounds [chosen]. No order is made, and `plan_builds` puts no job of a `ghosts` order (or any `Kind::Repair`) on the board and stops the builders already on one (`drop_order_work`), while one burns; status "Waiting for the fire to go out". This hold is REPAIR's (RP4), not FIRE F5's.
* **Priority** (`BuildOrder.priority`, so repairs go before new work; the window's arrows change it) [chosen]: town hall 8; builder hut and warehouse 7; farm, cook, fisher 6; residences and hospital 5; guard buildings 4; everything else 3. A later damage pass does not reset a priority the player changed.
* **More damage** while the order is open appends parts (indexes of existing parts do not move).
* **Ghosts with no item** are left out, and so are `type=double` slabs (they take two clicks: the player's); if only those remain, no order is made. A completed order settles only its own cells, so the left-out ghosts stay.
* **A turned ghost** is a `Detail::Turn` job on the same order: the builder walks there and sets the recorded state, with nothing taken from stock and nothing broken.
* **A chest or named grave** standing on a ghost cell is never dug out by a repair; that part waits.
* **One order per building,** and none while another order is open there. `busy_free` and the hut window's `open_orders` ignore `ghosts` orders (so Upgrade, Repair and Remove stay clickable); those three first cancel it. `huts::broken_core` skips `ghosts` orders.
* **Plots and lists:** a ghost order holds no plot (placement checks skip it) and is not a "being built" line in Jade; the work orders window and `/foundry orders` list it, so it can be reprioritised or cancelled.
* **Cancelled by a player** in the work orders window: the building goes into `damage.paused` and no automatic order is made until new damage or a Repair click. (Cancels made by the camp itself do not pause.)
* **On completion** a `ghosts` order is **removed** from `camp.orders`, not kept as done: kept, it would grow the save forever and be mistaken for the standing blueprint. `complete` returns early for it (no workplace registration, no "Built" chronicle line; builders keep their "built" memory) and only marks it done; the removal happens **after** `plan_builds`' index loop, never inside it.

## 6. Clearing, and the windows

A ghost disappears when:
* its block is there again (player or builder; checked from the queue note, and by a camp pass every 100 ticks over loaded cells);
* a member redesigns the cell (5.1);
* the building gets a Remove order (cleared at once), or an upgrade or full repair of it finishes;
* the player or an op clears it, or the colony is disbanded.

Drawn windows only, **no chest UI**:
* **Work orders window** (`core/ui/orders.rs`): a "Damaged" section, one row per damaged building (name, blocks missing, items needed, "waiting for the fire" when held) with **Repair** and **Clear**. It covers residences and the town hall, which have no hut page.
* **Hut window**, building tab (`core/ui/hut.rs`, above Repair): "%s blocks damaged" with **Clear** (RP2) and **Repair** (RP5).
* `Click::DamageRepair { building }` and `Click::DamageClear { building }` (`screens.rs`; `click_needs` gives `ManageHuts`; the server looks `building` up in this camp's book and ignores an unknown one). Clear asks twice within `CONFIRM_TICKS`, as Remove does. Clearing also drops that building's watch entries and cancels its ghost order.

**Clear ships with detection (RP2):** the hut window button and the op command `/foundry repair clear <at:block_pos>`, because `/setblock` and `/fill` leave ghosts. Both drain the queue first, so an edit made the same tick is cleared too. Residences and the town hall have no hut window: until RP5's list, the command clears them.

Chat to colony members, once per incident per building [chosen: at most once in 600 ticks]: "%s is damaged: %s blocks."

## 7. Config and commands

`Rules` fields (`serde(default)`, range-checked, `/foundry config <key> [value]`, read-only in the Settings tab; merge with other specs' `KEYS`):

| Key | Type | Default | Meaning |
|---|---|---|---|
| `repair_ghosts` | bool | true | off: nothing new is recorded; existing ghosts stay and can be repaired or cleared |
| `repair_auto` | bool | true | builders repair without a click |
| `repair_delay_seconds` | int 0..600 | 30 [chosen, FIRE's 600 ticks] | quiet time before the automatic order |
| `repair_ghost_cap` | int 0..4096 | 1024 | ghosts per colony |

Commands, each `Command::op(.., 2)`, no optional arguments (each form is its own usage). The colony is the one whose claim holds the player, or `<at>`:
`/foundry repair` (per building: ghosts with cell and block, items needed, causes, held, order), `/foundry repair damage <radius:integer(1,4)>` (records and removes footprint blocks around the player, through `Camp::damage`), `/foundry repair now` (RP4: ghost orders now, ignoring the delay and `repair_auto` but not fire), `/foundry repair clear` (every ghost of this colony), `/foundry repair clear <at:block_pos>` (the building whose plot holds `<at>`).

Every new line (labels, buttons, chat, status, config descriptions, command replies) goes into `en_us.json` **and** `de_de.json`.

Auto repair is on by default and spends colony stock as any builder order does; `repair_auto` turns it off.

**Locking:** `block_changed`, `break_block` and `entity_place` handlers never call `with_state` (the existing town hall code they run first keeps its own `try_with_state` calls). They use the snapshot, the excuse list and the queue; chat, orders and saves happen from `level_tick`. Any decision that does need the state uses `try_with_state`, defers its side effects and fails closed.

## 8. Faction sites

Not covered: ghosts are a colony feature. Faction colonies keep burning as `FIRE.md` says.

## 9. Slices

Order: **RP1 -> RP2 -> RP3 -> RP4 -> RP5**; **RP6** with RAIDS R3. RP1 is core only and can start now. FIRE F2 must be in before RP2's fire step and before RP4 (the fire hold reads its records). RP4 does not wait for F5. Shared files get a marked `// REPAIR-RPn` block.

| Slice | Files | Unit tests | PC proof |
|---|---|---|---|
| **RP1 model** | new `core/damage.rs`, `core/tests/damage_tests.rs`; `core/mod.rs` (`full_state`), `camp.rs` (field, `damage`, `clear_damage`, watch, filled pass), `rules.rs` | footprint = standing blueprint only; nothing during an open order; never-ghost list; first record wins; both halves; item mapping (wall torch, no item); `restorable` drops `waterlogged`, `level`, `lit`, `type=double`; cap and one warning; watch catches a popped torch; filled clears; clear one building and all; old save loads; four keys parse and bound | - (no game path yet) |
| **RP2 detection and clear** | new `engine/damage.rs` (snapshot, queue, excuses, handler); `lib.rs` (`block_changed`, `break_block`, `entity_place`, `server_stopped`), `engine/world.rs` (`full_state`, excuses), `engine/huts.rs`, `engine/townhall.rs`; the `fire.rs` seam; `commands.rs`; `core/ui/hut.rs`, `screens.rs`, `ids.rs`, `lane_c.rs`, lang | gone vs transformed; held state ignored; Owner/Officer/Friend vs Neutral vs unknown; excuse spreads to attached and falling blocks only; overflow sweep; handlers do not lock (`reentry_tests.rs`); `BurntOut` records before removal; fill restores orientation and never `type=double` from one slab; hut and town hall ghosts refill without a new order or colony; Clear needs two clicks and `ManageHuts`; clear right after a removal leaves nothing; both lang files | step 0: log that `block_changed` is heard for TNT, an ignited creeper and `/setblock` (enderman if one obliges), and what it does during Foundry's own writes. Then: TNT beside a hut gives ghosts in `/foundry repair`; the owner breaking a wall gives none; `/setblock` air gives one; the hut window's Clear and `/foundry repair clear <at>` each remove them |
| **RP3 drawing** | `core/preview.rs` (+ tests), `engine/preview.rs`, `camp.rs` (`ghosts` field), lang | a repair ghost per building; filled cells left out; a stranger's position gets repairs but no orders; shared budget, repairs first; ghost orders not drawn twice | screenshot: amber ghosts after `/foundry repair damage 3`, next to a blue unfinished order; they survive save and reload. (Non-member sight is the unit test; a second client only if one is already running) |
| **RP4 repair work** | new `core/damage_repair.rs`, `core/tests/damage_repair_tests.rs`; `camp.rs` (`plan_builds` hold, `complete`), `construction.rs` (`busy_free`), `work_orders_ui.rs` (pause on cancel), `core/ui/hut.rs` (`open_orders`), `engine/huts.rs` (`broken_core`), `commands.rs` | turned: which properties count; setblock turn recorded and cleared; a builder turns it back without an item; delay; fire holds order and jobs; priority table; materials requested when missing; appended damage; door as one part; completion during `plan_builds` removes the order and the ghosts without a panic or a new workplace; cancel pauses, new damage resumes; redesign and Clear cancel it; Upgrade and Remove cancel it | damage a hut with its materials in stock: a builder restores it, stock falls; take one material out: a request appears; light a fire beside it: no builder moves until it is out |
| **RP5 windows** | `core/ui/orders.rs`, `core/ui/hut.rs`, `screens.rs`, `ids.rs`, `lane_c.rs`, ui tests, lang | rows and counts; Repair works with `repair_auto false` and ends a pause; both lang files hold every key | screenshots of both windows; Clear on a residence row removes its ghosts in the world |
| **RP6 raiders** | `core/raid_move.rs`, its tests | a broken block and door are recorded with `Cause::Raider`; hut blocks and beds are never broken (R3's rule) so never appear from raiders | a raid breaks a door: ghost, then a builder hangs it again |

### Final PC proof (after RP4 and FIRE F2; scripted, at most 10 minutes)

World: day, `advance_time` false, creative player healed, a colony with one built wooden hut (`/foundry build`, then `/foundry debug complete`), one builder colonist, a stockpile chest at least 12 blocks from the hut. `/foundry config repair_auto false`, `/foundry config repair_delay_seconds 5`.

1. Blast: `/difficulty easy`, `/summon minecraft:creeper <beside the wall> {ignited:1b}`, wait for it, `/difficulty peaceful`. If no creeper explosion comes, `/summon minecraft:tnt` instead.
2. Fire: `/foundry blaze ignite 0.5` on another wall; wait until a block burns out, then put the rest out (`/foundry blaze out`).
3. `/foundry repair` lists at least 3 ghosts. Shot `repair-01-ghosts` (amber).
4. The player places one listed block on its ghost, turned the wrong way: the count falls by one and the block ends in the recorded orientation (pick a stair, door or log if one is listed). Shot `repair-02-filled`.
5. Put every item `/foundry repair` lists into the stockpile; `/foundry config repair_auto true`. The work orders window lists the repair; a builder works it. Shot `repair-03-builder`.
6. Within 5 minutes `/foundry repair` lists no ghost with an item, the order is gone and the stock has fallen. Shot `repair-04-done`.

## 10. FEATURES rows (proposal; the lead numbers them)

| # | Area | Feature | Status |
|---|---|---|---|
| NEW-REPAIR-1 | Repair | Fire, explosions, mobs, raiders and strangers leave a saved, capped record of each lost building block; the colony's own edits do not | Todo |
| NEW-REPAIR-2 | Repair | Amber see-through ghosts of damaged blocks, visible to everyone near | Todo |
| NEW-REPAIR-3 | Work | Players fill ghosts by placing the block; builders repair from colony stock by building priority, never beside a fire | Todo |
| NEW-REPAIR-4 | UI | Damaged-buildings list with Repair and Clear in the work orders and hut windows | Todo |
| NEW-REPAIR-5 | Config | `repair_ghosts`, `repair_auto`, `repair_delay_seconds`, `repair_ghost_cap` | Todo |

## 11. Unverified until run

1. Whether `block_changed` calls Foundry for Foundry's own writes (either answer works: `held()` ignores them, the seams record the destructive ones).
2. That `block_changed` fires before the neighbour pops in a member's break (the hook's own note says so).
3. Cost of translucent copies: they are built on the CPU every frame and share the entity buffer. A burnt-down hut of several hundred ghosts is to be measured in RP3's run.

## 12. Decisions (lead, 2026-12-07)

1. Only blueprint positions count; blocks players added elsewhere leave no ghost.
2. "In the colony" means Owner, Officer or Friend. A Neutral player allowed to break still leaves ghosts.
3. The same block in any orientation fills a ghost; the server then sets the recorded state.
4. A member's different block on a ghost clears it (redesign).
5. Colonist tantrums break no blocks today: out of scope, future seam.
6. `/setblock` and `/fill` count as damage, **on condition** that the per-building Clear (op command and hut window button) ships in the same slice as detection (RP2).
7. Auto repair is on by default, behind `repair_auto`, and uses colony stock.
8. **Pistons are not damage (RP2, root 2026-12-07).** A block moved by a piston (it becomes `moving_piston`, or a piston extends/retracts next to it) leaves no ghost. Since `block_changed` reports no cause at the pin, RP2 marks every cell a piston inside the same colony claim touched this tick (the piston, its head, and the up-to-12 pushed/pulled cells) as excused for that tick. Test: a sticky-piston door on a blueprint wall cycled 10 times leaves 0 ghosts; PC step in RP2: the same door, `/foundry repair` lists none.
9. **The overflow sweep only restores recorded ghosts (RP2, root 2026-12-07).** It never re-adds a cell a member removed earlier, and never infers ghosts from the blueprint. When the per-colony cap is hit, the oldest ghosts are dropped and the drop is logged (count and building), not guessed. Test: member removes a wall block, then a 5000-block `/fill` overflows the queue; after the sweep, the member's cell has no ghost and the dropped count is logged.
