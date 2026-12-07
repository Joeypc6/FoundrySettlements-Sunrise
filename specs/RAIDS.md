# RAIDS: MineColonies' raid system in Foundry

**Owner order (2026-12-07):** copy MineColonies' raid system; raids are in scope.
**Supersedes `B-9-raids.md`** (its traced numbers are kept; section 12 lists what changed). **Reuses `B-downed.md`** (downed roll, flight, kidnapping, ransom; section 6 notes the two changes).
Foundry base: `2e728a6b`. Sunrise SDK: `814d486a73389a36d02a4e5b1e04e43edd13a439`.

## 0. Sources and current state

MineColonies source is local: `<minecolonies-src>` at `b7c26b766b914ee4bd94093e3c5f6b69732153ac` (GPL-3.0). `MC/` = `src/main/java/com/minecolonies/`.

| Short | File |
|---|---|
| RM | `MC/core/colony/events/raid/RaidManager.java` |
| HRE | `MC/core/colony/events/raid/HordeRaidEvent.java` |
| SRE | `MC/core/colony/events/raid/AbstractShipRaidEvent.java` |
| SBU | `MC/core/colony/events/raid/pirateEvent/ShipBasedRaiderUtils.java` (+ `ShipSize.java`) |
| RMU | `MC/api/entity/mobs/RaiderMobUtils.java` |
| RAID | `MC/api/entity/mobs/AbstractEntityMinecoloniesRaider.java` |
| AI | `MC/core/entity/mobs/aitasks/{RaiderWalkAI,RaiderMeleeAI,RaiderRangedAI,EntityAIBreakDoor}.java` |
| RC | `MC/core/colony/events/raid/RaiderConstants.java` |
| SC | `MC/api/configuration/ServerConfiguration.java:172-179` |

Already in Foundry, **not wired to any game path**:
* `core/raid_ai.rs`: `RaidAi::register/update/prune`, flee and kidnap predicates (unit-tested).
* `core/downed_fate.rs`: `roll_death`, `DownedHostiles`, `Kidnapped`, `ransom_cost`, `CorpseQueue`.
* `Camp::colonist_taken` (`camp.rs:1649`), `Camp::raider_died` (`corpses.rs:280`), `corpses::Origin::Raider`.
* `prison::Kind::of_entity` (`prison.rs:103`), `Camp::sparing` (`jail.rs:224`), `World::capture/jail`.
* `World::spawn_raiders` spawns pillagers for the refugee event (`engine/world.rs:1649`).
* Raider camp structures are imported (`data/foundry_settlements/structure/camps/`); their spawners hold vanilla stand-ins (`tools/import_worldgen.py:73`).

There is no `core/raids.rs`, no saved raid state and no raider entity type.

## 1. Scheduler, level and size (RM; B-9's numbers, verified)

### 1.1 Colony raid level (RM:823-854)
`level = floor(S x popFactor)`
* per adult colonist `5 + skillSum / 100` (integer). Foundry: `skillSum` = sum of profession levels x 5 [Foundry mapping];
* per building with level > 0 `5 + level^2 / 5` (integer);
* per completed research `+3`;
* `popFactor = min(1, colonists / maxColonists)`. `maxColonists` = colonist beds in homes (not hospital or prison beds), clamped to `1..=MAX_COLONISTS` (`camp.rs:45`). This replaces B-9's "camp cap": MC's `getMaxCitizens` is housing, and a fixed 25 would keep small colonies from ever being raided.

Prisoners and guests do not count. Below **75** (RM:115) there is no raid.

### 1.2 Raider count (RM:702-718, 931-938)
```
amount  = 1 + min(raid_max_raiders,
                  floor((level / 60) x diffMod x (1 + 0.05 x players) x (0.85 + rand x 0.3)))
diffMod = (raidDifficulty/10 + 0.2) x (raid_difficulty/5) x (worldDifficultyId/2) x spawnAdjust
```
* With evolution (1.5), `size_mult` multiplies inside the `floor`. The `1 +` means `amount` can be `raid_max_raiders + 1`.
* `players` = non-spectator players in the colony; `worldDifficultyId` easy 1, normal 2, hard 3.
* `raidDifficulty` is adaptive, 1..14, starts at 7. `raid_difficulty` is the config, 0..10, default 5.
* `spawnAdjust = amount / raid_max_raiders` when `amount >= raid_max_raiders` (RM:280-285), else 1.
* `raid_max_raiders` default **24**, range 6..80 (MC: 80, up to 400) [Foundry choice, TPS].
* `amount / 20` (at least 1) spawn points, up to 10 retries; each gets `ceil(amount / points)` (RM:296-325).

### 1.3 Night schedule (RM:737-877)
Run once on the `is_night()` false-to-true edge.
1. No active raid: if `nights_since == 0`, apply the adaptive step (1.4); then `nights_since += 1`. Active raid: `nights_since = 0`.
2. If `next` is set, start the raid. A started raid (forced ones too) sets `nights_since = 0` (RM:323), which is what lets step 1 adapt at the next nightfall even when the raid is already over. On success or "too small" clear `next` and `extra_days`. A failure for lack of a spawn point keeps `next`.
3. Otherwise `next = can_raid && raid_this_night`.

