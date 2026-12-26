# FILTH: filth, tracking-in and cleaning (the colony sim model)

Owner order: **"add colony-sim wiki "Filth" so blood dirt ash rubble etc needs to be cleaned"**.
Written 2026-12-07 against main `3e594840` (RAIDS R0 merged), re-checked at `ca438437` (FIRE F1 merged), Sunrise pin `814d486a73389a36d02a4e5b1e04e43edd13a439`.
Reviewed 2026-12-07 (`FILTH.review.md`); the lead's decisions are in section 12.
Rows: proposals NEW-FILTH-1..6 (section 11). Companions: `FIRE.md`, `RAIDS.md`, `GORE-setting.md`, `CFG-rules.md`.

## 0. Sources, and what exists today

Marks: **[wiki]** read on the colony-sim wiki (Filth, Cleanliness, Food_poisoning, Infection) on 2026-12-07; **[game]** the colony sim behaviour as recalled, not re-read, treat as tunable; **[chosen]** Foundry's own value. Numbers without a mark are [chosen].

Time: one Minecraft day (24000 ticks) is one the colony sim day; a the colony sim work tick is 0.4 Foundry ticks (`thoughts::RW_TICKS`).

| Exists | Where | Change |
|---|---|---|
| Decal blocks `blood`, `vomit`, `filth` (template `minecraft:snow`, no collision, replaceable, no drops) | `beauty::FILTH_BLOCKS`, `tools/make_decals.py` | one block with `kind` and `level` (section 2) |
| `World::spill`, `spill_cell` | `core/mod.rs`, `engine/world.rs` | replaced by `add_filth` |
| 6 drips per bleed (`DRIPS_MAX`) | `camp.rs::drip_blood` | cap removed; thickness |
| Vomit decal | `poison.rs::poison_pass` | thickness |
| `Work::Clean`, `JobKey::Tidy`, `is_litter`, `clean_rank`, 30 ticks a decal | `chores.rs` | new ranks and times (section 6) |
| Room cleanliness = sum of cell values / floor cells | `rooms.rs::build` | the colony sim values and labels |
| Kitchen poisoning roll | `poison.rs::p_kitchen` | the colony sim curve |
| Surgery infection by room | `surgery.rs::room_infect_factor` | kept; also used for tending |

The `filth` decal is placed by nothing today (only commands and tests). **MineColonies has no cleaner job or hut** (checked: every `Job*.java` in the reference source), so cleaning stays Foundry's `Work::Clean` column. No new hut. The graveyard's Undertaker keeps using that column.

## 1. Decisions

1. **One block, one filth per cell.** `foundry_settlements:filth[kind, level=1..5]`. Never entities, never a world-wide list. The colony sim allows several filth types on a tile; here the worse one wins (section 2.2).
2. **Filth only inside colony claims.** Nothing outside a claim is ever dirtied. One exception: FIRE's burn-out ash and rubble are written wherever FIRE burns a block (claims, their 8-block rim, loaded faction sites), as `FIRE.md` says.
3. **Cleanliness and beauty count once per filth block, never times thickness** (as the colony sim counts each filth item once). Thickness is how long it takes to clean and how it looks.
4. Rubble slows colonists and players. The wiki says filth never does; this is the task's order [chosen].

## 2. Types

### 2.1 Table

Beauty, cleanliness, work, days and rain are [wiki] for the colony-sim row named. Work is per thickness level; Foundry ticks = work x 0.4.

