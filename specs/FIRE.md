# FIRE: fire spread, firefighting and burns (the colony sim model on Minecraft blocks)

Owner order: **"Fire spread should be a big thing on this mod."** Written 2026-12-07 against main `2e728a6b`, Sunrise pin `814d486a73389a36d02a4e5b1e04e43edd13a439`.
Rows: proposals NEW-FIRE-1..7 (section 14). Companion: `specs/RAIDS.md` (another lane; it owns raider fire and calls `ignite_at`), `GORE-setting.md`, `B-7-mental-breaks.md`, `BP1-infection.md`.

## 0. Value sources, and what exists today

Marks used below:
* **[wiki]** read on the colony-sim wiki/wiki/Fire or /Flammability on 2026-12-07. Both pages warn that their flame mechanics may be outdated since a 2024 update.
* **[game]** the colony sim's `Fire.cs` constants **as recalled, not re-read from a source for this spec**. Treat as tunable.
* **[chosen]** Foundry's own value.

Time: a Foundry tick is 0.4 the colony sim ticks' worth (`thoughts::RW_TICKS`). The colony sim's 150-tick fire step is **60 Foundry ticks (3 s)**, called one **pass** below.

Already in the tree (build on it, don't duplicate):
| Exists | Where | Change |
|---|---|---|
| `Work::Firefight` column, priority 1 by default, a Firefighter hut | `core/mod.rs`, `blueprint.rs` | kept |
| `JobKey::Extinguish`: breaks a `minecraft:fire` block in 5 ticks | `chores.rs`, `jobs.rs` | replaced by beating (section 7) |
| Fire blocks found by the camp scan (radius 16, y +-4) in `rt.fires` | `camp.rs::scan` | only *adopts* unknown fires into records |
| `Damage::Burn`: no bleeding, 30% infection base; `in_fire`/`on_fire`/`lava`/`lightning_bolt`/`campfire` map to it | `body.rs`, `infection.rs` | no change needed |
| `Trait::Pyromaniac`, `BreakKind::FireStarting` (only for pyromaniacs), `World::ignite` | `traits.rs`, `mind.rs`, `engine/world.rs` | arson goes through the fire records (section 4) |

So the Burn injury type and the Pyromaniac trait are **not** missing.

## 1. Decision: Foundry-managed records, vanilla fire blocks as the picture

**Chosen: records.** Inside a colony's claim (a square of chunks, `claims.rs`) plus an 8-block rim [chosen], and inside loaded faction colonies (below) (together the **managed area**, Overworld only), each fire is a Foundry record on the **burning fuel block** (position, size, fuel HP, cause). A vanilla `minecraft:fire` block in an adjacent air cell, plus particles and sound, shows it. Vanilla's own spread and burn-away are cancelled there. Outside the managed area vanilla fire is untouched.

Why not vanilla fire plus a tick hook:
* Vanilla's flammability table has no beds, chests, barrels, doors, ladders or most furniture, so a colony hut would barely burn.
* Vanilla fire has no size, no containers, no beating, and its age rules put it out at random.
* A fire block cannot stand "on" a chest or bed reliably, so the fire must not *be* the block.
* Vanilla still gives us the picture, the damage to players and animals, and the ignition sources, so nothing is lost.

SDK hooks used (all present at the pin):
* `block_ignite(dimension, player, pos, cause, cancel)`: fire about to be placed. At the pin only four paths call it: a **dispenser's** flint and steel, lightning, lava and fire spread. A player's flint and steel or fire charge and a fireball's impact do **not** (the hook's own doc says otherwise); adoption below covers them. In the managed area: queue an ignition for the flammable neighbour with the highest value; vanilla's block stays as the visual. No flammable neighbour, or an infiniburn block below (netherrack): ignore.
* `block_spread(kind == "fire", from, to, canceled)` and `block_burn(pos, cancel)`: cancel when `from` or `to` is managed. A spread **into** the area from outside is cancelled and queued as a spark at `to` (`ignite_at` picks the flammable block at or beside it), so wildfire can reach a colony.
* **Adoption:** when `from` is managed, also queue `from`. `level_tick` makes a record for any vanilla fire there that has none and has a flammable neighbour. This catches player-lit fire, fireballs, other mods and fire older than the claim, wherever the camp scan (radius 16) doesn't reach. A player's flint and steel or fire charge is also read from the `right_click_block` hook (the target is checked next tick), so it lights at once.
* **Going out:** a Foundry spark that picks a flammable block **outside** the managed area sets a vanilla fire block beside it and keeps no record; vanilla takes over there. `fire_spread = false` stops this too.
* **TNT:** vanilla priming by fire is cancelled with the burn, so `ignite_at` on `minecraft:tnt` replaces it with a primed TNT entity (not when `arson` is off and the cause is arson or raiders).
* A mod's own `set_block` of fire fires no `block_ignite`; Foundry's own ignitions create the record directly.

**Game rule: respected, not overridden.** 26.3 has no `doFireTick`; its rule is `minecraft:fire_spread_radius_around_player` (default 128, `-1` everywhere, `0` never). A record advances (grows, sparks, burns fuel) only while a non-spectator player is within that radius, as vanilla's fire tick does. With `0`, fires stand still, still hurt, and can still be put out. Read it with `host.game_rule`.

The hooks are hot ("answer fast"): they read a lock-free snapshot of managed chunk squares and rims (rebuilt when claims change) and push to a bounded queue (256, one entry per position) drained in `level_tick`. Where two rims overlap, the nearer heart owns the fire; one block never has two records. No camp lock inside a hook.

### 1.1 Faction colonies