`raid_this_night`: false while `nights_since < min_nights + extra_days`; true when `nights_since > average_nights + 2`; else probability `1 / max(1, average_nights - min_nights)`. Defaults 14 and 10.

`can_raid`: not peaceful, `raids_enabled`, per-camp toggle on, and the owner or an officer online (MC: "important colony players present").

`raid_night_only = false`: a scheduled raid starts at a random tick of the next day instead of at nightfall [Foundry choice; the schedule still counts nights].

### 1.4 Adapting to the outcome (RM:742-758, 940-973, 1058-1081)
* During a raid a lost guard counts 1, any other lost colonist 2. "Lost" = died or was carried off.
* `lostPct = lost / maxColonists`. `> 0.15`: `difficulty -= floor(lostPct/0.15)` (min 1), `extra_days = ceil(average_nights x 0.4)`. `< 0.05`: `difficulty += 1` (max 14).
* `lostPct > 0.5` during the raid: it ends at once with the mercy message and `extra_days = 2 x average_nights` (B-9 missed this).
* A finished raid with `lost == 0`: every colonist gets the "held off the raid" thought (section 8).

### 1.5 Evolution and factions (FACTIONS-EVO 2.4 and 3.4)
The scheduler and the horde read one `RaidMods` value. R0 defines the seam and passes `evo = 0`; FACTIONS-EVO's raid slice (its "R1", not this spec's) passes the real value from `evolution::raid_mods`. **`evo = 0` is exactly MineColonies.**

| Field | Used in | At `evo = 0` |
|---|---|---|
| `size_mult = 1 + 1.5 x evo` | 1.2 | 1 |
| `average_nights`, `min_nights` (shortened by `0.5 x evo`) | `raid_this_night`, `extra_days` | the configured values |
| `tier` 0..5 | gear and extra units | 0: section 2 unchanged |

* FACTIONS-EVO floors the shortened nights at 5 and 3. A floor never raises a configured value: `average = max(min(5, cfg), round(cfg x (1 - 0.5 x evo)))`, `min` likewise with 3.
* **Raider types by tier.** The five cultures keep their ids, stats and loot at every tier. FACTIONS-EVO's extras join as vanilla mobs on the same roster, on top of the horde: tier 2 witch and evoker when `amount >= 10`; tier 3 one ravager per 12; tier 4 ravagers get riders. Its "chief" rows (tier 4: 2x health, 1 per 20; tier 5: 1 per 10) upgrade that many of the horde's own chiefs, at least one. The live cap (section 10) includes extras.
* **Gear by tier** (FACTIONS-EVO 2.4): tier 1+ adds that tier's armour to units that wear none and raises axes and swords to that tier's material. Scimitar, scepter, chief sword, spear, bows and pirate armour sets stay [Foundry mapping].
* **Faction pick.** Until FACTIONS-EVO F1 ships, 2.1 picks the culture and the raid has the faction `None`, except pirates (id 3). After it, FACTIONS-EVO 3.4 picks a hostile faction first and the faction sets the culture: 3 Pirates, 5 Amazons, 6 Barbarians, 7 Egyptians, 8 Norsemen. Hostile factions 0, 1, 2 and 4 use 2.1's table. Pirates and Norsemen sail when a ship fits, else walk. `/foundry raid <culture>` forces the culture.
* **Allies** (FACTIONS-EVO 3.4) arrive through a raid start/end hook owned by `core/raid_run.rs`. They are defenders: raiders target them, they never count in `lost`, and they leave when the raid ends. A raider death by a player or colonist feeds the evolution kill input.

## 2. Cultures and units

### 2.1 Which culture attacks (RM:363-445)
`rand` = 0..99, `biome` = at the camp centre (`level.biome_at`, as in `engine/climate.rs:20`). First match wins:

| Order | Condition | Raid |
|---|---|---|
| 1 | (taiga or `rand < 2`) and a Norse ship fits at the spawn point | Norsemen, ship |
| 2 | a pirate ship fits at the spawn point | Pirates, ship |
| 3 | desert-pyramid biome, or `rand == 3` | Egyptians |
| 4 | jungle, or `rand == 5` | Amazons |
| 5 | taiga, or `rand == 7` | Norsemen, on foot |
| 6 | otherwise | Barbarians 67%, Norsemen 33% |

So **ships only where water allows, everyone else walks in from the border**. Pirates on foot appear only when forced (`/foundry raid pirate` on land). MC's drowned-pirate ocean raid is not built. Biome tests use `minecraft:is_taiga`, `has_structure/desert_pyramid`, `is_jungle`.

### 2.2 Units, gear, loot
Entity ids are `foundry_settlements:<id>` and match MC's (so loot tables and textures keep their names). "Template" is the Sunrise `entity_type` template (section 9).

