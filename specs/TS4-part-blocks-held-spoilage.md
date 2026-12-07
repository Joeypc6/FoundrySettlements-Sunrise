# TS4-part-blocks-held-spoilage: body parts are carried and placed as blocks (never stored), spoil while held, food spoils in hands and inventories

Rows: new proposal **NEW-TS4** (FEATURES 77 freezer and 75 rot are re-worded, see "Rows and specs that change"). Written 2026-12-06 against main `38dd0215f854f2fccb1d61f6f125c20ed0601673`. Docs only.
Builds on `TS1-temperature.md` (`Camp::temp_at`), `TS2-rot-ledger.md` (`perish::rate`, `rot_days`, `Lot`, the 120-tick pass), `TS3-icebox.md` (ice box, `is_freezer`, `Chill`), `BP2-operations.md` (the `foundry_settlements:part` item component, `PartItem`), `GORE-setting.md` (two looks), `ART-part-icons.md` (case icons and palette), `B-corpses-2.md` (rot stink). Conventions as in `RM1-dining.md`.

## Owner orders (2026-12-06), implemented here

1. Natural body parts can't go in **any** container: no chests, barrels, shulkers, hoppers, Sim (colonist) inventories or storage racks. They are **carried as items** and **placed as blocks**. The block is a little taller than a vanilla slab (**10/16**). The **freezer** (TS3 ice box / freezer room) is the only place where they don't spoil.
2. A held part keeps spoiling unless the holder (player or Sim) stands **inside a freezer room**. The player must feel they have to get it into the freezer fast.
3. Food spoils in Sims' hands and in the player's inventory; for players the timer is **4x longer** than for Sims.

## Verification status of the numbers

| Item | Value | Status |
|---|---|---|
| Rot stops at/below 0 C, slows between 0 and 10 C; `perish::rate` | 0 at <= 0, T/10 on 0..10, 1 above | as TS2 (**shape unverified**, wiki only gives the qualitative rule) |
| Food rot days per item | TS2 table (meals 4, raw meat 2, fish 2, eggs 15, potatoes 30, rice 40, berries 14 ...) | **verified** (wiki Food, via TS2) |
| Part life 4 days at rate 1 (`body::ROT_DAYS`) | kept for placed parts | **unverified** (existing tuning, wiki has no loose-organ entry) |
| Held part rate 4x (life 1 day = 24000 ticks while carried) | `HELD_PART_MULT = 4.0` | **[Foundry choice]** (urgency requirement; no wiki source) |
| Player food x0.25 rate (4x longer than a Sim) | `PLAYER_FOOD_MULT = 0.25` | **[Foundry choice]** (owner order 3) |
| Sims' held food rate | same `perish::rate(temp)` as a container, no extra factor | **[Foundry choice]** |
| Block height 10/16, footprint 12x12 | | **[Foundry choice]** (owner: about 10/16) |
| Rot stink of a rotten loose part | 0.25 of a stinking undead corpse (-10 raw / -20 scaled at full strength in B-corpses-2) | **[Foundry choice]**; the stink moods are wiki-verified there, the strength is ours |
| Day = 24000 ticks | | lead decision D9 |

## Behaviour

### 1. What a part is (natural parts only)
The 14 `part_*` ids from `body::natural_part_items()` (`Kind::natural_item()`). Prosthetics, bionics, the implant, `colonist_body` and every other item are **not affected** and may be stored normally. `perish::needs_freezer(item)` (TS2) stays the predicate; a new `perish::is_loose_part(item) -> bool` is the same set minus `foundry_settlements:corpse` (corpses are already blocks, B-corpses).
Part items get `max_stack_size = 1` (item JSON `"max_stack_size": 1`; **[Foundry choice]**, each part has its own clock). They are **not** craftable and have no recipe use.