A loaded colony site of `FACTIONS-EVO.md` counts as a claim for fire, so faction towns burn in raids and under player attack, and their NPCs fight the fire. Footprint: the site's built pieces plus the 8-block rim, only while the site is active (its §5.6). Therefore `FireBook`, `ignite_at` and the pass take a **fire area** (a footprint plus a book), not a `Camp`: a camp is one kind, a site the other. Sites have no hut repair, no stored goods rules and no research. NPC firefighting is beating only (nearest fire, 2 NPCs at most [chosen]), added with FACTIONS-EVO's presence slice S3. Wiring: see F2 in section 13.

## 2. Flammability

Numbers without a source mark in this document are [chosen]. `flam` is the colony sim's factor: 0 never burns; it scales growth, ignition chance and catching. `HP` is the block's fuel: how long it burns [chosen; wood tuned near the colony sim's 3 minutes per wooden wall].

| Class | Blocks (match) | flam | HP | Burn time at full size |
|---|---|---|---|---|
| Hay/thatch | `hay_block`, `dried_kelp_block`, `bamboo_mosaic*` | 1.5 [chosen] | 60 | ~1 min |
| Wool | `#minecraft:wool` | 1.7 [wiki] | 45 | ~50 s |
| Carpet, banner | `#minecraft:wool_carpets`, `#banners` | 1.5 [chosen] | 20 | ~20 s |
| Beds | `#minecraft:beds` | 1.2 [wiki cloth] | 60 | ~1 min |
| Planks and parts | `#planks`, wooden `#slabs/#stairs/#fences/#fence_gates` | 1.0 [wiki/game wood] | 90 | ~1.7 min |
| Logs | `#logs_that_burn` | 0.7 [chosen: slow] | 180 | ~3 min |
| Doors and fittings | `#wooden_doors`, `#wooden_trapdoors`, `#all_signs`, ladder, scaffolding | 1.0 | 50 | ~1 min |
| Furniture | `crafting_table`, `bookshelf`, `lectern`, `loom`, `composter`, `cartography_table`, `fletching_table` | 1.0 | 60 | ~1 min |
| Containers | `chest`, `trapped_chest`, `barrel`, `beehive`, `bee_nest` | 0.8 [chosen] | 90 | ~1.7 min |
| Leaves, vines | `#leaves`, vine | 1.2 [chosen] | 15 | ~15 s |
| Plants | `#flowers`, short/tall grass, fern, crops dry (age 7) | 1.0 | 6 | ~6 s |
| Charcoal/coal blocks | `coal_block`, charcoal blocks | 0.6 [chosen] | 300 | ~5 min |
| Never | stone, cobble, brick, deepslate, concrete, terracotta, mud brick, metal blocks, glass, dirt, sand, gravel, nether woods (`#minecraft:non_flammable_wood`), anything waterlogged | 0 [wiki stone 0] | - | - |

Deviation: the colony sim lets steel walls burn (0.4 [wiki]). The owner's order says metal doesn't burn, so metal is 0.

Foundry blocks (`foundry_settlements:`):
| Block | flam / HP |
|---|---|
| `shingles` | 1.0 / 60 |
| `timber_frame` | 0.8 / 120 |
| `chair`, `dining_table`, `chess_table`, `billiards_table`, `poker_table`, `game_of_ur_board`, `horseshoe_pin`, `sculptors_table`, `food_trough`, `prisoner_cot` | 1.0 / 60 |
| `corpse`, `placed_part_*` | 0.7 [wiki pawn] / 40 |
| `ice_box` | 0.3 / 90 [chosen] |
| `sculpture_*` | by its material: wood 1.0, cloth 1.2, else 0 |
| Walls, floors, fences, chairs and dining tables of `steel`, `plasteel`, `uranium`, `jade`, `gold`; `silver_chair`, `silver_dining_table` | 0 (the material row's `flammability`, shipped as 0: blocks of gold and other metals do not burn in raid fires, as in vanilla) |
| `town_hall`, every `hut_*`, `fireplace`, `fabrication_bench`, `grave`, `named_grave`, `hoopstone_ring`, `blood`, `vomit`, `sterile_tile`, `filth` (every `kind`, ash included, except fuel) | 0 (a burnt hut block would delete the colony's building) |
| `filth` with `kind=fuel` (read as `filth_fuel`, `FILTH.md`) | 2.0 / 30 [wiki flam 200%]; removed when it burns out |

Resolution order (`fire_materials::of(id, tags, odds)`):
1. Block tags `#foundry_settlements:fireproof`, then `#foundry_settlements:fire/<class>` (data files; packs and other mods can add blocks).
2. The table above by id and vanilla tag.
3. Unknown block: `level.fire_odds` (vanilla table, data map, other mods): `(0,0)` -> 0; burn >= 60 -> 1.5 / 40; burn >= 20 -> 1.0 / 90; else 0.7 / 180.
4. Waterlogged or touching water -> 0.

Foundry also answers `fire_odds` for **its own** blocks only (shingles and furniture `(30, 20)`, timber frame `(5, 20)`), so vanilla fire outside colonies treats them sensibly.

### 2.1 Stored items

A burning container (or a stockpile container) damages its contents: each pass one random flammable stack loses `ceil(4 x item_flam)` items [chosen]. When the container burns out, the rest of the flammable items are destroyed and the others drop.

| Item class | item flam |
|---|---|
| Hay, wheat, seeds, dried kelp | 1.5 |
| Wool, carpet, cloth garments, banners | 1.2 [wiki cloth] |
| Wood items, sticks, bowls, wooden tools, beds, boats, paper, books | 1.0 |
| Leather and leather armour | 1.0 [wiki] |
| Coal, charcoal | 1.0 |
| Food (any food item), medicine, body parts | 0.7 [chosen] |
| Metal, stone, gems, glass, bionics, nether wood, netherite | 0 |

Item tags: `#foundry_settlements:fire/{tinder,cloth,wood,organic}`. TNT items in a burning container are destroyed without exploding. Dropped item entities burn by vanilla's own rules. Player inventories are never touched. Quality, rot and wear ledger rows of destroyed items are dropped with them.

## 3. The fire model

```rust
#[derive(Clone, Serialize, Deserialize)]
pub struct Fire { pub at: Pos, pub size: f32, pub hp: f32, pub flam: f32, pub cause: Cause, pub next: u64, pub visual: Option<Pos> }
pub struct FireBook { pub fires: Vec<Fire>, pub foamed: Vec<(Pos, u64)>, pub burned: BTreeMap<u32 /*workplace*/, u32>, pub incidents: Vec<Incident>, pub burns: BTreeMap<u32 /*colonist*/, f32> }
```
`Camp.fires: FireBook` (`#[serde(default)]`; old saves load with none). `Colonist.burning: Option<Attached { size: f32, next: u64 }>` is saved the same way. After a load, overdue passes are served under the per-tick cap (no catch-up of missed time). An unloaded cell reads as nothing: no water, no rain, and a spark into it is dropped. A disbanded camp drops its records; the vanilla fire blocks stay and burn as vanilla.

Constants: `MIN_SIZE 0.1`, `MAX_SIZE 1.75`, `SPREAD_SIZE 1.0`, `GROWTH 0.00055 x 150 = 0.0825 per pass` [game].

One pass of one fire:
1. Frozen (unloaded, or no player in the game-rule radius): reschedule, nothing else.
2. Fuel block gone or changed: the fire is out.
3. Water in any of the 6 neighbours: out, with the hiss.
4. Wet (rain or snow falling on the cell above or beside the fuel; fires under a roof or on an inside face are **not** wet and keep burning; snow = the level is precipitating, the cell sees the sky and the biome is cold): `size -= 0.30` rain, `-0.20` snow [chosen]; no growth, no spark. Below 0.1: out. The colony sim's own is much weaker (4% per step for -0.1 [game]) and leans on forced rain; in Minecraft the player expects rain to win. A full fire dies in about 18 s.
5. Else `size = min(1.75, size + 0.0825 x flam)`.
6. `hp -= round_random(clamp(0.0125 + 0.0036 x size, 0.0125, 0.05) x 150)` [game] (2 to 3 per pass). `hp <= 0`: the block burns out (section 5).
7. `size >= 1.0`: one spark (the game's interval is `max(150 - 40 x (size - 1), 75)` the colony sim ticks, which is one per pass) [game].

Spark:
* **Near (80%)** [game]: one of the 26 neighbours, weighted up 2, level 1, down 0.5 [chosen: flames climb].
* **Jump (20%)** [game]: a cell 2 blocks away level or up [wiki: embers travel up to two tiles], 3 only downwind in strong wind [chosen]. Needs a clear line (air, plants, open doors).
* Ignites with `p = clamp(flam(target) x mult, 0, 1)`; a new fire has size 0.1 [game]. Non-flammable, already burning, foamed or protected targets: nothing.

So a plank wall lit at one block reaches spread size in about 33 s, then throws a spark every 3 s. Unfought and dry, a 7x7x5 plank hut (194 blocks) lit at one wall block is half alight after about 4 minutes, 90% after about 5.5 and gone after about 8.5 (a 300-run simulation of these numbers, calm, mild, review 2026-12-07). **As built (F1)** the hut is half alight at 4.2 minutes, 90% at 6.5 and gone at 9.8 (40 runs, unit test): the review's simulation left out the jump's clear line, which stops embers from jumping along a solid wall; without that rule the model gives 3.8 / 5.6 / 8.6. A 2-wide stone gap stops ordinary jumps [wiki: firebreaks 2 wide].

### 3.1 Weather, wind and dryness

`mult = (config percent / 100) x temp x dry x wind`. Temperature comes from `temperature::outdoor_c` (indoors: `Camp::temp_at`). All [chosen]; the colony sim's spread does not depend on wind or temperature.

| Factor | Value |
|---|---|
| temp | below 0 C: 0.6; 0 to 20: 1.0; 20 to 35: 1.25; above 35: 1.5 (also x1.25 growth above 35) |
| dry | biome without precipitation: 1.5; rained within the last 6000 ticks: 0.6; else 1.0 |
| wind (open sky only) | downwind `1 + w`, upwind `1 - 0.5w`, crosswind 1.0; jump chance `0.20 + 0.15w` |

Wind: Minecraft has none, so Foundry keeps a daily wind `w` in 0..1 and one of 8 directions, seeded from the world day (pure, no save). Drawn by smoke particle drift and shown by `/foundry fires`. Thunderstorms count as rain.

Fires end by: fuel used up, fuel block removed, water, rain or snow, beating, a bucket, foam.

## 4. Ignition sources

Every source calls `Camp::ignite_at(w, pos, size, Cause) -> bool` (finds the flammable block, honours caps, foam and config).

| Source | Rule |
|---|---|
| Hearths | checked once per game hour (1000 ticks) for each **lit** source already known (room thermal sources, plus campfires the camp scan sees; no new scan). With a flammable block directly above or beside: campfire/soul campfire `1.0% x flam`, fireplace `0.25% x flam` per hour [chosen: about 21% and 6% a day beside planks]. Stone all round: 0. Furnaces never. The room report and Jade say "Fire hazard". |
| Lightning, lava, vanilla fire, flint and steel, fire charges | `block_ignite`, spread-in, adoption and the right-click hook (section 1). No extra rolls. Vanilla lightning only makes fire on Normal or Hard. |
| Burning projectiles | `projectile_impact` on a managed block: an arrow that `is_on_fire`, or a small fireball, ignites with `p = 0.5 x flam` [chosen]. |
| Raiders: fire arrows and torches | **Built by `specs/RAIDS.md`, not by this spec** (its §2.7: torch carriers and fire archers in `core/raid_fire.rs`, the pharaoh's burning arrows in R4). Fire only provides the entry point, `ignite_at(.., Cause::Raider)`, and the numbers (`core/fire.rs`, `fire::raider`) [chosen]: torch carriers (1 raider in 5, only from raid size 8) spend 40 ticks at a flammable wall per attempt, 35% success, size 0.2; burning arrows use the projectile row above. `ignite_at` refuses `Cause::Raider` when `arson` is off. |
| Pyromaniac mental break | the existing fire-starting spree (up to `FIRES_MAX` 8): pick a **flammable** block within 3 that is not in the hall's room (today it picks any standable air), then `ignite_at(.., Cause::Arson)`. |
| Pyromaniac outburst | besides mood breaks, mean time 50 days per pyromaniac (B-7's note of the colony sim's random fire-starting) [game/B-7], through the same break. |
| Cooking accident | when a cook loads a station: `p = 0.05% + 0.75% x (10 - level) / 9` [chosen]: 0.8% at level 1, 0.05% at 10. A flammable neighbour of the station ignites (size 0.1); with none, a puff of smoke and the meal's input is lost. |

Pyromaniacs never do firefighting work (the colony sim: incapable of it) [game].

`arson = false` stops: pyromaniac spree and outburst (the break leaves the candidate list), raider torches and fire arrows. Accidents and nature stay.

## 5. Damage to blocks and buildings

When fuel HP reaches 0:
* The block is removed without drops; both halves of beds, doors and tall plants go. Attached blocks pop by vanilla neighbour updates.
* Minecraft has no burnt variants, so a full block leaves ash 50% of the time where the block below is solid [chosen]. Ash is `kind=ash` of the one filth block (`FILTH.md`), written with `core::filth::burnt`: replaceable, cleanable, beauty -12 [wiki]. It appears wherever a Foundry record burns out, the rim and faction sites included. In a hut's footprint 1 burnt-out cell in 8 leaves `rubble` filth instead.
* Logs and coal blocks drop 1 charcoal at 25% [chosen].
* Containers: section 2.1. A burnt bed frees its claim. A burnt corpse is gone (its memorial stays).

**Huts.** Each burnt block that was part of a workplace blueprint counts in `burned[workplace]`. Repair is `REPAIR.md`'s: it records every lost building block as a ghost and orders only those, never a whole-blueprint `Camp::repair`, and it holds repair work while a fire burns nearby. Player-built blocks are not restored.

**Report.** Fires are counted by **incident**: a new record joins the oldest incident with a burning record within 8 blocks [chosen], else starts its own. When an incident's last record is gone: "The fire is out: %s blocks and %s stored items lost." with only its own losses, and a chronicle entry. Silent: an incident with no record in the claim (rim only), and one that took nothing of the colony's (no building block, no container) and whose records are all lava, lightning or adopted fire on natural growth more than 6 blocks from any building or stockpile, such as cave lava under the claim. Such fires are still run and fought as any other.

## 6. Burns and burning colonists

Colonists' vanilla `in_fire` and `on_fire` hits are cancelled in `living_incoming_damage` (lava, campfire and fireballs stay vanilla) and noted as a "touch" (once per colonist per 20 ticks). Foundry owns the burning, so it lands on the body sheet at the colony sim's rate and not at vanilla's. Players and animals keep vanilla.

* **Catching:** on a touch, `p = 0.7 [wiki pawn flammability] x min(fire size, 1)` per pass; else a contact burn of 2. A touch with no record there (lava, a Flame arrow, fire outside the area) counts as size 0.5.
* **Attached fire:** size 0.2, grows `0.0825 x 0.7` per pass. Entity shows flames (`set_remaining_fire_ticks(100)` each pass). Fire-immune entities (`entity_fire_immune`) never catch.
* **Damage:** 6 body points per pass (2 per second [wiki]), as two `Damage::Burn` injuries of 3 on outside parts by coverage, through the usual armour rule. Body points, not scaled by `DAMAGE_SCALE`.
* **Panic:** the colonist drops the task. Each pass 25% [chosen; the colony sim rolls 10% per step but rethinks more often] to **drop and roll** (60 ticks, then out [game: 150 ticks]); otherwise runs to a random spot within 10 blocks, preferring water within 12.
* Out by: rolling, water (the game clears the fire ticks: read `fire_ticks == 0`), rain (`-0.30` per pass), a helper beating them, foam.
* Downed colonists cannot roll: helpers are the only way.

Burn injuries: **no bleeding** (`Damage::Burn.bleed_rate() == 0`, so coagulation never applies), infection base 30% (BP1, already in), they add pain, are tended like any wound, and big ones scar. Body tab already says "burn". Death by fire uses the normal death path (corpse, memorial, death thoughts, cause "burned").

## 7. Firefighting

**Who:** colonists with the Firefight priority on, not downed, not prisoners, not in a break, not pyromaniacs, adults only.

**Alarm response:** the colony's first fire starts an *incident*. Priority 1 and 2 drop their task at once (including sleepers within 48 blocks); 3 and 4 finish the current stage. Between fires the column behaves as any other.

**Targets**, only in the managed area; natural fuel only if within 6 blocks of a building or stockpile (the colony sim fights fires in the home area). Score `weight x size / (1 + distance / 16)`:

| What burns | Weight [chosen] |
|---|---|
| A colonist | 10 |
| A room with a downed or sleeping colonist | 6 |
| A hut or home | 4 |
| A stockpile container | 4 |
| Other built blocks | 2 |
| Plants near buildings | 1 |

Fighters per fire: 1, or 2 from size 1.0. Stand on a standable cell with no fire, within 3 blocks sideways and 4 up (higher needs a bucket, range 5) [chosen].

**Beating** (replaces the instant block break): each blow takes `32 x 0.01 = 0.32` size [game], one blow per 20 ticks [chosen]; below 0.1 the fire and its visual are removed. The block stays; damage to unburnt blocks is not kept (a relight starts at full HP).

**Water buckets:** used on fires of size >= 1.0 when a filled bucket is in stock, or water or a fire barrel is within 24 blocks. A throw (40 ticks) takes 1.0 from the target and 0.5 from fires next to it [chosen]; the empty bucket is refilled.

**Firefighter hut** workers beat every 14 ticks and carry a bucket [chosen].

**Infernos:** a cluster (fires within 2 blocks of each other) of total size >= 15 [chosen] is an inferno. Fighters take only its edge fires (at most 2 burning neighbours), never stand within 2 blocks of 3 or more fires, and chat says "The fire is too big, pull back and cut it off." A fighter who catches fire or takes 20 body points of burns in this incident stops.

Foundry never picks a burning cell as a stand or wander spot; routes between spots are the engine's, which already avoids fire blocks (a mod can't mark fuel blocked); sleepers and patients in a burning room are woken, and haulers rescue downed ones first (existing rescue job, made urgent).

**Alarm (MineColonies-style).** No new block: every **known** `minecraft:bell` (found by the camp scan, or part of the town hall's or a Firefighter hut's blueprint; no new scan) sounds every 100 ticks during an incident (`play_sound`). Chat to colony members: "Fire at %s, %s!" (nearest building and direction), at most once per 600 ticks; "inferno" and the all-clear report as above. Ringing a bell by hand during an incident (`bell_ring` hook, `player` set) also calls priority 3 and 4.

## 8. Fire safety research (`foundry` branch)

| Node | Parent / requires | Effect [all chosen unless marked] |
|---|---|---|
| `foundry/fire_watch` | - | beating 25% faster; hearth accidents halved; cooking accidents halved |
| `foundry/firebreaks` | fire_watch | a **Firebreak** zone: cleaners remove plants and leaves in it, builders lay gravel or cobble paths from stock. 2 wide stops jumps [wiki] |
| `foundry/fire_barrels` | fire_watch | `fire_barrel` block: 8 bucketfuls, filled by rain or haulers; counts as water for firefighting (a water tower in one block) |
| `foundry/firefoam` | fire_barrels, requires `foundry/metallurgy` | `firefoam_popper` (the colony sim's [wiki], radius 10 there, **6** here): one use, puts out every fire in reach and stops ignition there for 24000 ticks; a builder refills it from 2 clay balls |
| `foundry/fireproofing` | firebreaks, requires `foundry/masonry` | a hut page order "Fireproof": that building's flammability x0.2, costs 1 clay ball per 8 flammable blocks; lost with an upgrade |

Fireproof materials without research: build in a stone style.

UI: "Fireproof" is a button in the existing drawn hut window and Firebreak a zone kind set the way other zones are. No chest-grid menus.

## 9. Moods

The colony sim has **no** specific "on fire", "saw someone burn" or "home burned" thought; its burns act through pain. These are Foundry's, in raw the colony sim points (x2 by `thoughts::SCALE`), sized against its real ones (serious pain -10).

| Thought | Raw | Lasts | Stack | Trigger / nullified |
|---|---|---|---|---|
| `on_fire` "On fire!" | -10 | while burning | 1 | attached fire |
| `fire_trauma` "Burned" | -6 | 6 days | 1 | 12+ body points of burns in one incident |
| `saw_burning` "Saw someone burn" | -4 | 1 day | 3 x0.75 | awake, within 12 blocks of a burning colonist (checked only while one burns); not Psychopath, Pyromaniac, Bloodlust |
| `home_lost` "My home burned" | -8 | 8 days | 1 | own bed burnt, or 30% of the home's blocks; not Ascetic |

## 10. Gore setting

Burn visuals follow `GORE-setting.md`; gameplay is identical.
* ON: the existing `wound_burn_<n>` decals drawn as charred, blackened skin; a burn-death corpse is charred.
* OFF: **nothing**: as for every wound, burns show nothing on the model, with no bandage or other overlay (lead decision 2026-12-07, review O1); the corpse stays under its sheet.
Flames and smoke are not gore and show in both.

## 11. Performance

| Bound | Value |
|---|---|
| Records | 128 per camp, 256 per world; at the cap, sparks are dropped |
| Passes | each fire every 60 ticks, staggered by position; at most 8 passes per camp per tick |
| Block writes | 8 per tick per world; the rest queue |
| Particles | only with a player within 48; 16 sends per tick; large clusters draw every third fire |
| Sparks | one per pass, one sampled cell, line check of 3 cells |
| Scans | none new. Records are the index; unknown vanilla fires are adopted by the existing 16-radius camp scan |
| Unloaded | frozen, saved, resumed |
| Hooks | claim snapshot read, queue push; no allocation when outside every claim |
| Clusters and targets | recomputed at most once per 60 ticks per area (128 records, pairwise) |

Fire blocks are only the picture: if vanilla ages one out while the record burns, the next pass puts it back (up face first, then sides; where none can survive, particles only). Putting a fire out removes it. Removing the mod leaves plain vanilla fire.

## 12. Settings (`/foundry config`)

| Key | Type | Default | Meaning |
|---|---|---|---|
| `fire_spread` | bool | true | off: no sparks and no spread-in; lit blocks still burn out and can be fought |
| `fire_spread_percent` | int 0..500 | 100 | multiplies spark ignition chance |
| `arson` | bool | true | section 4 |

Fields in `Rules` (serde defaults; `KEYS` grows from 12). `RAIDS.md` may add keys too: merge both.
Debug commands (op 2), each its own usage (two optional arguments were refused on the PC before): `/foundry fires`, `/foundry blaze ignite`, `/foundry blaze ignite <size>`, `/foundry blaze out`, `/foundry blaze burn <name>`. (Not `/foundry fire ...`: `/foundry fire <colonist>` dismisses a colonist.)

## 13. Slices

Order: **F1 -> F2 -> {F3, F4, F5, F6 in parallel} -> F7**.

The parallel four are only independent if **F1 lands every cross-slice interface** (with stubs): `FireEvent` (block burnt out, colonist caught, colonist burnt, incident started/ended), consumed by F3 (`home_lost`, `fire_trauma`), F5 and F4; `beat(area, target, amount)` for fires and burning colonists (F4 calls, F3 implements the colonist half); `safety_factor(camp, kind) -> f32` returning 1.0 until F7 (F4, F6 read it); `foamed()`; and all new `World` methods with default bodies so the test mock still builds. F3 also touches `engine/world.rs` (fire ticks, immunity) and F6 `lib.rs`: marked blocks, merged by the integrator.

### F1 as built (what F2-F7 and RAIDS call)

* `core/fire.rs`: `Camp::ignite_at(w, pos, size, Cause) -> bool`, `Camp::beat(w, BeatTarget::{Fire(pos), Colonist(id)}, amount) -> bool`, `Camp::fire_footprint()`, `Camp::flam_at(w, pos)`, `safety_factor(camp, Safety) -> f32` (1.0 until F7), `Camp.fires: FireBook` (`at`, `foamed(pos, now)`, `foam`, `douse`, `incidents`, `burns`, `burned`), `Colonist.burning: Option<Attached>`.
* Fire areas (faction sites): `Footprint::{claim, pieces, contains}`, `owner_of`, `Area { footprint, claimed, temp, special, scale }`, `Ctx`, `FireBook::{ignite, step, spark, close_incidents}`.
* `FireEvent` (`Out`, `BurntOut`, `ColonistCaught`, `ColonistBurnt`, `IncidentStarted`, `IncidentEnded`): the camp acts in `Camp::fire_events` (each slice adds its arm; F1 only calls `World::burn_away`), then keeps them in `rt.blaze.events` for the adapter to drain.
* `World` methods with default bodies: `block_in_tag`, `fire_odds`, `is_water`, `rain_on`, `fire_ticking`, `ignite_visual`, `clear_fire`, `burn_away`, `prime_tnt`. **F2 implements** `block_in_tag`, `fire_odds`, `fire_ticking` (game rule radius), `ignite_visual`, `burn_away`, `prime_tnt`, and makes `clear_block` cover fire; until then no game path lights a record.
* `core/fire_materials.rs`: `of`, `at`, `foundry`, `item_flam` (F5). `core/fire_weather.rs`: the daily wind and the factors.
* Set by the adapter each tick: `rt.blaze.settings` (the three rules), `others` (records in other camps), `allowance` (block writes left).
* Added beyond sections 2 and 3: TNT has its own class (1.5 / 40) so it can be lit without the odds table; a record keeps its fuel's block id; a wooden sculpture burns as furniture (1.0 / 60).

### F2 as built (what F3-F7 and RAIDS call)

* `engine/fire.rs`: the three hooks and the flint-and-steel half of `right_click_block` read a snapshot of the managed ground (`refresh`, with the claims) and queue (256, one a position); `level_tick` gives each camp its entries before its fire step. Lava and lightning entries are adoptions of the block vanilla placed.
* `Camp::adopt_fire(w, at, cause)` (`core/fire.rs`): also run every `ADOPT_LOOK` (100) ticks over the fires the camp scan saw. No record for a fire on `#minecraft:infiniburn_overworld`, beside a record's fuel, or waiting to be cleared.
* `World` on the level: all of F1's list; `clear_fire` keeps the default (`clear_block` already covers fire). `burn_away` takes both halves; vanilla drops a container's contents (F5 empties it first). `prime_tnt` summons by command and honours `tnt_explodes` (the `tnt_primed` hook is not asked).
* `fire::show` drains `rt.blaze.events` each tick (F4 and F5 add their arms there, or in `Camp::fire_events`): the hiss on water and rain, and wind-drifted smoke (16 sends a tick).
* `/foundry blaze burn` only sets `Colonist.burning`; until F3 runs it, it stays until `/foundry blaze out`.
* Until F4, the old `Extinguish` chore broke only the picture: the next pass put it back, as a player's punch did (fixed, see "F4 as built").

### F4 as built

* `core/fire_fighting.rs`. Fire work is not on the job board: `Camp::send_firefighters` hands out `JobKey::Extinguish { pos, hand }` and `JobKey::BeatOut { who, hand }`. `FightRt` (in `Runtime`) is rebuilt after load.
* A bucket throw needs the item: a full one carried or in stock, or an empty one and known water within 24 blocks (fire barrels are F7). A firefighter hut's worker takes one along.
* A fire put out (`FireBook::douse`, any reason but `FuelGone`) also clears the flames on the fuel's other faces, or the camp would adopt one and light it again. Netherrack flames stay.
* A player's punch on a record's flame is one 0.32 blow and the click is cancelled (`left_click_block`); any player may. A water bucket used there douses at once (`right_click_block`; `bucket_empty` is guest-only).
* There are no children in the colony, so every colonist counts as an adult. The "not within 2 blocks of 3 fires" rule is for inferno targets only. Blow time ignores skill.

### F5 as built (what F3, F4, REPAIR and FILTH read)

* `core/fire_aftermath.rs`: `Camp::burn_out` (the `BurntOut` arm) and `Camp::scorch_contents` (new event `FireEvent::Scorched`, one a surviving pass, not kept in `rt.blaze.events`). `IncidentEnded` sends the report and a `What::Fire` chronicle entry.
* `World` methods with default bodies: `stored_stacks` (of a double chest, the burning half only), `burn_stack`, `item_in_tag`, `drop_item`.
* "A full block" is one with a full top face. Rubble's 1 in 8 is rolled for any burnt cell of a standing building (REPAIR.md section 1) and replaces that cell's ash roll. The `filth` rule off stops both. A burnt fuel puddle leaves nothing. TNT items count as flammable.
* Ash and rubble take one of FIRE's block writes each and wait in `rt.blaze.litter` when the tick has none.
* `core/damage.rs` is a **stub**: `Camp::damage` records nothing until REPAIR RP1 fills it.

### F2 step 0: prove the engine first (before anything is built on it)

A probe build of the three hooks that logs and cancels, run on the PC, creative player within the fire radius:

| Probe | Pass | Fallback if it fails |
|---|---|---|
| a. `block_ignite` fires with `lava` (lava under a plank ceiling) and `lightning` (`/summon minecraft:lightning_bolt` on planks, **difficulty Normal**) | log line with that cause; cancel leaves no fire | lightning: `lightning_strike` hook, check the 3x3x3 at the strike next tick. Lava: no hook path; rely on adoption and the camp scan (a lava fire gets its record at its first spread attempt) |
| b. cancelling `block_spread` stops both spread and burn-away (flint and steel on a plank box, every fire spread cancelled, 3 minutes) | no new fire and no plank lost; `from` matches the lit fire (so adoption works) | cancel `block_burn` too (already planned). If blocks still burn away: **no vanilla fire blocks in the managed area**: adopt and remove each one, show particles only, and detect colonist and player contact by distance to the record |

The engine source at the pin shows both holding (`fluids.rs`, `lightning_server.rs`, `tick.rs::fire_check_burn_out`); the probe is the proof in a running game. Report the results before F2 goes on.

**Result (PC, 2026-12-07, probe build `2ac941da`, rounds 1693 and 1694): all passed, no fallback needed.** `block_ignite` fired for `lava` (332 calls, no fire left) and `lightning` (12); `lightning_strike` also fires for `/summon` (cause `command`, unused). With only `block_spread` cancelled: 713 spread calls, no `block_burn` or `ignite[spread]` call, all 66 planks kept, `from` the lit fires. A player's flint and steel reaches `right_click_block` and not `block_ignite`. Priming TNT by `summon` works (fuse not timed).

**Faction colonies (F2 note):** wire section 1.1 into the claim snapshot when FACTIONS-EVO slice S1 (sites core) lands; storage comes with its W1 and NPCs with S3. Until then only camps are managed. Sizes: S < 300, M 300-700, L 700-1200 lines with tests. Shared files (`camp.rs`, `core/mod.rs`, `lib.rs`, `engine/world.rs`, lang) get only a marked `// FIRE-Fn` block per slice.

| Slice | Size | Owns (new files) | Shared hooks |
|---|---|---|---|
| **F1 model** | L | `core/fire.rs`, `core/fire_materials.rs`, `core/fire_weather.rs`, `core/tests/fire_tests.rs`, `fire_materials_tests.rs` | `core/mod.rs` (modules; `World` methods `fire_odds`, `rain_on`, `ignite_visual`, `clear_fire`, `fire_ticking`), `camp.rs` (`fires` field, tick call, `ignite_at`), `rules.rs` |
| **F2 engine** | M | `engine/fire.rs`, `data/foundry_settlements/tags/**/fire/*`, `fireproof.json` | `lib.rs` (`block_ignite`, `block_spread`, `block_burn`, `fire_odds`, right-click block), `engine/world.rs`, `engine/commands.rs` |
| **F3 people** | M | `core/fire_people.rs`, `tests/fire_people_tests.rs` | `lib.rs` (`living_incoming_damage`), `thoughts.rs` (4 defs), `gore.rs` + `gore_tests.rs`, `engine/citizens.rs` (look) |
| **F4 firefighting** | L | `core/fire_fighting.rs`, `tests/fire_fighting_tests.rs` | `chores.rs`, `jobs.rs`, `camp.rs` (stage action, interrupt) |
| **F5 aftermath** | M | `core/fire_aftermath.rs`, `tests/fire_aftermath_tests.rs` (needs FILTH FL1 for ash) | `camp.rs` (burn-out call) |
| **F6 ignition** | M | `core/fire_sources.rs`, `tests/fire_sources_tests.rs` | `mind.rs` (arson), `camp.rs` (cook load), `lib.rs` (`projectile_impact`). **No raider fire**: RAIDS builds torches and fire arrows (`core/raid_fire.rs`) and calls `ignite_at`; nothing of F6 is in `raid_ai.rs` |
| **F7 safety** | L | `core/fire_safety.rs`, `tests/fire_safety_tests.rs`, barrel and popper assets | `research_tree.rs`, zones, hut page, `fire_materials.rs` (rows for barrel and popper) |

### Unit tests per slice (mock world, seeded RNG)

* **F1:** growth 0.1 -> 1.0 on flam 1.0 in 11 passes, capped 1.75; flam 0 never lights; fuel HP burns out; water kills at once; rain -0.30 and no spark; sparks only from size 1.0; jump distance 2, blocked by a stone wall; 2-wide stone gap holds over 10 000 sparks in calm wind; temp/dry/wind table; downwind bias; gamerule freeze; unloaded freeze; caps (128, 8 passes per tick); old save loads; config keys parse and bound.
* **F1 materials:** one case per table row; tag override beats table; unknown block falls back to `fire_odds`; waterlogged 0; every `foundry_settlements` blockstate in `assets/` has a decided class (a test that fails when a new block is added without one).
* **F2:** claim snapshot inside/rim/outside; queue cap; spread-in becomes a spark; adoption of an unrecorded fire once; outward spark places a vanilla fire; infiniburn ignored; cancel only for kind `fire`.
* **F3:** touch -> catch odds; 6 points per pass on two parts, all `Burn`; bleeding rate stays 0; infection chance 0.30; roll ends the fire; water and rain end it; downed cannot roll; each thought's value, stack and nullifiers; gore ON/OFF overlay lists.
* **F4:** score order; beat 0.32 -> a 1.0 fire out in 3 blows (below 0.1); bucket numbers; who may fight (priority, pyromaniac, downed, prisoner); no stand spot in fire; inferno takes edges only; retreat at 20 points; bell and chat throttle.
* **F5:** block removed, ash/charcoal rolls; container loses `ceil(4 x flam)`, metal survives and drops; repair order once, after 600 quiet ticks, not while another order is open; bed claim freed; report counts. (Repair orders are tested by `REPAIR.md` RP4.)
* **F6:** hearth odds by neighbour and research; stone surround 0; cooking odds by level 1 and 10; arson off removes the break (`ignite_at` already refuses raiders); spree picks only flammable blocks; burning arrow 0.5 x flam.
* **F7:** research gates; barrel charges and rain refill; popper radius and 24000-tick immunity; coating x0.2 and its cost; firebreak zone jobs.

### PC proof (after F1-F5; scripted, one run of at most 10 minutes)

World: day, `advance_time` false, peaceful, player healed, `fire_spread_radius_around_player` default, weather clear, in a biome with rain. Colony with a wooden hut (planks, wool bed, a chest holding wheat and iron ingots), 4 colonists, one bell.

1. `/foundry blaze ignite 0.5` looking at the hut wall. Shot `fire-01-lit`; `/foundry fires` lists 1.
2. Keep colonists away (priority off). After 90 s: at least 4 records, flames on several blocks. Shot `fire-02-spread`.
3. Priority 1. Bell and chat line appear; colonists walk to the fire and the count falls. Shot `fire-03-fighting`.
4. Light a second, larger fire; `/weather rain`: every exposed fire gone within 30 s. Shot `fire-04-rain`.
5. Clear weather; set one colonist on fire with `/foundry blaze burn <name>`: they run or roll. Body tab shows "burn", bleeding 0. Shots `fire-05-burning`, `fire-06-bodysheet`; Gore OFF shows no burn on the model (`fire-07-clean`).
6. After the all-clear: the report line, wheat reduced, iron kept (`fire-08-report`). Repair has its own run (`REPAIR.md` section 9).

F6 and F7 get their own short runs (a campfire beside planks with the hearth chance forced by a debug command; a popper).

## 14. FEATURES rows (proposal; the lead numbers them, FEATURES.md not edited here)

| # | Area | Feature | Status |
|---|---|---|---|
| NEW-FIRE-1 | Fire | the colony sim fire model: per-block flammability and fuel, size, growth, sparks and jumps, wind, heat, dryness, rain/snow/water; vanilla fire rule respected | Todo |
| NEW-FIRE-2 | Fire | Fires burn buildings and stored goods; ash, charcoal (repair: `REPAIR.md`) | Todo |
| NEW-FIRE-3 | Body | Burning colonists panic, roll, take burns (no bleeding, can infect); fire thoughts; gore-aware burn looks | Todo |
| NEW-FIRE-4 | Work | Firefighting: alarm bell and chat, priorities, beating, water buckets, inferno retreat | Todo |
| NEW-FIRE-5 | Events | Ignition: hearths, cooking accidents, lightning/lava, burning arrows, raider torches, pyromaniac arson | Todo |
| NEW-FIRE-6 | Research | Fire safety: fire watch, firebreak zone, fire barrels, firefoam popper, fireproofing | Todo |
| NEW-FIRE-7 | Config | `fire_spread`, `fire_spread_percent`, `arson` | Todo |

## 15. API check (SDK at the pin)

**No blocking gap found.** Checked against the pinned source. Present: hooks `block_ignite`, `block_spread`, `block_burn`, `fire_odds`, `projectile_impact`, `living_incoming_damage`, `bell_ring`, `right_click_block`; host calls `level_fire_odds`, `game_rule`, `is_raining_at`, `can_see_sky`, `fluid_state`, `set_block`, `send_particles`, `play_sound`; entity `is_on_fire`, `fire_ticks`, `set_remaining_fire_ticks`, `extinguish_fire`, `fire_immune`. Also there but unused: `lightning_strike`, `random_tick`, `on_caught_fire`, `ignited_by_lava`, `is_fire_source`, `strike_lightning`.

Limits to design around, not upload requests:
1. Vanilla may age out a visual fire block; the pass puts it back (section 11).
2. No wind in the game; Foundry's own (section 3.1).
3. `block_ignite` misses a player's flint and steel, fire charges and fireball impacts, against its own doc. Designed around (section 1); a candidate for the missing-APIs list once F2 confirms it.

Proven on the PC (section 13): F2 step 0, that `block_ignite` misses a player's flint and steel, and TNT priming. Not yet run there: F2's own build (records, adoption, visuals, burn-out, the debug commands).

Not built: fire heating rooms, spontaneous ignition from room heat (the colony sim above 235 C [wiki]), foam turrets and packs, Nether and End colonies.