| `kind` | the colony sim row | Beauty indoor / outdoor | Clean | Work (ticks) per level | Max level | Days to vanish | Rain washes |
|---|---|---|---|---|---|---|---|
| `dirt` | Dirt | -15 / -5 | -5 | 35 (14) | 5 | 45-50 | yes |
| `sand` | Sand | -15 / -5 | -5 | 35 (14) | 5 | 45-50 | no |
| `blood` (colonists, players' victims, animals, raiders) | Blood | -30 / -9 | -10 | 70 (28) | 5 | 35-40 | yes |
| `insect_blood` | Bugblood | -40 / -12 | -15 | 80 (32) | 5 | 35-40 | yes |
| `vomit` | Vomit | -40 / -12 | -15 | 70 (28) | 5 | 35-40 | yes |
| `ash` | Ash | -12 / -4 | -15 | 70 (28) | 5 | 10-15 | no |
| `rubble` (building) | Building rubble | -15 / -5 | -5 | 35 (14) | 5 | 45-50 | no |
| `rock_rubble` | Rock rubble | -15 / -5 | -5 | 35 (14) | 5 | 45-50 | no |
| `slime` | Slime | -25 / -8 | -5 | 70 (28) | 5 | 35-40 | yes |
| `animal_filth` | Animal filth | -15 / -5 | -5 | 35 (14) | 5 | 45-50 | yes |
| `bile` (corpse bile, rot fluid) | Corpse bile | -50 / -15 | -20 | 80 (32) | 5 | 35-40 | yes |
| `fuel` | Fuel puddle | -10 / -3 | -15 | 70 (28) | **1** [wiki] | 35-40 | yes |
| `trash` (rotted food, broken items) | Trash | -15 / -5 | -5 | 35 (14) | 5 | 45-50 | no |

Max level 5 is [game]; the wiki names only the one-level exceptions.

### 2.2 `core/filth.rs`

```rust
pub enum Kind { Dirt, Sand, Blood, InsectBlood, Vomit, Ash, Rubble, RockRubble, Slime, AnimalFilth, Bile, Fuel, Trash }
pub struct Def { key, beauty: f32, beauty_out: f32, clean: f32, work: u32, max: u8, days: f32, rain: bool }
pub fn stack(old: Option<(Kind, u8)>, new: Kind, n: u8) -> Stacked   // Set(kind, level) | Full | Weaker
```
* Same kind: `level = min(max, level + n)`; already at max: `Full`.
* Other kind, new one has **lower** cleanliness: it replaces, `level = min(new.max, max(old level, n))`.
* Other kind, equal or better: `Weaker`.
* `Camp::add_filth(w, at, kind, n)`: in the claim only (FIRE's burn-out has its own entry, `core::filth::burnt(w, at, kind)`, same stacking, no claim test); tries `at`, then (on `Weaker`, or `Full` for any source but a bleeding colonist) the 8 neighbours in `spill_cell` order; none fits: dropped. A bleeding colonist standing still makes one 5-level pool.
* A new cell needs plain air over a sturdy block that is not a hazard. Plants, water and other replaceable blocks are never overwritten.

**Core ids.** The engine reads the block as the pseudo id `foundry_settlements:filth_<kind>` (as rotten placed parts already do), so `is_filth_block`, room scans and litter stay string based. The mapping must come **before** `reads_as_air` in `engine/world.rs::block`: the block is replaceable, so an id `is_filth_block` does not know reads as air. `is_filth_block` accepts every `filth_<kind>` plus the old `blood`, `vomit` and `filth` ids; `cleanliness_of` and the beauty table gain the pseudo ids (section 2.1 values) in the same slice. Job and Jade lines name the kind with `filth.foundry_settlements.<kind>`, never `short(id)`. `World` gains `filth_at(pos) -> Option<(Kind, u8)>` and `set_filth(pos, Option<(Kind, u8)>) -> Result` with default bodies; `spill` stays only for the corpse block.

**Block and art.** `data/.../sunrise/block/filth.json` declares `state_properties` `kind` (enum, `dirt` first so old `filth` blocks load as dirt) and `level` (enum "1".."5"), `random_ticks: true`. With the snow template's `layers` that is 13 x 5 x 8 = 520 states; `layers` stays 1 and is not used (snow's own `layers` would block pathfinding at 5). `tools/make_filth.py` replaces `make_decals.py`: 13 colours x 5 coverages (level 1 about 20% of the face, level 5 about 85%), drawn by script, no outside art; rubble and trash use chunky pixels instead of blobs. Blockstate: 65 variants (`layers` ignored), random y rotation. Names (Jade/F3): `block.foundry_settlements.filth` plus `filth.foundry_settlements.<kind>` in en_us and de_de.

**Old saves.** `blood` and `vomit` stay registered. A camp or room scan that finds one converts it to `filth[kind=blood|vomit, level=1]` (under the write cap; they do not random-tick, so there is no other path). They are never placed again.

## 3. Sources

All writes go through `add_filth` and its caps (section 9).

### 3.1 Tracked in (dirt and sand)
Each colonist has a runtime `soil: (Kind, u8)` load, 0..8, not saved. Sampled when its block cell changed, at most every 10 ticks, staggered. A pick-up adds 1.

| Floor under the feet | Effect |
|---|---|
| `grass_block`, `dirt`, `coarse_dirt`, `rooted_dirt`, `podzol`, `mycelium`, `moss_block`, `farmland`, `dirt_path`, `gravel`, `clay` | pick up dirt: p 0.25 |
| `mud` | p 0.5 |
| `sand`, `red_sand` | p 0.25, load becomes sand |
| `snow_block`, or a snow layer in the feet cell | p 0.12, dirt |
| Anything else solid (planks, brick, stone, wool, mod floors) | drop: p 0.08, one level, load -1 |

* **Wet:** rain at the cell, or rained in the last 6000 ticks on open ground: pick-up p x2 for dirt-class floors (not sand).
* Open sky over the receiving floor: drop p x0.3 (paths stay mostly clean; rain does the rest).
* Sterile tile: drop p x0.5 (section 6.3).
* `filth_tracking_percent` scales both pick-up and drop.
* The floors in the pick-up rows never receive tracked filth.
* "Rained in the last 6000 ticks" is a runtime `Camp` field set from `World::weather`.
* Result: a loaded colonist leaves about one level of dirt per 12 samples on a built floor (a walking colonist covers about 2 cells per sample). More traffic, more dirt. Players do not track.

### 3.2 Animals
Farm animals in the claim (the rancher's list; at most 16 sampled per pass, round robin), every 200 ticks: on a non-natural floor, roll `animal_filth` at their cell. Expected levels per animal-day: cow, horse, donkey 8; pig, sheep, goat 5; chicken, rabbit 2 [chosen; the colony sim's Filth Rate is far higher for large animals]. Animals do not also track soil by 3.1 (one source per animal keeps it cheap).

### 3.3 Blood, vomit, bile, slime
| Source | Rule |
|---|---|
| Bleeding colonist | every 40 ticks while `bleed_rate() > 0`: p = clamp(percent per day / 50, 0.1, 1.0), where percent per day = `bleed_rate() x 2400` (as `/foundry body` shows it), 1 level under the feet. No cap per bleed. A clotted or tended wound stops it |
| Animal hunted, slaughtered or killed in the claim | blood 2 |
| Spider, cave spider, silverfish, endermite, bee killed in the claim | insect_blood 2 |
| Slime or magma cube killed in the claim (small size excluded) | slime 2 |
| Zombie-type or humanoid hostile killed in the claim, not a raid raider (section 3.4) | blood 2; skeletons and creepers none |
| Food poisoning vomit (existing roll) | vomit 2 |
| Infection severity >= 0.5 | vomit 2, mean once a day [chosen; ILL-illness-stub may add more] |
| Rotting corpse (corpse stage Rotting only) | every 1000 ticks: p 0.08, bile 1 on one fixed neighbour cell (about 5 levels over the stage) |
| Rotten food destroyed by the perish pass; a tool or garment that breaks | trash 1 beside the container or the colonist; at most 1 per container per pass |

### 3.4 Rubble, ash, fuel
| Source | Rule | Needs |
|---|---|---|
| A miner digs stone-class rock | p 0.2, rock_rubble 1 in the dug cell | - |
| A builder removes a block (remove or repair clearing; not a plant, filth or other replaceable block) | p 0.25, rubble 1 | - |
| Explosion in the claim (`explosion_detonate`) | rubble 2 on at most 8 of the broken floor cells | - |
| Block burnt out (`FireEvent`) | ash 1 where the block below is solid, 50% (FIRE section 5). In a hut's footprint, 1 burnt-out cell in 8 leaves rubble 1 instead | FIRE F5 |
| Raider breaks a door or block | rubble 3 at that cell | RAIDS R3 |
| Colonist or raider hit in a raid | blood 1, p 0.35 per hit on a raider (colonists use the drip) | RAIDS R4 |
| Raider death | blood 3 | RAIDS R4 |
| Torch-carrying raider dies | fuel 1 | RAIDS `core/raid_fire.rs` + R4 |

**FIRE seam (`FIRE.md` is updated with this spec):** ash is a `kind` of the filth block, there is no `ash` block. F5 calls `core::filth::burnt(.., Ash, 1)` (beauty -12 from the wiki) and owns no ash assets, so **FIRE F5 depends on FL1**. Burn-out writes count under FIRE's 8 block writes per tick, not the filth cap. `filth_fuel` is flam 2.0 [wiki 200%], HP 30; every other kind and `sterile_tile` are 0. A burning fuel puddle is removed when it burns out. FIRE F1 is in the tree: FL1 gives `core/fire_materials.rs::foundry` the `filth_fuel` and other `filth_*` arms and drops its `ash` arm; FL6 adds `sterile_tile`.

## 4. Effects

### 4.1 Cleanliness and beauty
* Room cleanliness stays `sum / floor cells`. Filth cells add the table's `clean`. Floors [wiki]: sterile tile +0.6, iron/gold/copper floors and quartz/smooth +0.2, other built floors and natural stone 0, soil, sand, gravel -1, mud -2.
* Existing non-filth values: cobweb becomes -5 (it is filth); corpse -3 and rotten part -2 stay.
* Labels [wiki], replacing today's: >= 0.4 Sterile, >= -0.05 Clean, >= -0.4 Slightly dirty, >= -1.1 Dirty, else Very dirty. Lang keys renamed to match.
* Beauty: indoor value in rooms, outdoor value in `area_beauty` for cells outside every room.
* **Live update:** `add_filth` and cleaning apply the difference to the room's cached `cleanliness`, `beauty`, `impressiveness` and `filth` count (`rooms::adjust`), no rescan. The next full scan recomputes the same numbers.

### 4.2 Food poisoning (kitchen)
`p_kitchen(c) = clamp((-2 - c) / 3, 0, 1) x 0.05` indoors: 0 at -2 or cleaner, 2.5% at -3.5, 5% at -5 and below. Outdoors 2% (unchanged). The cook-skill roll follows only if this one misses (unchanged).
[wiki] gives `(cleanliness + 2) x 0.05 / 3` capped 0..5% and also says cleanliness above -2 gives no chance; the two only agree with the sign flipped, which is used.

`/foundry filth kitchen` shows this roll only, not the cook's (a level 1 cook still has its own 5%).

Example: a 12-cell kitchen with 4 vomit cells: c = -60 / 12 = -5, 5%. A clean plank kitchen: 0%. A dirt-floor kitchen (-1): 0% from this roll.

### 4.3 Infection and surgery
* Surgery already reads room cleanliness (`clean_factor`, `room_infect_factor`); filth now moves it. `room_infect_factor` becomes piecewise linear through (-5, 1.0), (0, 0.5), (0.6, 0.32), clamped [wiki points 50% and 32%; the dirty end is chosen].
* **Tending:** the injury gains `tend_room: Option<f32>` (serde default None). The first tending of an injury that has None stores that factor for the patient's room (outdoors 1.0). At the infection roll: `infect_p x tend multiplier x tend_room.unwrap_or(1.0)` [game]. Camp hits keep passing 1.0 at injury time (as today), so the room is counted once. Surgery cuts already count the room when made: `add_infection_check` sets `Some(1.0)`, so tending them changes nothing. So a wound tended in a clean hospital halves the chance; a filthy one does not help.

### 4.4 Mood
No new thought. Filth lowers impressiveness (room thoughts, `room_mood.rs` bands) and area beauty (beauty need).

### 4.5 Movement
* `rubble` and `rock_rubble` in the feet cell: levels 1-2 speed x0.85, levels 3-5 x0.7 [chosen]. The same numbers for colonists and players; other mobs are not slowed.
* **Not** the `block_speed_factor` part: that hook gets only the state, so it can neither tell a player from a mob nor read the player rule.
* Server only, in `level_tick`, every 5 ticks, for each online player and each colonist: set or remove one **transient** `movement_speed` modifier `foundry_settlements:rubble` (multiply total, -0.15 or -0.3) with `living_replace_attribute_modifier` / `living_remove_attribute_modifier`, only when the wanted value changed. The attribute syncs to the client, so the client trusts nothing of its own. (A client's field of view narrows a little, as with any slowness.)
* Players: only while `rubble_slows_players` is true (section 7); turning it off removes the modifier at the next pass. Colonists are always slowed.

### 4.6 Weathering
Server `random_tick` on the filth block (on average once per 1365 ticks per block at `random_tick_speed` 3). **Always set `handled`**: the snow template's own tick would melt the decal in light.
* **Sheltered** = inside a room or a finished building of a camp (a lock-free box snapshot, like FIRE's). Sheltered filth never goes away by itself.
* Not sheltered, `is_raining_at`, kind washes: lose 1 level per random tick (a 5-level pool: about 6 minutes).
* Not sheltered otherwise (outdoors or a mine): remove the whole filth with p = 1365 / (mean days x 24000), mean days = middle of the table's range.
* `random_tick_speed` 0 stops weathering. `filth_weathering = false` too.

## 5. Gore setting

Gameplay is identical in both modes. Only `blood`, `insect_blood` and `bile` change look. Vomit (as `GORE-setting.md` test 6 has it) and every other kind look the same in both.

**Correction to the order's "as today":** today every client sees the same **red** blood texture. `core::gore::decal_sprite` is tested but nothing calls it (waits on sunrise#8281, per-client block models). So grey stains in OFF are new work:
* The three kinds use a greyscale texture each (own pattern) with `tintindex 0`.
* A `BlockTintSource` (registered with `register_block_tint_sources`) returns the kind's colour when a client static `GORE_ON` is true, else `#7A7570`. The static starts false (grey) and is set when `gore_client.rs` first reads the setting and on `setting_changed`. (`GORE-setting.md` section 3 rules tinting out because the source gets no `Host`; a static answers that.)
* Remesh: `setting_changed` gets no client host, so it bumps the existing epoch; the next client tick calls `set_section_dirty` for the loaded sections around the player.
* Probe first (FL5): grey with gore OFF, red with ON, flipped without a restart.
* **Fallback if the probe fails:** everyone sees grey stains. Ship a separate grey texture per kind (blood, insect blood and bile each keep their own pattern and lightness so they can be told apart), no tint; sunrise#8281 stays on the list.

`decal_sprite` is replaced by `decal_tint(mode, kind) -> u32`, and `GORE-setting.md` test 6 becomes its test (FL5).

## 6. Cleaning

### 6.1 Who, where, order
Colonists with the Clean priority on (default on), as today.
**Home area** (#897, `core/areas.rs`) = 8 blocks round the settlement's heart and 4 round buildings, building sites, rooms, stockpiles, farms and stations, plus what players paint, less what they erase. Players can stop it from growing. Restricted zones are never entered.

| Rank | Where |
|---|---|
| 0 | Hospital (it is also the operating room) |
| 1 | Kitchen |
| 2 | Dining room |
| 3 | Bedroom, barracks, prison cell and barracks |
| 4 | Every other room (halls, workshops, stores) |
| 5 | Home area outside rooms |

Nothing outside the home area is cleaned.

Ranks 0-4 are `urgent` (as today's room filth). Within a rank: nearest to the camp centre on the board, then the cleaner takes the nearest to itself. Outside the claim: never. Board size 12 filth jobs. Cobwebs and snow litter keep working (`rt.litter`), at ranks by place.

### 6.2 Time
One level at a time: `ticks = work x 0.4 x floor factor / work speed`, then `level - 1`; the block goes at 0. So 5-level blood = 5 x 28 = 140 ticks at base speed; the picture thins as they work. The cleaner stays until the cell is clean. Clean XP once per level. Interrupted: the remaining level stays. A player breaking the block removes it at once, any level.

Floor factor: sterile tile 0.5, metal floor 0.75 [chosen; wiki only says these clean faster], else 1.0.

### 6.3 Sterile tiles
* Research `foundry/sterile_tiles` "Sterile Tiles": parent `foundry/medicine`, requires `foundry/masonry`, cost 32 `minecraft:quartz`.
* Block `sterile_tile` (full block, white tile, scripted art, drops itself): cleanliness +0.6, tracking drops x0.5, cleaning time x0.5.
* Recipe (shaped, `[" Q ","QCQ"," Q "]`, Q quartz block, C clay ball) -> 8 tiles. A plain 2x2 of quartz blocks is vanilla's quartz bricks, so it can't be used.
* **Research-gated** (as the colony sim's Sterile materials): `prepare_item_craft` empties a `sterile_tile` result unless the crafting player belongs to a colony that has the research. The hook uses `try_with_state`; held, it empties the result (fails closed). `crafter_craft` is listen-only, so a vanilla Crafter is a known gap (section 12).
* Builders never lay tiles by themselves; blueprints are unchanged, players place them.

### 6.4 Finding filth
`Camp.filth: FilthIndex`: `BTreeMap<(i32, i32) /*chunk*/, Vec<Pos>>`, at most **64 positions per chunk and 2048 per camp**, saved (`serde(default)`). Filled by `add_filth` and by the existing camp scan (which also adopts commands' and old decals). The block is the truth: an entry whose block is gone is dropped when read. At a cap, stale entries of that chunk are dropped first; if it is still full, no new filth cell appears there, only thickening. The planner ranks the indexed positions (a room lookup, no block read), then reads blocks only until its 12 jobs are verified, so the order holds across the whole claim.

## 7. Settings and commands

`Rules` fields (serde default; `KEYS` grows by 4, merge with the other specs' blocks; shown read-only in the Settings tab):

| Key | Type | Default | Meaning |
|---|---|---|---|
| `filth` | bool | true | off: no new filth (existing stays and is cleaned) |
| `filth_tracking_percent` | int 0..500 | 100 | tracked-in and animal filth |
| `filth_weathering` | bool | true | section 4.6 |
| `rubble_slows_players` | bool | true | off: rubble slows colonists only (section 4.5); same penalty for both when on |

Commands (all `Command::op(.., 2)`; every argument is required, so no usage has two optional ones):
`/foundry filth` (counts by kind, this room's cleanliness and label), `/foundry filth kitchen` (room cleanliness and the batch chance in percent), `/foundry filth add <kind:word> <level:integer(1,5)>` (at the player's feet), `/foundry filth fill <kind:word>` (every free floor cell of this room, level 1, at most 64, written at once and applied to the room's stats), `/foundry filth clear` (this room, or 8 blocks outdoors), `/foundry filth weather` (one weathering step on filth within 8 blocks).

UI: the existing rooms window and Jade show the label and filth count. Jade on a filth block: kind and thickness. No chest menu. Every new line (block, kind and item names, labels, job lines, command replies, rule labels, the research name and blurb) is in en_us **and** de_de.

## 8. Faction sites

Faction colonies have no tracked filth and no cleaners: no tracking, animals, deaths, jobs or index there. Only FIRE's ash and rubble appear (bounded by FIRE's 8 block writes per tick); they weather where open to the sky. The same holds for FIRE's rim outside a claim.

## 9. Performance and SDK

| Bound | Value |
|---|---|
| New filth writes (`add_filth`, old-decal conversion) | 8 per tick per world; queue 64, then dropped. Cleaning and weathering removals are never queued or dropped |
| Tracking | colonists sampled on cell change, at most every 10 ticks, staggered; 2 drops per camp per tick |
| Animals | 16 per camp per 200-tick pass |
| Cells | one filth per cell; 64 per chunk, 2048 per camp |
| Hook queues | deaths 64 and explosions 16 (8 cells each), their own queues, one entry per cell |
| Rubble speed | one block read per player and colonist every 5 ticks |
| Weathering | vanilla random ticks only; the hook does one snapshot lookup and one write |
| Scans | none new |

### 9.1 Hooks and the state lock
The state mutex is not re-entrant. FL1 adds these rows to the table in `engine/reentry_tests.rs`:
* `living_death` of an animal or monster (a hunter's kill fires it **under** the state): never locks; pushes to the filth death queue, drained in `level_tick` (claim test there). Not `state::defer`: its 256 slots also carry hut placements, which a mob farm must not crowd out.
* `explosion_detonate`: the same, own queue; the drain runs after the blocks are gone.
* `random_tick`: never locks; reads the sheltered box snapshot and writes one block.
* `prepare_item_craft`: `try_with_state`, fails closed.
* The speed modifier writes in `level_tick` fire none of this mod's hooks.

All filth is decided and written on the server. The client only tints.

**SDK at the pin (read from source, no blocking gap):** mod blocks may declare `state_properties` (boolean/enum, 2^20 total states) and `random_ticks` (`docs/modding/src/how-to/content-mods.md`); hooks `random_tick` (server, `handled`), `explosion_detonate`, `prepare_item_craft`, `register_block_tint_sources`; `LevelWriteHost::set_block`, `remove_block`, `set_block_property`; `living_replace_attribute_modifier`, `living_remove_attribute_modifier`; `set_section_dirty`; `is_raining_at`, `can_see_sky`.
**Unproven until run (FL1/FL5/FL6 probes):** that a block with the snow template accepts the extra properties; that `remove_block` works from the `random_tick` writer (the hook's doc names only `set_block_property`; fallback: queue the removal for `level_tick`); the tint probe in section 5; that an emptied `prepare_item_craft` result also stops a shift-click.

## 10. Slices

Order: **FL1 -> {FL2, FL3, FL4, FL5} -> FL6 -> FL7**; FL8 when FIRE and RAIDS land. FL1 adds every shared interface with stubs; shared files get a marked `// FILTH-FLn` block per slice.

| # | Slice | Files | Unit tests | PC proof |
|---|---|---|---|---|
| FL1 | Model, block, index, config, commands | new `core/filth.rs`, `core/filth_sources.rs` (stub), `core/tests/filth_tests.rs`, `engine/filth.rs` (commands, stubs), `tools/make_filth.py`, block data/assets, lang; `core/mod.rs`, `engine/world.rs`, `beauty.rs` (`is_filth_block`, the table values), `camp.rs` (`FilthIndex`, `add_filth`), `rules.rs` (4 keys), `engine/commands.rs`, `reentry_tests.rs`, `fire_materials.rs`; updates the tests that pin the old decals (`spill_tests`, `wiring_tests`, `beauty_tests`) | thickness stacking (same kind to 5, `Full`, worse replaces, weaker moves aside, fuel max 1); every kind's table row; per-chunk and per-camp caps; index prunes stale entries and survives save; claim only, `burnt` anywhere; write cap; old `blood`/`vomit` convert; pseudo id never reads as air; every kind has textures, variants and both lang names; config bounds | `/foundry filth add` each kind at levels 1 and 5: screenshots; reload keeps kind and level |
| FL2 | Sources | `core/filth_sources.rs`, tests; `camp.rs` (drip, tracking sample), `poison.rs`, `corpses.rs`, `perish.rs`, `construction.rs`, `lib.rs` (death, explosion queues) | tracking with a seeded RNG (grass -> plank gives 1 level per about 12 plank samples while loaded; wet x2; open sky x0.3; sterile x0.5; percent 0 gives none); pick-up floors never receive; animal rate per day; drip grows a pool past 6 and stops when clotted; vomit 2; bile only while Rotting; a death under the held state is queued, not locked | a bleeding colonist leaves a thick pool; a mined block leaves rock rubble |
| FL3 | Effects | `beauty.rs` (labels, floors), `rooms.rs` (`adjust`), `poison.rs`, `surgery.rs`, `body.rs` (`tend_room`), `room_info.rs`, speed pass in `engine/filth.rs`; updates `poison_tests`, `surgery_tests`, `room_info_tests` | cleanliness average and label boundaries; `adjust` equals a full rescan; `p_kitchen` at -2, -3.5, -5, -10, outdoors; infect factor at -5, 0, 0.6; tend room multiplies once, never on a surgery cut; old save tends at 1.0; speed factor by kind and level; player rule off clears players only | `/foundry filth fill vomit` in a kitchen raises `/foundry filth kitchen` from 0% to 5%; walking over rubble is slower, and not slower with `rubble_slows_players false` |
| FL4 | Cleaning | `chores.rs`, `jobs.rs`, `camp.rs` (stage action), tests `cleaning_tests.rs` | priority order across all 6 ranks; home area edges; restricted never; time = work x 0.4 x floor / speed per level; partial clean stays | filth in a hospital, a kitchen and outside is cleaned in that order |
| FL5 | Weathering and look | `engine/filth.rs` (random tick, snapshot), `engine/gore_client.rs`, `gore.rs` + tests, `guide_pages.rs` | sheltered never weathers; rain takes a level from washing kinds only; decay probability per kind; `decal_tint`: only the three body kinds change, OFF grey; gameplay equal in both modes | level 1 filth, then `/foundry filth weather` in rain: outdoor blood goes, outdoor ash and indoor blood stay; gore OFF shows grey stains, ON red |
| FL6 | Sterile tiles | `research_tree.rs`, block data/assets, recipe, `lib.rs` (`prepare_item_craft`), `fire_materials.rs` | research gate (member with, member without, outsider, state held); +0.6 cleanliness; drop and time factors; recipe differs from every vanilla quartz recipe | without research the grid gives nothing (click and shift-click), with it 8 tiles; a tiled room reads Sterile |
| FL7 | Final PC proof | `the PC test script` step `filth` | - | below |
| FL8 | FIRE/RAIDS seams (**depends on FIRE F5 and RAIDS `raid_fire`, R3, R4**) | `core/fire_aftermath.rs`, `core/raid_move.rs`, `core/raid_fate.rs` | burnt block leaves ash 50%; fuel burns; door break leaves rubble 3; raider death blood 3, once | after a fire and a raid: ash, rubble and blood lie there and get cleaned |

**FL7 PC proof** (one run, at most 10 minutes; day, `advance_time` false, peaceful, player healed, clear weather). Setup: flat grass, `/foundry found`, 4 recruits, every one `/foundry priority <name> clean 0`, `/foundry config filth_tracking_percent 500`. One **finished** cook's hut (`/foundry build cook_hut ...` then `/foundry debug complete`: rooms are only found inside a camp building, so a hand-built hut is no room; its 5x5 plank floor has 3x3 inside). Then `/fill` grass around the outside up to floor level, so the door opens onto grass. Assert `/foundry rooms` lists it as a kitchen before going on.
1. `/foundry move <name> <pos>` each colonist outside, then inside, three rounds. Within 3 minutes `/foundry filth` counts dirt on the planks. Shot `filth-01-dirt`.
2. `/foundry release <name>` all, `filth_tracking_percent 0` (so cleaners add none), `priority <name> clean 1`: the dirt count in the hut reaches 0. Shots `filth-02-cleaning`, `filth-03-clean`.
3. Cleaning 0 again. Standing in the hut, `/foundry filth kitchen` reads 0%. `/foundry filth fill vomit`: it reads 5% and "Very dirty". Shot `filth-04-kitchen`.
4. Cleaning 1: the kitchen is cleaned and reads 0% again.

## 11. FEATURES rows (proposal; the lead numbers them, FEATURES.md not edited here)

| # | Area | Feature | Status |
|---|---|---|---|
| NEW-FILTH-1 | Filth | the colony sim filth types with thickness 1-5, beauty and cleanliness, one block per cell | Todo |
| NEW-FILTH-2 | Filth | Sources: tracked-in dirt and sand, animals, blood, vomit, bile, trash, rubble; ash and raid filth from FIRE/RAIDS | Todo |
| NEW-FILTH-3 | Filth | Effects: room cleanliness and beauty, kitchen food poisoning, infection and surgery, rubble slows, outdoor weathering and rain | Todo |
| NEW-FILTH-4 | Work | Cleaning by room priority in the home area, time by thickness | Todo |
| NEW-FILTH-5 | Research | Sterile tiles | Todo |
| NEW-FILTH-6 | UI | Gore-aware stains, config keys, debug commands | Todo |

## 12. Decisions (lead, 2026-12-07) and what is still open

1. Beauty and cleanliness do not scale with thickness: counted per filth block.
2. Rubble slows players as well as colonists, with the same penalty; players have their own key `rubble_slows_players`, default on.
3. If gore OFF tinting fails, everyone sees grey stains, with a separate grey texture per kind.
4. Builders never lay sterile tiles by themselves.
5. The sterile tile recipe is research-gated.
6. Faction colonies have no tracked filth and no cleaners.
7. Filth appears only inside a colony claim, except FIRE's ash and rubble (as `FIRE.md`).

Open (default in force): a vanilla Crafter can still make sterile tiles without the research, because `crafter_craft` can only listen. Default: accept it.