### 2. The clock: one number, `rot`
`rot` in 0..1, the same fraction TS2 uses for lots. `PartItem.age_days = rot * PART_ROT_DAYS` (`PART_ROT_DAYS = 4.0`, BP2's `age_days` is **derived**, not a second source). Thresholds are `body::PartItem::condition()` exactly: **Fresh** `rot < 0.5`, **Stale** `0.5 <= rot < 1.0` (age_days >= 2.0), **Rotten** `rot >= 1.0` (age_days >= 4.0). Progress over `dt` ticks:

```
rot += rate * dt / (PART_ROT_DAYS * 24000)            // 96000 ticks at rate 1.0
```
`rate` by where the part is (`perish::part_rate(ctx) -> f32`, pure):

| State | rate | Meaning |
|---|---|---|
| **Held** (player inventory, Sim hand, dropped item entity), holder **in a freezer room** | `0.0` | `is_freezer_room(pos)` = `room_at(pos)` with `t_c < 0.0` (TS3 definition). `perish::rate(t_c) = 0` there. |
| **Held**, anywhere else | `HELD_PART_MULT = 4.0` | Warm hands: ambient cold does **not** help (a snowy biome does not preserve it), so life = 96000 / 4 = **24000 ticks (1 day, 20 real minutes)** |
| **Placed** as a block in a room | `perish::rate(room.t_c)` | 0 in a freezer room, T/10 between 0 and 10 C, 1 above |
| **Placed** outdoors / no room | `perish::rate(max(temp_out, 10.0)) = 1.0` | open air never preserves (snow does not either) |
| **Placed** on an **active ice box** | `perish::rate(icebox.temp()) = 0` | the cell directly above an ice box with `left > 0` is a **cold shelf** (the box is a container so nothing goes *in* it, but its top is the one cold slab we allow); `Camp::is_freezer(pos)` (TS3) is extended with `|| block_below_is_active_ice_box(pos)` for parts only |
Outside any camp (no `Camp::temp_at`) the outdoor temperature is TS1 `climate_at` if the SDK has it (TS1 G2), else a constant 15 C (rate 1). A player far from every camp is therefore never "in a freezer".

**Warnings** (player holders only, once each per part per carry): at `rot >= 0.5` actionbar `message.foundry_settlements.part_warn_half`, at `rot >= 0.85` `part_warn_late`, at `rot >= 1.0` chat `part_spoiled`. A Sim holder with a part and a free freezer cell goes straight to the freezer (job below); with none the stale part is just carried and placed.

**Where the timer lives:**
* **On the stack** (held): the BP2 item component `foundry_settlements:part { hp: f32, age: f32 (= rot x 4), stamp: i64 }` gains `stamp` (game tick of the last settlement). Written only when `round(rot, 3)` changes (so the stack does not churn every tick). Fallback as BP2/AP-quality-stack: `minecraft:custom_data` `{"foundry_part": {"hp", "age", "stamp"}}`. A natural part item **with no component** (from `/give`, creative, loot, old saves) is **Fresh, rot 0, stamp = now** [BP2 rule kept].
* **On the block** (placed): a block cannot carry data (SDK gap M4), so a camp-independent **placed-part ledger** `State.parts: Vec<PlacedPart>` is saved in the level attachment beside `rules`: `PlacedPart { pos: Pos, item: String, hp: f32, rot: f32, last: u64, owner: Option<u128> }`. The block **also mirrors** `rot` into its blockstate properties (`stage` = `fresh|stale|rotten`, `frozen` = `true|false`; section 5) so the look and Jade-free clients see the right model; the ledger is authoritative.
* **Stamp semantics.** Held stacks settle in the 120-tick player pass (below). `stamp` lets a stack settle lazily when its holder was not being ticked: a dropped item entity, or a stack picked up later, adds `min(now - stamp, 6000)` ticks at rate `HELD_PART_MULT` (6000 = 5 min, vanilla item despawn, SDK gap G5). **Offline time does not count**: on player login every held stack's `stamp` is set to `now` (a player cannot be expected to keep the world loaded; the loophole of logging out to pause rot is accepted, **[Foundry choice]**).
* Chunk not loaded: a placed part is skipped and `last` stays; on the first pass where `block_at(pos)` reads, it catches up `now - last` at the **current** rate (fair, no exploit by leaving the chunk, no instant rot because the rate is the present one).

### 3. Passes
* **Player pass** every 120 ticks per online player (round robin 8 players per pass): read the inventory (SDK gap M3), for every natural part stack settle `rot` with `part_rate`, update the component, fire the warnings; for every stack with `perish::rot_days(item).is_some()` settle **food** (section 4). Cost: <= 41 slots x players per 120 ticks.
* **Placed-part pass** every 120 ticks inside the TS2 container pass: all `State.parts` (bounded by `Rules.max_placed_parts = 256`, **[Foundry choice]**; placing past the cap is refused with `message.foundry_settlements.part_cap`), settle, update `frozen`/`stage` blockstate through `World::set_block` only on change.
* **Sim pass**: `Colonist.hand: Option<HeldPart>` and the Sim's carried food lots (TS2 `carry`, which **no longer ignores carry time**, see section 4) are settled in the same 120-tick camp pass with the holder's own `Camp::temp_at`/`is_freezer_room`.

### 4. Food in hands and inventories
* **Sim carry** (TS2 section 2 "hauling takes no rot time" is **replaced**): lots in `carry` advance with `rate = perish::rate(Camp::temp_at(colonist_pos))`, no factor. So a food haul over 6000 ticks in a hot desert costs 6000/(days x 24000) of the item's life. Spoiled lots in `carry` vanish with the TS2 chat notice (key reused: `"<n> <item> spoiled"` with the Sim's name as the location text).
* **Player inventory**: every stack of an item with `rot_days(item) = Some(d)` carries `rot` in the component `foundry_settlements:spoil { rot: f32, stamp: i64 }` (fallback `minecraft:custom_data` `{"foundry_spoil": {...}}`; same G4 pair as BP2). A stack without the component is fresh, `rot = 0`. Settlement every 120 ticks:
```
rate = perish::rate(temp_at_player) * PLAYER_FOOD_MULT          // 0.25
rot += rate * dt / (d * 24000)
```
`temp_at_player` is the room `t_c` if in a camp room, else outdoor temperature (TS1/G2, else 15 C); **a player standing in a freezer room has rate 0** (`t_c < 0`); an unroofed cold biome also gives 0 by the curve (**kept**: cold air does preserve food, unlike held parts). At `rot >= 1.0` the **whole stack vanishes** (TS2 rule: food disappears) with `message.foundry_settlements.food_spoiled`.
* The component is written with `rot` rounded to **0.01** so equal stacks still merge in the inventory (stacks of different rot do not merge: accepted, a dragged-on fresh stack stays separate).
* **Held food in a Sim's hand is a lot** (no stack); in a container it is a ledger lot (TS2). Moving between them keeps `rot` (TS2 `take`/`put` merge rule). A player putting food into a tracked chest is "reborn fresh" (TS2 residual risk, unchanged).
* **Config** `Rules.held_spoilage: bool` (CFG-rules key `heldspoil`, default **on**, `/foundry config heldspoil off`): off disables **food** in player inventories only (the owner order is on; servers may want it off). Parts and Sims are never switched off by it.
* Sim food in hands uses the same table `perish::rot_days`; player stacks of food not in the table (golden apple, rotten flesh, milk bucket, non-food) have no component and never spoil.

### 5. The placed block: `foundry_settlements:placed_part_<kind>` (14 blocks)
One block per natural kind (`placed_part_heart`, `_lung`, `_kidney`, `_liver`, `_stomach`, `_eye`, `_ear`, `_jaw`, `_arm`, `_hand`, `_leg`, `_foot`, `_finger`, `_toe`) so the existing item can be a plain block item (`items/part_<kind>.json` gains `"block": "foundry_settlements:placed_part_<kind>"`; **S-P0 SDK gate**: confirm the item-definition schema; fallback is placing through the `entity_place` hook). Properties: `facing` (4), `stage` (`fresh|stale|rotten`), `frozen` (`false|true`): 24 states per block, 336 blockstate variants generated by `tools/make_part_blocks.py`. **Not** waterloggable.