| Culture | Role | id | Template | Hand and armour (RMU:156-224) | Model / textures |
|---|---|---|---|---|---|
| Barbarian | melee | `barbarian` | zombie | stone axe | humanoid / `barbarian1` |
| | archer | `archerbarbarian` | skeleton | bow | humanoid / `barbarian1` |
| | chief | `chiefbarbarian` | zombie | chief sword, full chainmail | humanoid / `barbarianchief1` |
| Pirate | melee | `pirate` | zombie | iron scimitar | humanoid / `pirate1-4` |
| | archer | `archerpirate` | skeleton | bow | humanoid / `pirate5-8` |
| | captain | `chiefpirate` | zombie | scimitar, one of two pirate armour sets | humanoid / `pirate_nude1-4` |
| Egyptian | melee | `mummy` | zombie | none | `ModelMummy` / `mummy` |
| | archer | `archermummy` | skeleton | bow | `ModelArcherMummy` / `archer_mummy` |
| | chief (ranged) | `pharao` | skeleton | pharaoh scepter | `ModelPharaoh` / `pharao` |
| Norsemen | melee | `shieldmaiden` | zombie | stone axe | `ModelShieldmaiden` / `norsemen_shieldmaiden1-2` |
| | archer | `norsemenarcher` | skeleton | bow | `ModelArcherNorsemen` / `norsemen_archer1-2` |
| | chief | `norsemenchief` | zombie | stone axe | `ModelChiefNorsemen` / `norsemen_chief` |
| Amazon | spear | `amazonspearman` | zombie | spear (vanilla `iron_spear`; verify the id on 26.3) | `ModelAmazonSpearman` / `amazon_spearman` |
| | archer | `amazon` | skeleton | bow | `ModelAmazon` / `amazon` |
| | chief (ranged) | `amazonchief` | skeleton | bow | `ModelAmazonChief` / `amazon_chief` |

**Assets.** Foundry has none of these yet; all are copied (GPL-3.0, add NOTICE lines):
* textures `resources/assets/minecolonies/textures/entity/raiders/*.png`, `textures/models/armor/pirate*_layer_*.png`, `textures/item/{chiefsword,iron_scimitar,pharaohscepter,pirate_*}.png`;
* nine models `MC/core/client/model/raiders/Model*.java`, converted as `tools/import_citizens.py` converts citizen models (barbarians and pirates use the plain humanoid);
* new items `chief_sword`, `scimitar`, `pharaoh_scepter`, two pirate armour sets;
* loot tables `src/datagen/generated/minecolonies/data/minecolonies/loot_tables/entities/<id>.json` for the 15 ids. Drop `minecolonies:ancienttome` and `firearrow` entries (their weight goes to `empty`) [Foundry choice];
* sounds `resources/assets/minecolonies/sounds/raid/` (`raid_alert`, `raid_alert_early`, `raid_won`, `raid_won_early`, `desert/*`) and their `sounds.json` entries; raid messages from MC's `en_us.json`.

### 2.3 Horde composition (`barbarianEvent/Horde.java:50-58`, `ColonyConstants.java:74-86`)
For `n` raiders at a point: `chiefs = max(1, floor(0.10 n))`, `archers = max(1, floor(0.30 n))`, `melee = max(0, n - chiefs - archers)`. Message size: `< 5` small, `< 10` medium, `< 20` big, else huge.

### 2.4 Stats (RMU:68-100)
* health `max(10, 10 + level x 0.025) x diffMod`; armour `diffMod x 1`;
* damage `2 + diffMod x min(level / 400 (integer), 3)`, clamped to 1..20 (RMU:45);
* per-unit changes to that base (`MC/core/entity/mobs/raider/**/initStatsFor`):

| Unit | Health | Armour | Damage |
|---|---|---|---|
| `chiefbarbarian` | x1.5 | `2 x diffMod` | +1 |
| `chiefpirate` | x1.3 | -1 (clamps to 0) | +2 |
| `pharao` | x4.5 | `2 x diffMod` | +1 |
| `norsemenchief` | x1 | `2 x diffMod + 15` | +1 |
| `amazonchief` | x1.5 | `4 x diffMod` | +1 |
| `norsemenarcher` | / 1.25 | base | base |
| `shieldmaiden` | / 1.25 | 15 | base |


* movement 0.25 (x1.2 when `diffMod >= 2.4`); follow range 70; XP 5;
* invulnerable for 40 ticks after spawning; persistent (never despawns by distance).

### 2.5 Damage rules (RAID:426-483)
* Hit by a **real player**: `final = max(d, (d - min(d,7)) + min(d,7) x 0.03 x maxHealth)`. A hit with `d > 30` has 1 in 5 to return half as thorns.
* Hit by a colonist (including the crew fake player): unchanged damage [MC citizens are not players].
* Environmental damage: none until the raid walks; then at most once per 30 ticks, and it never takes health below `min(diffMod/10 + 0.2, 0.6)` of maximum.
* Raiders do not hurt each other. Any hit ends the camp-fire preparation.
* Chief with the chief sword, `diffMod > 2.0`: every 120 ticks, raiders within 7 blocks get Speed II for 60 ticks (RAID:328; RC:27-31).

### 2.6 Combat (AI)
* Melee: reach 2.5 (2.9 when `diffMod >= 1.9`), one hit per 30 ticks, approach speed 1.2 (x1.2 when `>= 2.3`), leash 64 blocks.
* Ranged: MC shoots from `20 x max(diffMod, 2)` blocks every 60 ticks, pierce 2 when `diffMod > 3`, leash 80. Foundry keeps the skeleton's bow goal (range 15) and sets each arrow's base damage to the unit's damage [deviation; a custom bow goal can follow].
* Targets: colonists and survival players. Zombie and skeleton templates need a `nearest_target` goal with `prey = ["foundry_settlements:colonist"]`.