| Rule | Spec |
|---|---|
| **Shape** | collision and outline box `[2,0,2]..[14,10,14]` (12x12 footprint, **10/16 high**); taller than a slab (8/16), so players jump onto it, **[Foundry choice]**. |
| **Faces** | Placed only on the **top face of a block with a sturdy (full) top face**. Clicking a side face puts it in the adjacent cell **iff the cell below that cell is sturdy-topped**; clicking a ceiling/underside is refused. Support check `block_below.is_face_sturdy(UP)`. Another part block, a fence, a wall, a bottom-slab-over-air, a hopper, a lantern etc. do **not** support it (their tops are not sturdy full faces; the part block's own top is not full, so **nothing stacks on a part**, so a pile cannot form). Top slab, full block, bottom slab top, glass, stairs' flat back are allowed where `isFaceSturdy(UP)` is true. |
| **Cell** | Replaces air or a replaceable plant/snow layer only. A cell with **any fluid is refused** (not waterloggable, **[Foundry choice]**: rot is a camp mechanic, wet parts would need a TS2 water rule). Flowing water simply cannot enter the cell; if water would replace the block it is the ledger-gone path (below). |
| **Orientation** | `facing` = opposite of the placer's horizontal look (lid glyph toward the placer); Sims use `facing = south`. |
| **Breaking** | Hardness 0.2, any tool or hand, instabreak is **not** used (so a Sim has a short `Action`); sound = `minecraft:block.wool.*`. The loot table is **empty** (`data/foundry_settlements/loot_table/blocks/placed_part_*.json` = `{"type":"minecraft:block","pools":[]}`). The drop is made by the server: the `break_block` hook (already in lib.rs) for a player cancels the vanilla drop, removes the ledger row, and gives the part item **with its rot** (`World::give`/ground drop with the component, SDK gap M5; **creative-mode breaks drop nothing**, vanilla rule). **Breaking is also pick-up**: there is no separate right-click. A Sim picks it up with `Action::TakePart` (removes the block, row -> `Colonist.hand`). |
| **Support or block removed by anything else** (explosion, water, piston-less removal, `/setblock`, WorldEdit, support mined away) | There is no hook, so the **ledger pass** finds `block_at(pos)` != the row's block within <= 120 ticks and **drops the item at the position with the row's rot** (never lost, never reborn). If the position is solid/occupied the item spawns above it. |
| **Orphans** (a `placed_part_*` block with **no** ledger row: pasted by structure, creative `/setblock`, a piston that moved it) | The first time anything reads it (Jade, break, the 120-tick scan of blocks within 16 of a player) it is adopted as **`rot = 1.0` Rotten**, `owner = None`, **[Foundry choice]** (unknown history = spoiled; a creative player who wants fresh parts uses `/give`). |
| **Pistons** | Block JSON `push_reaction: "block"`: pistons **cannot push or pull** it (immovable, like obsidian), slime/honey do not drag it. If the SDK's block JSON has no such field (**SDK gap M6**), the workaround is the orphan rule above (a pushed block becomes a rotten orphan and its old row's item drops). |
| **Hoppers, droppers, dispensers, minecarts, comparators** | The block is **not a container**, so no hopper pulls from it. A dispenser/dropper facing its cell can place nothing (cell occupied). A hopper above/below does nothing. Item *entities* of parts are handled in section 6. |
| **Redstone** | No signal, no comparator output (not a container). |
| **Fire / explosions** | Not flammable (flammability 0); blast resistance 0.5, so explosions destroy it -> ledger-gone path drops the item. |
| **Light, tick** | None; random ticks off (the ledger pass drives everything, no per-block entity). |
| **Colony** | Colony land rules (`entity_place`/`break_block` ownership) apply as for any block: only the owner and admitted players place/break within a claim. Sims place only inside the camp radius. |

**Sim handling.** `Colonist.hand: Option<HeldPart { item, hp, rot, stamp }>` (`#[serde(default)]`) holds **one** part; it is **not** a container: `Cargo::add`/`World::put`/`Counts` reject part ids. A Sim carries a part in the hand while its **normal cargo** carries other things. New jobs (Work::Haul):
* `JobKey::Chill { from: PartSource, to: Pos }` replaces TS3's container-to-container `Chill`: `PartSource = Block(pos) | Floor(pos) | Hand(colonist)`; `to` = a **free cell in a freezer room** (sturdy top below, no fluid, nothing there) **or the cell above an active ice box**. Pick `to` nearest to `from`; at most 4 jobs in flight; a placed part not in a freezer (rate > 0) and a free freezer cell exist -> plan the job (checked each social pass). At `to`: `Action::PlacePart` = `World::set_block` (`facing = south`), row `PlacedPart{...}` written with `owner = None`, the `hand` cleared.
* `Action::TakePart { pos }` for the first step (removes block and row, fills the hand; refused when the hand is full).
* No freezer cell: the TS3 "No freezer" complaint now reads "No freezer space": raised when a loose part exists and **no free freezer cell** exists (see "Rows that change").
Surgery output (BP2): the doctor's hand receives the removed part; if the hand is full the part is placed on the nearest sturdy floor cell beside the bed and a `Chill` job is planned. A Sim never puts a part into a stockpile container. The B-downed `colonist_died` drop (hand part) becomes an item drop at the Sim's feet with its `rot`.

### 6. No container, enforced on the server
**A. Rules that are ours (everything the mod itself moves):**
1. `perish::is_loose_part(item)` is rejected by `World::put` (engine `world.rs`), `Camp::accepts` (core), `Cargo::add`, the stockpile classifier (`rt.stockpiles` never lists a part as stock) and the ledger `put_new/put` (TS2). They return `Reason::Refused("part_no_container")`; `Camp::stock()/available()` never count parts.
2. **Migration on load** (`state::load`): every tracked container (stockpiles, ice boxes) is read once; any natural part found is **evicted**: placed as a block on the nearest free sturdy cell above/around the container (rot from the TS2 lot, `rot = lot.rot`), else dropped as an item. Logged once. Old saves with `Cargo` part stacks do the same at the Sim's feet.

**B. Vanilla paths the mod does not own** (a player's shift-click or drag into a chest/barrel/shulker/ender chest/hopper/dropper/dispenser/furnace slot, a hopper or dropper chain, a villager or Sim trade/gift slot, item frames, armor stands, bundles, a composter, `/item replace`, creative inventory, JEI-style move or transfer handlers). **Hooks the mod has today** (`lib.rs`): `level_tick_pre`, `entity_place`, `break_block`, `player_container_close`, `entity_join_level`, `living_death`, `living_damage_*`, `server_stopped`, `client_tick_post`, `client_resources_reloaded`, the client screen hooks, `register_setting` (GORE). **There is no hook that can veto an insertion or read a menu's slots**, so until the Missing APIs below exist the guard is a **sweeper** (`engine/parts_guard.rs`, new):
* **When**: (a) on `player_container_close` (the closed menu's container, or, if the event carries no position, every container block within 8 blocks of the player), (b) every **10 ticks** for each online player that has a container screen open (reading `player_container_close`'s companion "menu open" state, else a 6-block scan), (c) every **20 ticks** for hoppers/droppers/dispensers within 16 blocks of an online player (`find_block` scan with a cached position list refreshed every 200 ticks), (d) every 20 ticks for **dropped item entities** of part ids within 16 blocks: if the cell below is a hopper/container, or the item has lain 100 ticks and a sturdy-topped free cell is under it, the entity is **placed as a block there** (rot kept); otherwise it stays an item entity (rot settles lazily, section 2).
* **What**: `World::container(pos)` read (existing), strip any `is_loose_part` stack with `World::take` (existing), return it to the nearest online player's inventory (SDK M3) or drop it at the player's feet (SDK M5), and send the actionbar line `message.foundry_settlements.part_no_container`. The stack keeps its component, so **no rot is lost or gained** by the attempt.
* **Known gap until M1**: a part can sit in a container for up to 10 ticks (hopper cooldown is 8) and in a hopper chain it can hop once before the sweep. Documented, not hidden: the owner's "blocked server-side" is only fully met by Missing API M1; the sweeper is the truthful substitute and the spec's acceptance (PC test P4) measures the residue.
* **M1 closed** (2026-12-07, sunrise#8293, pin 846e8b1944): `menu_slot_rules`, `inventory_move_item` (hoppers and droppers), `compost_item` and `player_item_frame_change` refuse a part at the insert. The periodic sweeper is gone; `container_opened` still takes out a part that got in by a way no hook sees (older save, command, another mod's pipe). The sweeper text above and test 23 are history.
* Client-side hint (does not count as enforcement): the tooltip line `part_no_container` (below) tells the player before they try.

### 7. What happens when a part spoils (Rotten)
* **The item and block stay**, `rot` keeps counting but is clamped to `1.0` for the condition; it is the **same item id** with condition `Rotten` (BP2 `condition()`), the tooltip shows red "Rotten", the block `stage = rotten` (dark olive lid in OFF look; green-brown raw tint in ON, section 8). Rationale: nothing disappears (the player must dispose of it, which is the colony-sim stink problem), no new item/block ids, BP2 `rotten_install_refused` and the Operations page already treat `Rotten`.
* **Usable for nothing**: install refused (BP2), not sellable (trade value 0), not accepted by recipes. Disposal: break the block/drop the item and **burn it** (fire/lava destroys item entities), **bury** it in a grave, or **cremate** it (a rotten loose part is accepted by the B-corpses-2 crematorium and grave pickup as a "remains" item: **new row**, the grave planner treats `is_loose_part && Rotten` like a mob corpse of size 0.1).
* **Smell and mood** (reusing `core/stink.rs` from B-corpses-2): a placed or held **Rotten** part is a stink source of **strength 0.25** of an undead corpse (`StinkSource { pos, strength: 0.25 }` appended in the same pass); Sims within the stink radius get the same "Rot stink" thoughts (-10 raw / -16 awful / -6 lingering, doubled by the x2 scale), scaled by strength through the existing concentration model. Stale (not yet rotten) parts give nothing. A Sim **holding** a Rotten part also gets "Carrying rotten remains" raw -3, 0.5 day (**[Foundry choice]**; the same room-mood hook, `thought.foundry_settlements.carrying_rot`). No lung rot from a single part (the B-corpses-2 exposure rules apply only through the shared concentration, strength 0.25).
* Beauty: a placed part block counts `-10` beauty and `-2` cleanliness while **Rotten**, `0` otherwise (RM3-wiring `PRESETS` rows, **[Foundry choice]**). A Fresh/Stale part in a freezer room adds nothing.
* Particles (S5, optional): ON look only, green `minecraft:dust` smoke, 1 per 40 ticks; OFF none.

### 8. Looks: GORE OFF (the default for every client until the model override exists) and GORE ON
**GORE OFF = the sealed case.** The block is the ART-part-icons case drawn in 3D: two layers, **base 7 px high** at `[3,0,3]..[13,7,13]` and **lid 3 px** at `[2,7,2]..[14,10,14]` (1 px wider each side, 10/16 total), dark outline `#2a2018`, category colours exactly the ART table (organs sand/tan base `#B89A68` / lid `#D2B886`; limbs warm brown `#7A4F2E` / `#9A6A40` (jaw counted as limb, as ART); senses sage grey-green `#7F9480` / `#9CB09C`), the lid top face carries the **same 3x3 glyph** as the icon (heart, ring, U ...). No organs, no blood, no flesh, no red (`r > 150 && g < 70 && b < 70` is forbidden on every pixel, ART test 3 extended to these textures). Stage markers on the lid front (no text): fresh none; **stale** a 2-pixel amber stripe `#C8A040`; **rotten** the lid tinted olive `#6B6B2E` with a dark stripe. **Frozen** (`frozen = true`): a 1-pixel frost rim `#CFE8F5` on the lid edge and two frost speckles on the base, both modes.
**GORE ON = the raw part**, via the GORE-setting machinery (client-side, default ON). Because geometry cannot change by texture swap alone, **two tiers**:
* **Tier 1 (ships first, needs no new API)**: ON and OFF use the case model. ON is therefore **identical to OFF** for placed parts until Tier 2 exists (GORE-setting decision 1's recommendation: ship the clean look first, request the API). Not a regression: held parts are icons (clean in both modes).
* **Tier 2 (needs the client per-block model override, SDK gap S8 / M10)**: the ON model replaces the case per kind with a **cuboid cluster on a 1 px steel tray** (`[1,0,1]..[15,1,15]`, `#8A929B`), all within the same collision box (10/16): heart = two overlapping 5x5x6 lobes plus a 2x3 vessel stub; lung = two 4x8x6 lobes; kidney = one bent 3-box bean; liver = one 9x3x6 wedge; stomach = a 6x6x5 pouch plus tube; eye = a 5x5x5 ball with a 3x3 iris face; ear = a thin 4x5x1 curl on edge; jaw = a U of three 8x2x3 pieces with a row of 1px teeth; arm/leg = a 3x3x8 limb with a bone-white cut face, hand/foot = a 4x2x5 palm plus 4 finger strips, finger/toe = one 1x1x4 strip. Textures `textures/block/placed_part_<kind>_raw.png` 16x16 each, palette = GORE-setting's: flesh `#B4443C`, dark rim `#6E1414`, bone `#E8E0CC`, stain `#4A0C0C`; **kind variants**: liver `#7A2A2A`, lung `#D88A8A`, kidney `#8A3030`, stomach `#C07A6A`, eye white `#E8E8E8` + iris `#4A7FB0`, skin `#D8A890` on limbs. **Stage looks**: fresh as above; stale desaturate 35 % and a yellow-grey cast `#A89870`; rotten green-brown `#5E6A38` with darker spots. **Frozen** frost overlay `#CFE8F5`. The blockstate JSON `models` pick OFF models; Tier 2 registers the ON models through S8 keyed by `GoreMode`; if S8 is missing the shipped build keeps Tier 1.
Pure function, one place: `core/gore.rs` gains `pub fn part_block_look(mode: GoreMode, kind: Kind, stage: Stage, frozen: bool) -> &'static str` returning the model id `placed_part_<kind>_case|raw` + stage + frozen suffix (`_s1`, `_s2`, `_f`); OFF always `_case`.
**Assets** (generated by `tools/make_part_blocks.py`, procedural, no Higgsfield credits): 14 `blockstates/placed_part_<kind>.json` (24 states each), 14 x (case + 3 stage x 2 frost) models via parent `placed_part_case_base`/`_raw_base`, `textures/block/placed_part_<kind>_case.png` (14, 16x16: lid on top, base wrapped), the 14 `_raw.png` (Tier 2), 14 empty loot tables, lang entries, `mineable` none, NOTICE unchanged.

### 9. Text: tooltip and Jade
**Item tooltip** (client tooltip hook from BP2 `engine/part_item.rs`, lines appended after BP2's `Condition/Health`), formatter `part_items::spoil_text(ticks_left: u64) -> String`: `ticks_left >= 2400` -> `"{:.1} days"` (`ticks / 24000`), otherwise `"{} min"` with `ceil(ticks / 1200)` (min 1). Remaining = `(1 - rot) * life_ticks / rate`: for a held part at 4.0, a placed part at its rate; frozen/zero rate = no number. Keys (English):

| Key | English |
|---|---|
| `tooltip.foundry_settlements.spoil_in` | `Spoils in %s` |
| `tooltip.foundry_settlements.spoil_in_fast` | `Spoils in %s (carried: 4x faster)` |
| `tooltip.foundry_settlements.spoil_frozen` | `Frozen: does not spoil` |
| `tooltip.foundry_settlements.spoil_rotten` | `Rotten` |
| `tooltip.foundry_settlements.part_no_container` | `Cannot be stored in containers. Place it as a block, in a freezer.` |
| `tooltip.foundry_settlements.spoil_in_food` | `Spoils in %s` |
| `tooltip.foundry_settlements.spoil_cold_food` | `Kept fresh by the cold` |

Parts show `spoil_in_fast` while held and a freezer-room holder shows `spoil_frozen`; food shows `spoil_in_food` with `ticks_left = (1 - rot) * d * 24000 / (rate)` where rate includes `PLAYER_FOOD_MULT` (so the player sees 4x the Sim number), or `spoil_cold_food` when `rate == 0`. The line is red (`#FF5555`) under 0.1 day (2400 ticks).
**Warnings/chat** (also English):
`message.foundry_settlements.part_warn_half` = `Your %s is going stale. Get it into a freezer.`, `part_warn_late` = `Your %s is about to rot!`, `part_spoiled` = `Your %s has rotted.`, `food_spoiled` = `%s %s spoiled in your inventory.` (count, item name), `part_no_container` = `Body parts can't go in containers. Place them as blocks in a freezer.`, `part_cap` = `Too many placed body parts (%s).`
**Jade** on the placed block (through `Camp::block_lines`/a new `State::part_lines(pos)`; the provider already runs for every dimension-overworld block, camp or not, so the part lines are looked up in `State.parts` **before** the camp lookup):
* `message.foundry_settlements.jade_part` = `%s: spoils in %s` (part name, `spoil_text`)
* `message.foundry_settlements.jade_part_frozen` = `%s: frozen, does not spoil`
* `message.foundry_settlements.jade_part_rotten` = `%s: rotten`
* `message.foundry_settlements.jade_part_warm` = `Not in a freezer: spoiling` (second line when rate > 0)
* `message.foundry_settlements.jade_part_orphan` = `Unknown history: treated as rotten`
Sim lines in Jade (colonist provider): `message.foundry_settlements.jade_carrying_part` = `Carrying %s (%s)` (part, `spoil_text` or `frozen`).
German strings by the lang generator (lead pass). Block names: `block.foundry_settlements.placed_part_<kind>` = the item's name (`Heart` ...); Jade shows the item name.

## Missing APIs (each with the workaround that ships; the consuming session confirms the gap before any upload request, per the missing-APIs rules)
| # | Missing Sunrise API | Used for | Workaround shipped |
|---|---|---|---|
| **M1** | **Container-insert veto** event (slot click/shift-click/drag into a container menu, hopper/dropper/dispenser/minecart transfer, villager/item-frame/armor-stand/bundle/composter insert), cancelable, with the item stack and target | "no container", the real server-side block | Sweeper (section 6B): strips within 10 ticks, returns the item with its rot; the 10-tick residue is the only gap |
| **M2** | **Read menu slots** of a player's open container menu (+ `slot -> position`) | cheaper sweep, exact target | 6/8-block `World::container` scan of nearby containers |
| **M3** | **Player inventory read/write** (list stacks by slot, set a stack's data component, remove a stack, give) incl. components on stacks | the player pass for parts and food | `World::give` for gives; reading needs the API: **without it the player pass cannot run** (parts then spoil only as items on the ground via stamp; food spoil in player inventories is disabled and the rule `held_spoilage` is forced off with a log line) |
| **M4** | **Per-block data / block entity** for mod blocks (or reading/writing data keyed by position that saves with the chunk) | timer on the block | the camp-independent ledger `State.parts` + mirrored `stage`/`frozen` properties |
| **M5** | **Drop/spawn an item with components at a position** (B-downed `drop_items`, REVIEW 6 item 9), `break_block` drop override | drops with rot, ledger-gone path | `World::give` to the breaker; for the ledger-gone path no workaround: the part is not dropped but **the row's item is given to the owner if online** else spawned by `drop_items` when it exists (until then the part is lost, logged) |
| **M6** | **Block push reaction** (`push_reaction`) and `can_survive`/neighbor-update hook in mod block JSON | pistons, "support removed" | orphan rule (section 5) + the 120-tick ledger pass |
| **M7** | **Item-entity events**: pickup, hopper-suction, list of item entities in a radius, per-entity data | dropped parts, sweep (d) | place-or-leave rule (section 6B d) and the stamp-based lazy settle |
| **M8** | **Block properties read-back** (REVIEW 6 item 10) | read `stage`/`frozen` from the world | the ledger, not the world, is read |
| **M9** | **Client tooltip hook with the stack's component** | the spoil lines | BP2 already needs it (`engine/part_item.rs`); fallback: put the spoil text in the item's **lore** component on each settle (the server writes it with the component, one extra string per stack) |
| **M10** | **Client per-block model override** keyed by a client setting (S8, REVIEW 6 item 16) | gore ON model | Tier 1 (case for everyone) |
| **M11** | **Spawn particles** (S5) | rot particles | none, optional |
| **M12** | **Round-robin/online player list on the server** (`ServerHost::players()`) and `PlayerHost::position` | the player pass | the existing `host.entity(id)` path for the players the mod already tracks via hooks; a missing list limits the pass to players who have interacted since the last restart |

## Rows and specs that change (edits made by the implementing lane, not by this docs-only spec)
* **TS3-icebox**: section 4 is rewritten: rule 1 "Deposit" -> parts are **never** accepted by any container: `icebox::accepts(is_freezer, item)` returns `!is_loose_part(item)` (the `|| is_freezer` clause is removed for natural parts; corpses unchanged). Rule 2 `Chill` is replaced by the section 5 `Chill { from: PartSource, to: Pos }` (food moves into ice boxes stay as written). Rule 3 "surgery output" now goes to the hand then `Chill`. Rule 4 complaint text: "No freezer space for the remains of <item>" fires when a loose part exists and no free freezer cell (freezer-room floor cell or ice-box top) exists; key `message.foundry_settlements.no_freezer` stays. Section 4 `is_freezer` gains the cold shelf. Tests 8 and 9 change (below). The ice box block needs no change; its container still holds food, ice and **never** a part.
* **TS2-rot-ledger**: section 2 `take`/`put` "hauling takes no rot time" is replaced by section 4 here (carry time counts); `eat`, `advance` unchanged; test 9 `part_age_from_ledger` becomes "age from the placed row/stack", the `Storage::Container` use is gone; section 6 "Body parts only in freezers" is superseded by this spec (the predicate stays).
* **BP2-operations**: section 2 Install "item is in the stockpile or on the patient" -> a part **placed or in a hand** (`self.fetch` returns `PartSource`); install planning requires `Condition != Rotten` **and `rot <= 0.9`** (walk + 45 s operation at the held rate adds up to 0.07 of life; **[Foundry choice]**), so a fresh part is required; section "Operations" output "`give`n to the stockpile" -> hand/placed block; section "Data model" aging via `Camp::part_aging` and `Storage::{Open,Container,Cold}` is **replaced** by the TS4 passes (`body::Storage` and `tick_days` stay only for the unit tests); the item component gains `stamp`; tooltip gains the spoil lines; tests 7 `aging_rates_open_container_cold` -> replaced by TS4 tests 1-5.
* **B-corpses / B-corpses-2**: the crematorium and grave pickup accept a **Rotten loose part** as remains (new `JobKey` input kind, not a new job); `stink.rs` gets the `StinkSource` strength 0.25 entry; corpses and the TS2 predicate are unchanged; `ignore` flag unaffected.
* **GORE-setting**: table row "Part item icons" unchanged; **new row** "Placed part block": ON raw model (Tier 2) / OFF sealed case; decision 1's fallback applies (Tier 1).
* **ART-part-icons**: the 14 item icons stay the **same case** as the OFF block; ART test 3 (`no_gore_colours`) is extended to `placed_part_*_case.png`.
* **CFG-rules**: one key `heldspoil` and `max_placed_parts`.
* **FEATURES** (lead pass): row 77 reworded "body parts are carried and placed as blocks; freezer (room or ice box top) is the only place they keep; held parts rot 4x faster"; row 75 gains "food spoils in hands and player inventories (players 4x slower than Sims)"; new row **NEW-TS4** | Environment | Part blocks, held spoilage, no containers for parts, player and Sim food spoil | Todo.

## Merge order slot
`TS1-temperature` -> `TS1-comfort-health` -> `TS2-rot-ledger` -> `TS2-deterioration` -> `TS3-icebox` (step 6, unchanged) ... `BP2-operations` (step 7) -> **`TS4-part-blocks-held-spoilage`** -> `BN1-bench-research`. Reasons: needs TS3's `is_freezer`/`Chill`/ice box, BP2's component and `PartItem`, H2 requests (complaint), RM3-wiring beauty rows, CFG-rules; must precede B-corpses (step 9, crematorium and stink additions) and the apparel tail. `GORE-setting` and `ART-part-icons` may land any time before; Tier 2 waits for S8.

## Data model (additive)
```rust
// core/perish.rs
pub const HELD_PART_MULT: f32 = 4.0; pub const PART_ROT_DAYS: f32 = 4.0; pub const PLAYER_FOOD_MULT: f32 = 0.25; pub const WARN_HALF: f32 = 0.5; pub const WARN_LATE: f32 = 0.85;
pub fn is_loose_part(item: &str) -> bool;                       // 14 natural ids
pub enum Where { HeldPlayer, HeldSim, Placed }                  // ground items = HeldPlayer
pub struct PartCtx { pub w: Where, pub in_freezer_room: bool, pub room_c: Option<f32>, pub out_c: f32, pub on_cold_shelf: bool }
pub fn part_rate(c: &PartCtx) -> f32;
pub fn part_advance(rot: f32, rate: f32, dt: u64) -> f32;       // rot + rate*dt/(4*24000), not clamped (condition clamps)
pub fn food_rate_player(temp_c: f32, in_freezer_room: bool) -> f32;   // perish::rate(t) * 0.25
pub enum Stage { Fresh, Stale, Rotten } pub fn stage(rot: f32) -> Stage;
pub struct HeldPart { pub item: String, pub hp: f32, pub rot: f32, pub stamp: u64 }
pub struct PlacedPart { pub pos: Pos, pub item: String, pub hp: f32, pub rot: f32, pub last: u64, pub owner: Option<u128> }
// core/part_items.rs: spoil_text(ticks_left) -> String
// core/camp.rs: Colonist.hand: Option<HeldPart>; JobKey::Chill {from: PartSource, to: Pos}; Action::{TakePart, PlacePart}
// engine/state.rs: State.parts: Vec<PlacedPart> (saved key "parts"); engine/parts_guard.rs: the sweeper; engine/part_block.rs: place/break hooks
// engine/world.rs: World::put rejects is_loose_part
```
Save format: `parts` JSON byte array in the level attachment; older saves load an empty list; `Colonist.hand` `#[serde(default)]`.

## Owned files
New: `src/core/perish.rs` additions (the TS2 file; hunk marked TS4), `src/core/part_items.rs` (BP2's file; `spoil_text`, stage helpers, the one TS4 hunk), `src/core/tests/part_spoil_tests.rs`, `src/engine/part_block.rs`, `src/engine/parts_guard.rs`, `tools/make_part_blocks.py`, `assets/foundry_settlements/{blockstates,models/block,textures/block,loot_table}/placed_part_*`. Shared-file hunks (lane rule, own functions only): `camp.rs` (`hand`, `Chill`/`TakePart`/`PlacePart`, `accepts`, the three passes), `jobs.rs` (variant change), `engine/world.rs` (`put` rejection, `set_block`/`block_at` use), `engine/state.rs` (`parts` save/load, migration), `engine/mod.rs` (`mod part_block; mod parts_guard;`), `src/lib.rs` (`break_block`/`entity_place` branches for `placed_part_*`), `engine/jade.rs`, `core/gore.rs` (`part_block_look`), `core/rules.rs` (two keys), `items/part_*.json` (the `block` field, `max_stack_size`).

## Unit tests (`part_spoil_tests.rs`, VM, exact values)
1. `held_part_rate`: `part_rate{HeldPlayer, in_freezer_room=false, out_c=-20}` = 4.0; `HeldSim` at 35 C = 4.0; `in_freezer_room=true, room_c=-3` = 0.0; `HeldPlayer` in a 5 C room = 4.0.
2. `placed_part_rate`: outdoors -20 C -> 1.0; room 5 C -> 0.5; room 0.0 -> 0.0; room -2 -> 0.0; room 10 -> 1.0; on cold shelf -> 0.0.
3. `held_clock`: `part_advance(0, 4.0, 12000)` = 0.5 (Stale, `age_days` 2.0); `(0, 4.0, 20400)` = 0.85 (late warning); `(0, 4.0, 24000)` = 1.0 (Rotten); `(0, 0.0, 10_000_000)` = 0.
4. `placed_clock`: rate 1.0, 48000 ticks -> 0.5; 96000 -> 1.0.
5. `carry_then_freezer`: 6000 ticks held (rot 0.25) then 1_000_000 ticks placed frozen -> still 0.25; taken out and carried 12000 ticks -> 0.25 + 0.5 = 0.75.
6. `player_food_4x_sim`: bread (4 d) at 20 C: Sim `rot` after 96000 ticks = 1.0 (spoiled); player = 0.25; player spoils at **384000** ticks; raw beef (2 d) player spoils at 192000 ticks, Sim at 48000.
7. `player_food_cool_and_frozen`: bread at 5 C, player: rate 0.125, rot after 96000 = 0.125; in a freezer room (-4 C): rate 0.0; cold biome outdoors -8 C: 0.0.
8. `held_spoilage_rule_off`: `Rules.held_spoilage = false` -> player food rate 0.0; part rate unchanged (4.0).
9. `accepts_rule_no_container`: `World::put` of `part_heart` into a chest, a barrel, an ice box, a stockpile chest, a freezer-room chest -> `Refused("part_no_container")`; `bread` accepted; `bionic_arm` accepted; `Cargo::add(part_heart)` rejected; `hand` holds one, a second `take_part` refused.
10. `placement_rules`: cells: sturdy full block below -> ok; bottom-slab top -> ok; glass -> ok; fence -> refused; part block -> refused; hopper -> refused; click ceiling -> refused; side-click with sturdy cell below the neighbour -> placed in the neighbour; cell with water -> refused; air above a snow layer -> ok.
11. `block_shape_and_props`: collision/outline `[2,0,2]..[14,10,14]`, height 10/16 = 0.625 > 0.5 slab; 24 states per block, 14 blocks = 336 variants; `push_reaction = block`; waterlogged absent.
12. `ledger_break_and_gone`: break by a player gives the item with the row's `rot` (0.62 stays 0.62); a row whose block is air at the pass drops the item with `rot` and removes the row; creative break: no drop; orphan block adopted with `rot = 1.0` and `jade_part_orphan` line.
13. `stage_and_frozen_props`: `rot` 0.499 Fresh, 0.5 Stale, 0.999 Stale, 1.0 Rotten; `frozen == (rate == 0.0)`.
14. `login_stamp_and_drop_cap`: player offline 100000 ticks -> after login `rot` unchanged; dropped entity lifted after 50000 ticks adds only `min(50000, 6000) x 4 / 96000 = 0.25`.
15. `spoil_text`: 12000 -> `"0.5 days"`; 2400 -> `"0.1 days"`; 2399 -> `"2 min"`; 1 -> `"1 min"`; 19200 -> `"0.8 days"`; part at rot 0.2 held -> left 0.8 x 24000 = 19200 -> `"Spoils in 0.8 days (carried: 4x faster)"`.
16. `food_component_rounding`: written `rot` 0.004 -> 0.00, 0.006 -> 0.01; two stacks with equal rounded rot merge.
17. `jade_lines`: stale placed heart at rate 1, rot 0.5 -> `"Heart: spoils in 2.0 days"` + `"Not in a freezer: spoiling"`; frozen -> `"Heart: frozen, does not spoil"`; rotten -> `"Heart: rotten"`.
18. `rotten_part_effects`: install refused (`Rotten`); stink source strength 0.25 added at `rot >= 1.0` and not at 0.99; beauty -10 and cleanliness -2 only when Rotten; Sim hand thought -3 raw only when Rotten.
19. `chill_job`: a placed part in an unheated room and a free freezer cell 12 blocks away -> one `Chill`, `to` is a cell with a sturdy top; with no free cell -> no job and the complaint exactly once per 24000 ticks; the cell above an active ice box counts, a dry ice box does not.
20. `migration`: a stockpile chest loaded with 2 `part_heart` and 5 bread -> the hearts are placed/dropped (rot from the lot), the chest keeps the bread.
21. `gore_look`: `part_block_look(Off, heart, any, any)` = `placed_part_heart_case...`; `On` returns the same id in Tier 1 and `placed_part_heart_raw...` once `tier2` is enabled; `no_gore_colours` over the 14 case textures.
22. `save_roundtrip`: `State.parts` and `Colonist.hand` round-trip; an old save loads empty.
23. `sweeper_returns_stack`: a stack with `rot 0.4` found in a chest is removed, returned to the nearest player with `rot 0.4` unchanged and the actionbar line sent (mock `World`).

## PC test steps (for the tester; script `the PC test script`, mode `parts`; clock debug: `/foundry rot set <scale>` x1000 is **not** used here, real ticks via `/time`-free waiting is too slow, so use `/foundry parts age <n> <rot>` debug command that sets the held/placed rot)
**P0 (SDK gate)**: `/give @s foundry_settlements:part_heart`; right-click the top of a stone block. The part block appears (12x12, ~10/16 high). If it does not place, record the item-definition fallback (`entity_place`) before P1.
**P1 placement**: place on stone, on a bottom slab, on glass (ok); try on a fence, on another part, on a hopper, on water, on a ceiling (refused). Walk into it: you must jump (0.625). Jade shows `Heart: spoils in 4.0 days` and `Not in a freezer: spoiling`. Screenshots `evidence/pp1-place.png`, `-jade.png`.
**P2 held clock**: `/give` a heart, tooltip shows `Spoils in 1.0 days (carried: 4x faster)`; `/foundry parts age held 0.5` -> `Stale`, the half warning appears; `/foundry parts age held 0.85` -> `part_warn_late`; run to 1.0 -> `Rotten`, chat `Your Heart has rotted.`; screenshot the three tooltips.
**P3 freezer**: build a 4x4 roofed room, `/foundry temp set <room> -6` (TS1 debug) or the ice box test: stand inside the freezer room holding the heart -> tooltip reads `Frozen: does not spoil`, `rot` stops; leave -> resumes. Place it in the room: Jade `frozen`, block shows the frost rim. Place it on an ice box with ice: frozen; remove the ice (`left = 0`): rate returns to 1.
**P4 no container (the acceptance of the sweeper)**: shift-click the heart into a chest, a barrel, a shulker box, a hopper, a dropper, a dispenser, a furnace slot, an ender chest; drag with the mouse; use a hopper chain below a chest; use JEI's recipe-transfer and, if the build has it, the item-move cheat. Pass = the part is back in the player inventory (or at the feet) within 10 ticks of the move, with the same `rot`, chat/actionbar `Body parts can't go in containers...`; **record the longest time a part stayed inside** (expected <= 10 ticks) in the report.
**P5 block interactions**: sticky piston and normal piston push attempts (immovable, or the orphan fallback: block becomes rotten orphan and the old row's item drops); TNT next to it (item dropped with rot); mine the support away (item dropped within 120 ticks with the same rot); water bucket over it (cannot enter); break by hand (item with rot); break in creative (no drop); `/setblock` an orphan `placed_part_heart` and read Jade: `Unknown history: treated as rotten`.
**P6 Sims**: with a hospital bill, remove a kidney from a prisoner: the doctor's hand holds it (Jade colonist line `Carrying Kidney (...)`), a `Chill` job places it in the freezer cell (or on the ice box top); with no freezer a `No freezer space` request appears once. Rot a part to `Rotten` in a Sim's hand: the `Carrying rotten remains` thought; place a Rotten part near two Sims: `Rot stink` in their thoughts (strength 0.25 scaled); a Fresh part adds nothing. A Sim never puts a part into a stockpile chest.
**P7 food**: `/give @s bread 16`: tooltip `Spoils in 16.0 days` (player) vs a Sim's carry (`/foundry rot` on a hauling Sim shows 4.0 days); `/foundry parts age food bread 0.99`: the stack vanishes after the next pass with `16 Bread spoiled in your inventory.` (16 = count); stand in the freezer room: tooltip `Kept fresh by the cold`; `/foundry config heldspoil off`: the player's food stops spoiling.
**P8 gore looks**: both modes (Options > Mods > Foundry Settlements > Gore): Tier 1 shows the sealed case in both (screenshot the three stages and the frozen rim, `evidence/pp8-off.png`); with Tier 2 available the ON raw look per kind. No red pixel >= (150,70,70) in any OFF screenshot of the block.
**P9 restart**: place a part, save and reload: Jade clock unchanged (placed row); hold a part, log off 5 minutes, log in: `rot` unchanged.

## Dependencies
TS1-temperature (`temp_at`, room `t_c`), TS2-rot-ledger (`perish`), TS3-icebox (ice box, `is_freezer`), BP2-operations (item component, `PartItem`, install), RC4-medical (hospital flow, `choose_medicine`), RM3-wiring (beauty/cleanliness rows), CFG-rules, GORE-setting and ART-part-icons (looks), B-corpses-2 (`stink.rs`, crematorium). SDK: see Missing APIs; **the implementing lane runs P0 and P4 first** and reports which of M1-M12 are really missing.