### 2.7 Fire (FIRE.md sections 4 and 13)
Every raider fire goes through FIRE's `ignite_at(.., Cause::Raider)` or its burning-projectile row (`0.5 x flam`). All of it is off when `arson` is off.
* **Pharaoh** arrows burn, as in MC (the scepter's `customArrow` makes fire arrows, `ItemPharaoScepter:135-145`): set the arrow on fire for 3 s.
* **Torch carriers:** 1 raider in 5, only from raid size 8; a torch in the off hand; 40 ticks at a flammable wall per attempt, 35% success, size 0.2. One attempt per carrier per 600 ticks [Foundry, bounded].
* **Fire archers:** 1 archer in 5, only from raid size 8 [Foundry]; their arrows burn.
* RAIDS slice R4 builds torches and fire archers in `core/raid_fire.rs` (stub from R0), calling FIRE's `Camp::ignite_at` and the `fire::raider::*` numbers from F1. Until R4 ships, raiders carry none. Pharaoh arrows are part of R4 too.

## 3. Raid flow

### 3.1 Spawn points at the border (RM:483-682; as B-9 §4)
Centre = mean of the loaded buildings. Pick a random bearing, start at the building nearest the point 500 blocks that way, step 48 blocks up to 10 times through loaded ground. A point is valid when its 2D distance to every building (level > 0) is at least `35 +` guard tower `7 x level`, home `4 x level`, town hall `8 x level`, other `2 x level`, and it is in no other colony's claim. Take it after 3 valid steps or step > 2. Then a floor block with air above within 30 out and 3 up/down. Up to 8 tries.

### 3.2 Camp fires (the raiders' camp) (HRE:240-365)
`max(1, size/5)` campfires placed 3..7 blocks from the spawn (3 tries each). Raiders stroll within 10 blocks of one. Preparation lasts 3 event updates (6 if within 100 blocks of the centre); an update is 500 ticks, so 1500 or 3000 ticks, cut short by any hit on a raider. Record the replaced states and restore them when the raid ends.

### 3.3 Walking to the colony (AI `RaiderWalkAI:59-150`)
* Target: a random building, shared by `max(6, amount/3)` raiders before a new one is drawn (RM:880-928). Retarget after 240 s.
* Route through waypoints every 20 blocks (30 for ships) along the path computed from spawn to the nearest building; speed 1.8 while more than 50 blocks from the first waypoint and not on the last leg, else 1.1.
* Within 5 blocks: wander inside the building for 30 s (25% per arrival to move on).
* The SDK pin has no call that returns a long path to the mod. Waypoints are then points every 20 blocks on the straight line from spawn to the building, each dropped to the surface in a loaded chunk; `move_to` does the short legs [Foundry].

### 3.4 Walls, ladders, doors (RAID:172-195; `PathingStuckHandler.java:360-440`; `EntityAIBreakDoor:88-150`)
Stuck level rises by 1 per stuck check (1 in 6 chance to fall back 2). Foundry checks every 100 ticks; stuck = moved under 2 blocks while walking [Foundry choice of interval].

| Level | Action |
|---|---|
| 0 | recompute the path |
| 1 | walk 20-39 blocks sideways, turning clockwise each time (also 20% at any later level) |
| 2 | nothing new (MC's teleport step is off for raiders) |
| 3-5 | 50% ladders at feet, +1 and +2 against the wall, else a leaf bridge |
| 6-8 | break the blocks ahead (`raid_break_blocks`) |
| 9 | hurt the raider for 40% of its maximum health; break within 6 blocks of the target direction (`raid_break_blocks`); reset |

Climbing: vanilla pathfinding does not route up ladders, so the climb goal pushes into the ladder column until the raider is above the wall.

Never break: hut blocks, containers, beds, graves, bedrock, anything with hardness < 0. Ladders and leaves placed by raiders are removed when the raid ends [Foundry choice].

Doors (`raid_break_doors`, normal or hard only): progress advances with probability `1/breakChance` per tick, `breakChance = max(1, floor(hardness / (1 + nearbyRaiders(5 blocks) / 2.5)))`, `hardness = 1 + destroy speed`; 240 ticks of progress breaks it (vanilla). While breaking, the nearest 4 guards within 100 blocks are sent to the door (3 blocks inside) [Foundry: MC alerts only for its gates, which Foundry does not have].

### 3.5 Warnings
* Chat to the leader and officers at spawn: culture, size variant, compass direction, colony name.
* Horn: `raid.raid_alert_early` when initial size `<= 5`, else `raid.raid_alert` (Egyptians: `desert_raid_warning`).
* Boss bar per raid (red, notched 10): "<raid name> - <direction>", progress = alive/initial. Removed at the end and on camp load if stale (Sunrise boss bars are saved).
* Map marker: set `minecraft:waypoint_transmit_range` (512) and a red waypoint colour on each chief, so it shows on the locator bar.
* Glowing on all raiders once fewer than 15% remain.
* "Only %s raiders left" when 5 or fewer; per-direction win line; end line (3 variants) and `raid_won(_early)` sound.
* The hall's defence line (`ui/compose.rs:433`) and `/foundry raids status` show it. MC gives no warning the day before; neither does Foundry.

### 3.6 End
Whichever comes first: all dead or captured; remaining `< floor(0.1 x initial)`; every group has fled and left; `lostPct > 0.5`; the **fourth** nightfall after the start (HRE:293-300: 3 days to go, done below 0; the starting nightfall does not count, `Colony.java:638-639`). Ships go at the third (section 4). Then free any carried captive where they are, discard live raiders, remove campfires, ladders and the boss bar, write history.
Safety: any raider older than 36000 ticks despawns (RC:36). A raider whose chunk unloads (not died, not captured) is respawned at a loaded point toward the centre.

## 4. Pirate and Norse ships (SRE, SBU)

* **Fit test** (SBU:152-270): at the spawn point or one below, at least 85% of the footprint is liquid, ice or waterlogged-passable with nothing solid for 5 blocks above, and 3 blocks of liquid depth under the point.
* **Size** (`ShipSize.java`): `n <= 5` small, `n < 18` medium, else big.

| Size | Spawners | Per landing (melee/archer/chief) |
|---|---|---|
| small | 1 | 2/0/0 |
| medium | 4 | 1/1/1 |
| big | 10 | 2/2/1 |

* Blueprints `resources/blueprints/minecolonies/original/decorations/ships/{small,medium,big}_{pirate,norsemen}_ship.blueprint`, converted by the `import_blueprints.py` reader. Random rotation. Every replaced block is recorded and restored when the event is over.
* Spawners are `minecraft:spawner` blocks **left empty**: breakable markers; Foundry's raid tick does the spawning.
* Every 500 ticks, while alive raiders `< 2 x spawners`, one landing party appears (on the deck if the loaded landing point is at the ship). Live cap `2 x spawners + 10`.
* `maxRaiderCount = 2 x n`; each time kills exceed `maxRaiderCount / spawnersAtStart` one spawner is removed and the counter resets (SRE:368-380). Players may break spawners.
* Win: no spawners and no raiders. The ship stays until the next nightfall, then is removed. Unbeaten after 3 nightfalls it sails off.

## 5. Guards and civilians

Today: `watch()` sees hostiles only within `min(radius, 32)` and ±9 blocks of the centre (`camp.rs:1809`); guards take `JobKey::Defend` within `2 x radius`; one claim per target; surplus guards get nothing (no patrol while any threat exists).

Changes:
1. **Raid threats come from the raid roster**, not from scans: live raider handles within 80 blocks of any building are appended to `rt.threats`.
2. **Hired guards stay up** for the whole raid (not only while a threat is in the list).
3. **Surplus guards double up** on the nearest raider (assigned in `defence.rs`, without a second job claim).
4. **Alert** (RM:894-918): when the raiders' shared target building changes, the nearest 4 guards within 75 blocks of the previous one get it as a temporary patrol point. Door breaking alerts the same way (100 blocks).
5. **Rally:** `/foundry rally` (permission `rally_guards`, already defined) sends guards to the caller for 2400 ticks [Foundry choice].
6. **Civilians shelter** (MC `CitizenAI.java:160-165`): during a raid a non-guard goes home and stays by the bed. The existing fight-when-cornered rule still applies.
   **Doctors are exempt** (owner-overridable default, root 2026-12-07): during a raid a doctor keeps treating patients already in the shelter or the hospital, and takes new patients only from inside the shelter. Doctors still fight when cornered.
7. The `hold` stance still keeps a guard at its post; archer guards and mercenaries are not built.
8. Downed raiders: `sparing()` already protects them while a cot is free.

## 6. Raider fate: downed, death, flight, capture, kidnapping

Everything groups by `RaidAi::register(spawn point)`.

* **Death hook.** `living_death` (`lib.rs:66`) gets a raider branch: history `dead_raiders += 1`, horde counters down, group pruned, `camp.raider_died(culture name, faction, pos, now)` for the corpse, push a `CorpseEvent`. Raider corpses are capped at 40 per camp, oldest removed [Foundry choice, TPS].
* **Drops.** `living_drops` replaces the template's drops (rotten flesh, bones) with the unit's loot table; held gear never drops otherwise.
* **Downed.** At health `<= 1/3` (`prison::is_downed`) the first sight rolls `roll_death` (hit window of 3 recorded in `living_damage_post`). Dies: kill. Downed: AI paused, no target, drawn lying, Jade "Downed", bleed-out 8000 ticks.
* **Capture.** `prison::Kind::of_entity` maps the 15 ids (pirates to `Raider`, the rest to `Barbarian`; no new enum variant). The existing prison job then carries the raider to a free cot. A captured raider leaves the roster as "captured", never respawns, leaves no corpse.
* **Low morale.** `RaidAi::update` (40-70% of the group lost, or 10000-15000 ticks) sets `fleeing`: walk to the spawn point (the ship for sea raids), carry a downed ally within 12 blocks, take up to 2 stacks from a stockpile within 20, despawn at 3 blocks from the exit or 160 from the camp. This is B-downed's the colony sim rule; MC has no morale.
* **Kidnapping** (`raid_kidnapping`; B-downed §3 numbers): 25% of raiders; target a downed colonist within 40 with no standing defender within 6; pick up at 2.
  * **Change from B-downed:** while carried the colonist **stays on the roster** and follows the carrier (like `carry_follow`). `colonist_taken` runs only when the carrier leaves. If the carrier dies, is downed, is respawned after an unload or is discarded first, the colonist drops there ("%s was freed") and no record work is needed. A captive who dies while carried goes through the normal death path (`kill_with`) and is dropped.
  * Before `colonist_taken`, clone the record into saved `Camp.kidnapped: Vec<KidnappedRecord { info: Kidnapped, colonist: Colonist }>`, and discard the entity (no death hook).
  * Demand after 1 day, `ransom = 60 + 10 x level` emeralds, `/foundry ransom pay <name>`. ~~Window 4 days; rescue site of `2 + level/4` units of the same culture 60-120 blocks out. Both offered.~~ **Superseded by `KIDNAP.md` 0.1:** the demand is open one day and the record is kept; no near rescue site (the camp reveal, `KIDNAP.md` 6.2, replaces it).
  * ~~**Change from B-downed:** "Colonist lost" thoughts stay at the moment of `colonist_taken`; nothing more fires at expiry. Ransom or rescue removes them before "Rescued" is added.~~ **Superseded by `KIDNAP.md` 4.1 and 4.2:** kidnapped thoughts at `colonist_taken`, removed when the colonist comes home.

## 7. Settings (`/foundry config`, CFG-rules conventions)

Flat fields on `Rules` (`core/rules.rs`), `serde(default)`, added to `KEYS`. This replaces B-9's `RaidRules` sub-struct.

| Key | Default | Range | Source |
|---|---|---|---|
| `raids_enabled` | true | bool | SC `enablecolonyraids` |
| `raid_difficulty` | 5 | 0..10 | SC `raidDifficulty` |
| `raid_max_raiders` | 24 | 6..80 | SC `maxRaiders` (80) |
| `raid_night_only` | true | bool | [Foundry] |
| `raid_kidnapping` | true | bool | [Foundry] |
| `raid_min_nights` | 10 | 1..30 | SC |
| `raid_average_nights` | 14 | 1..50 | SC |
| `raid_break_blocks` | true | bool | SC `raidersbreakblocks` |
| `raid_break_doors` | true | bool | SC `raidersbreakdoors` |

Commands: `/foundry raids status` (level, difficulty, nights since, next), `/foundry raids on|off` (per camp), `/foundry raid [culture] [amount]` (op; skips the schedule and level check, refuses on peaceful), `/foundry raid end` (op).
**Peaceful** never raids: `can_raid` refuses, the entity types set `allowed_in_peaceful: false`, and switching to peaceful ends an active raid (no difficulty change).

## 8. Moods

Existing hooks cover most of it; no new death code.
* Killed by raiders: the normal death path calls `on_colonist_died` (Colonist died, witnessed, friend/rival).
* Carried off: ~~`on_colonist_lost`~~ **superseded by `KIDNAP.md` 4.1** (kidnapped thoughts) via `colonist_taken`. Brought back: `on_colonist_rescued` (+18 raw, 30 d).
* Guest dies: `on_guest_died`.
* New: **"We held off the raid"** +3 raw, 3 days, stack 1, all colonists, when `lost == 0` (MC: `raidwithoutdeath` happiness 2.0 for 3 days, RM:1080; the mood value is a Foundry mapping).
* New: **"Raiders broke us"** -4 raw, 3 days, when a raid ends by the 50% mercy rule [Foundry].
* Chronicle `What::Raid` records start and result.

## 9. Sunrise mapping and API check

| Need | SDK (814d486) |
|---|---|
| Raider types | `data/<ns>/sunrise/entity_type/*.json`; living templates include `zombie`, `skeleton`, `drowned` (`sunrise-mod-package/src/content.rs:1189`) |
| Custom goals (walk, flee, climb, kidnap) | `register_goals` hook / `Registrar::entity_part`, `Goal` trait, `GoalContext::move_to/move_to_path/set_target/jump` (`sunrise-mod-vocab/src/entity/goals.rs`, `parts/entities.rs:111`) |
| Removing template goals | `mob.remove_goal/remove_target_goal` (flee_sun, restrict_sun, wolf avoidance, golem and turtle targets) |
| Spawn, stats, gear | `level.spawn_mob`, `set_attribute_base`, `set_health`, `set_equipment`, `set_persistence_required` |
| Look | client entity layer over a hidden body, as `engine/citizens.rs:1100-1125` |
| Damage, death, drops | `living_incoming_damage`, `living_damage_post`, `living_death`, `living_drops`, `entity_roll_death_loot` |
| Zombie to drowned | cancel in `living_conversion_pre` |
| Right-click, unload | `entity_interact`, `entity_leave_level` |
| Boss bar, sounds, particles | `create_boss_bar` family, `player_play_sound`, `sounds.json` |
| Locator marker | `waypoint_transmit_range` attribute (mobs transmit when above 0, `extra_server.rs` `transmit_range`), `set_waypoint_color` |
| Blocks | `level.set_block` (ladders, leaves, fires, ships) |

**No API gap blocks this spec.** Three things to prove first on the PC (slice R1), each with a fallback that already exists:
1. A mod type on the zombie/skeleton template should not burn by day, because burning keys on the `minecraft:burn_in_daylight` tag by type id (`sunrise-sim/src/mobs/ai.rs:4162`). If it does burn: `[[native.mixin]]` on `sun_burn_tick`, documented there for this purpose.
2. The locator bar shows a mob given a transmit range. If not: the boss bar direction and glow remain, and file an engine parity issue.
3. `living_drops` can replace the template's drops for a mod type.

Issue/PR search (public API, 2026-12-07 review): nothing open blocks this. Daylight opt-out (#3831) and peaceful opt-out (#3816) are closed; the replaceable `sun_burn_tick` (#4692) is at the pin. Mob pathing up ladders has no issue; the climb goal covers it.

## 10. Performance

* No world or entity scans for raids: the roster holds uuids; resolve with `entity_by_uuid`.
* At most one active raid per camp; live raiders, tier extras included, capped by `raid_max_raiders + 1` (ships: `2 x spawners + 10`, also clamped to it).
* Raid logic every 20 ticks; raider thinking is staggered by `handle % 20`; at most **4 new path requests per tick** per raid.
* Event update (landings, respawns) every 500 ticks, as MC.
* Spawn search: at most 8 x 10 loaded checks plus one 30-block floor search; the ship fit test exits early past 15% bad cells.
* Raider vs raider and defender distances are over the roster and colonist list only.
* Gate: 24 raiders and 10 colonists keep 20 TPS on the PC.

## 11. Data, slices, tests

Saved on `Camp` (all `#[serde(default)]`): `raids: RaidState { difficulty: u8 = 7, nights_since, extra_days, next, enabled, history (cap 8), active: Option<ActiveRaid> }`, `raid_ai: RaidAi`, `kidnapped: Vec<KidnappedRecord>`. `ActiveRaid { culture, faction, started, nights_left, phase, points: Vec<RaidPoint { spawn, waypoints, horde counts, members, campfires/spawners, restore list }>, lost, dead_raiders }`. Faction: section 1.5 (FACTIONS-EVO replaces B-9's 3:1 pick).

### Slices
R0 merges first and **creates every shared hook and empty stub module**, so later lanes edit only their own files. That includes:
* the `World` trait methods in `mod.rs`, each forwarded in `engine/world.rs` to a function in the owning lane's engine file;
* the `camp.rs` calls into `defence.rs` (threat list, guard assignment, shelter) and `kidnap.rs`;
* stubs `core/raid_fire.rs` (RAIDS R4, using FIRE F1 numbers) and `engine/kidnap_world.rs` (R6), and the `RaidMods` seam;
* a NOTICE entry for the ported MineColonies raid logic. R1 and R8 add their asset lines to NOTICE.

`core/rules.rs` (and its `KEYS` length) is also edited by FACTIONS-EVO E1 and FIRE F1: merge in marked blocks.

| # | Slice | Size | Owns | Needs |
|---|---|---|---|---|
| R0 | Scheduler, level, size, composition, culture choice, spawn-point maths, state, `Rules` keys, camp/lib/world hook lines, stubs | M | `core/raids.rs`, `core/tests/raids_tests.rs`; one-time edits to `mod.rs`, `camp.rs`, `tests.rs`, `rules.rs`, `lib.rs`, `engine/mod.rs`, `engine/world.rs`, NOTICE | - |
| R1 | Raider types and assets: 15 entity types, models, textures, items, loot, sounds, lang, spawn with stats and gear, renderer; the three PC probes | L | `tools/import_raiders.py`, `engine/raiders.rs`, `engine/raider_render.rs`, new data and assets | R0 |
| R2 | Raid runtime: start, campfires, preparation, counts, respawn, end, messages, horn, boss bar, marker, adaptive history | L | `core/raid_run.rs`, `engine/raid_world.rs`, tests | R0 |
| R3 | Raider movement: waypoints, building targets, stuck ladder, climbing, doors, breaking, restore | M | `core/raid_move.rs`, `engine/raider_goals.rs`, tests | R0, R1 |
| R4 | Fate: death hook, corpses, drops, damage rules, downed roll, capture mapping, flight, loot, bleed-out | M | `core/raid_fate.rs`, `engine/raid_damage.rs`, `prison.rs` (`of_entity` only), tests | R0 |
| R5 | Guards and shelter: roster threats, stay up, double up, alerts, rally | M | `core/defence.rs`, tests | R0 |
| R6 | Kidnapping, one-day ransom, kidnapped thoughts (`KIDNAP.md` 0.1; ~~rescue site~~), raid thoughts | M | `core/kidnap.rs`, `engine/kidnap_world.rs`, tests; two defs in `death_thoughts.rs` | R2, R4 |
| R7 | Commands, status, config text, guide page, German | S | `engine/commands.rs` (marked block, incl. `ransom` and `rally`), `engine/guide_pages.rs` | R2, R5, R6 |
| R8 | Pirate and Norse ships | L | `core/raid_ships.rs`, `tools/import_ships.py`, ship data, tests | R2 |
| R9 | World raider camps: spawners hold Foundry raiders (`RAIDERS` map), camp stroll in a ±10 x ±5 box every 30 s (`CampWalkAI`), no raid ties | S | `tools/import_worldgen.py`, camp structures | R1 |
| R10 | PC proof and fixes | S | test script only | R1-R7 |

### Unit tests (seeded RNG, mock world)
* **R0:** `raid_level_formula` (8 colonists, 10 beds, no skills, tiers 1/2/3/5, 5 research: `floor((40+5+5+6+10+15) x 0.8) = 64`); `below_75_is_too_small`; `amount_formula` (level 120, diffMod 1: 2 at rand 0, 3 at rand 1; easy halves, hard x1.5; cap and spawnAdjust); `adaptive_step` (20% lost: 7 to 6, extra 6; 40%: 5; 3%: 8; clamps); `raid_this_night` (9 false, 10 about 1/4, 17 true, min >= average does not divide by zero); `can_raid_refusals`; `horde_composition` (n 1, 2, 10, 24); `culture_table`; `spawn_point_distance`; `big_raid_splits_at_20`; `state_round_trip_and_old_save`; `raid_start_resets_nights_and_adapts_next_nightfall`; `evo_zero_is_identity` (also with `min_nights` 1, `average_nights` 2); `faction_sets_culture`.
* **R1:** `fifteen_ids_have_type_loot_texture_lang`; `stat_formula`; `per_unit_stats`.
* **R2:** `prep_ends_on_hit_or_timer`; `ends_below_ten_percent`; `fourth_nightfall_ends`; `mercy_over_half`; `peaceful_ends_raid`; `unloaded_respawns_captured_does_not`.
* **R3:** `stuck_levels_in_order`; `never_breaks_protected`; `door_break_chance`; `placed_ladders_restored`; `path_budget_per_tick`.
* **R4:** `player_damage_scaling` (d 7, max 100: 21); `env_floor`; `death_leaves_corpse_once_and_caps`; `roll_once_per_handle`; `captured_leaves_roster`; `flee_exit_despawns`.
* **R5:** `roster_threats_beyond_32`; `lost_guard_counts_one`; `surplus_guards_double_up`; `four_nearest_alerted`; `civilians_shelter`.
* **R6:** `carrier_death_frees_captive`; `taken_only_on_exit`; `record_round_trip`; `ransom_restores_with_rescued`; ~~`expiry_drops_record_without_second_thought`~~ `expiry_keeps_record_without_second_demand`; `a_kidnapped_colonist_is_missed` (replaces `a_kidnapped_colonist_is_lost`); `kidnapping_off`.
* **R7:** `each_raid_key_ranged`.
* **R8:** `fit_needs_85_percent_and_depth`; `size_table`; `spawner_removed_per_kill_threshold`; `blocks_restored`.

### PC proof (step `raids`, easy then normal; screenshots in `evidence/`)
Setup: camp with 3 hired guards, a warden's hut with a free cot, a wall with a door, and a **raid level of at least 75** (for example 8 colonists with 8 home beds and 8 level-1 buildings = 80; check `/foundry raids status`), else step 1 never raids. A natural raid at that level is only 2-3 raiders, so after step 1 force `/foundry raid barbarian 10` for steps 2-6. Player in creative or healed; a safe test world.
1. `/foundry config raid_min_nights 1`, `raid_average_nights 2`, then let night fall: **a raid arrives by itself**, with chat, horn, boss bar and marker (`raid-1-arrival.png`).
2. Raiders leave the campfires and walk in; wall: ladders appear (`raid-2-wall.png`).
3. **Guards fight** them (`raid-3-guards.png`).
4. **A raider dies and leaves a corpse** (`raid-4-corpse.png`; `/foundry corpses` lists it).
5. **A downed raider is captured:** hit one with bare hands to a third; it lies; a colonist carries it to the cell (`raid-5-capture.png`).
6. The rest flee or die; end message, difficulty changes at the next night (`/foundry raids status`).
7. Kidnap: leave a downed colonist alone, see the carry, the demand, `/foundry ransom pay`.
8. Ship: `/foundry raid pirate 12` on a shore (`raid-6-ship.png`); ship blocks restored afterwards.
9. Peaceful refuses; TPS stays 20 with 24 raiders.

## 12. Changes from B-9, and not built

Changed: five MC cultures replace pillager/vindicator/evoker; ships are built; `maxColonists` is beds; the 50% mercy delay added; despawn 36000 ticks (MC) instead of one day; flat config keys; owned files per section 11. `World::spawn_raiders` keeps serving the refugee event until R2 moves it to barbarians.

Not built: drowned-pirate underwater raids, sky raiders, spies (barracks gold), mercenaries, ancient tomes, the fire-arrow item (burning raider arrows are in 2.7), MC's burning 10-damage shot at flying targets, raider damage enchantment, gates, custom damage-type death messages, JourneyMap.

## 13. FEATURES.md row proposals (integrator numbers them; current last row is 95)

| # | Area | Feature |
|---|---|---|
| 96 | Raids | Night scheduler, raid level, size and adaptive difficulty (MineColonies) |
| 97 | Raids | Five raider cultures with MineColonies models, textures, gear and loot |
| 98 | Raids | Raid flow: campfires, march, warnings, horn, boss bar, locator marker, end |
| 99 | Raids | Raiders climb walls with ladders and break doors |
| 100 | Raids | Pirate and Norse ship raids |
| 101 | Raids | Guards answer raids (alerts, rally); civilians shelter |
| 102 | Raids | Raider corpses, downed capture, morale flight, kidnapping with ransom or rescue |
| 103 | Raids | Raid settings and `/foundry raid(s)` commands |

Rows 39, 79 and 86 gain evidence from R5, R2 and R6.
