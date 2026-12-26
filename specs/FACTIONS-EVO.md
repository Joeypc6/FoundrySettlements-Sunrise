# FACTIONS-EVO: global evolution, the colony sim factions, endless faction colonies, factions window

Owner order (2026-12-07, verbatim): "factions which are already generate coloines in the seed needs to have global evo something similar to https://wiki.factorio.com/enemies#Evolution and colony-sim wiki "Factions" with UI for factions we shouldn't cap faction colonies though. it needs to be infinte as Minecraft is a sandbox."

Builds on: B-2 (`core/factions.rs`), B-3, B-6, B-8, RAIDS.md (`d12beedd`, supersedes B-9), W1-abandoned.md, CFG-rules.md, the window kit (`core/ui/`, `engine/window.rs`). SDK pin `814d486`.

## 0. What exists today (read 2026-12-07)

- `FactionBook` per camp: four factions (settlement, guild, rough union, pirates), goodwill -100..100, hysteresis status (hostile <= -75, neutral again >= 0, ally >= 75, ally lost <= 0), daily drift. These are the colony sim's numbers and stay.
- Goodwill events wired: prisoner release (`jail.rs:468`), capture/arrest to <= -76 (`jail.rs:322`), organ harvest from a non-hostile prisoner, -20 (`Camp::note_harvest`, `death_thoughts.rs:213`).
- Defined but **not wired**: `add_trade`, `gift`, `call`, `damage_delta`, `STRIP_DOWNED`, `KILL_ALLIED_VISITOR`, `RESCUED_RETURNED`, `REQUEST_FULFILLED`, `KILL_LEAD_TRADER`. `traders.rs` still uses the old `trade.goodwill` (B-6 is not built).
- World generation: MineColonies' structures, imported by `tools/import_worldgen.py`. `empty_colony` set (12 styles, spacing 95 chunks, separation 45, salt 1225566777); `amazon_camp`, `barbarian_camp`, `desert_camp` (55/25, salt 1223366777); `ship` (55/25, salt 1225566777). They are plain structures: no owner, no record.
- Raids are not built; `RAIDS.md` specifies them (MineColonies cultures and units, flat `raid_*` rules).

## 1. Decisions in this spec (each marked [F] = Foundry choice where no source gives it)

1. Factions are a fixed **world roster**; their colonies are unlimited.
2. Goodwill stays **per camp** (as saved today). An act by a player applies to every camp that player owns or manages [F].
3. Evolution has Factorio's shape: a marginal increase is multiplied by `(1 - evo)^2` (https://wiki.factorio.com/enemies#Evolution; root decision 2026-12-07).
4. Faction storage is files under `ServerHost::world_dir()`, one per region, not the level attachment (which is one blob loaded whole).

## 2. Global evolution

### 2.1 Maths (`core/evolution.rs`, pure)
Store the weighted raw sums, not the factor:

`Evolution { time: f64, colony: f64, industry: f64, fighting: f64 }`, `S` = their sum, **`evo = S / (1 + S)`** (Factorio's own squashing function).

Adding a small `dS = weight x amount` raises `evo` by `(1 - evo)^2 x dS`. It never reaches 1, never falls, does not depend on the order of inputs, and a lazy catch-up of 100 days equals 100 daily steps. Sums only grow; changing a weight affects only later input.
Breakdown shown per source: `evo x source / S` (all 0 when `S = 0`).

### 2.2 Inputs and default weights
One world-wide update per game day (24000 ticks of `game_time`; sleeping and `/time set` don't count).

| Source | Amount per day | Default weight | Config key (integer, millionths) |
|---|---|---|---|
| Time | 1 day, only while at least one colony exists | 0.0066 per day | `evolution_time_weight` = 6600 |
| Colony growth and wealth | points/10; points = adult colonists + sum of building levels + wealth in emeralds / 100. Largest camp counts fully, every other camp 25% [F] | 0.0010 per 10 points | `evolution_colony_weight` = 1000 |
| Industry ("pollution") | points/1000; block placed on a claim (player or colonist) 1, furnace/blast/smoker smelt on a claim 2, each colonist with a job 20 per day. Capped at 5000 points per day world-wide | 0.0084 per 1000 points | `evolution_industry_weight` = 8400, `evolution_industry_daily_cap` = 5000 |
| Faction colony or camp destroyed | count | 0.029 | `evolution_destroy_weight` = 29000 |
| Faction member killed by a player or colonist (raiders included) | count | 0.00072 | `evolution_kill_weight` = 720 |

Wealth in emeralds = (`traders::value` of stockpile contents, which is in tenths of an emerald and `None` for unsold items, plus room wealth from `core/wealth.rs`, which is in silver) / 10 (`SILVER_PER_EMERALD`). `furnace_smelt` carries no dimension: a smelt is matched to a claim by x/z only [F]. `evolution_enabled` (default true) freezes all sums when false. Peaceful difficulty still evolves (as Factorio's peaceful mode does); raids stay off.

### 2.3 Calibration: evo = 0.50 at about day 60
Day 60 is 20 hours of play, long enough to pass every lower tier with one colony and short enough that a sandbox world sees iron-age raiders in its first weeks. With `evo = S / (1 + S)`, 0.50 needs `S = 1`. All weights are config keys, so a server can move this.

| Source | "Normal play" assumed over 60 days | S |
|---|---|---|
| Time | 60 days | 0.396 |
| Colony | 40 points/day on average (about 10 colonists, 20 building levels, 1000 emeralds) | 0.240 |
| Industry | 500 points/day (150 blocks, 100 smelts, 8 workers) | 0.252 |
| Fighting | 2 colonies destroyed, 60 members killed | 0.101 |
| **Total** | | **0.989 → evo 0.497** |

At that rate the tiers start at about day 15 (0.2), 40 (0.4), 90 (0.6), 245 (0.8) and 545 (0.9): the long Factorio tail. Day 120 is about 0.66, day 200 about 0.77. An idle world (time only) reaches 0.28 at day 60 and 0.50 at day 150.

### 2.4 What evolution does
`pub fn tier(evo) -> u8` and `pub fn raid_mods(evo) -> RaidMods`. **The raid code (RAIDS.md) reads `raid_mods`**; RAIDS' formulas stay and are modified as below.

| evo | Tier | Name | Armour added to faction fighters | Quality (`beauty::Quality`) | Extra raiders, on top of the horde |
|---|---|---|---|---|---|
| 0.00 | 0 | Rough | none | Poor | none |
| 0.20 | 1 | Medieval | chainmail helmet and chestplate | Normal | none |
| 0.40 | 2 | Iron | iron helmet and chestplate | Good | one witch and one evoker when `amount >= 10` |
| 0.60 | 3 | Veteran | full iron, weapons enchanted | Excellent | + one ravager per 12 raiders |
| 0.80 | 4 | Elite | diamond | Masterwork | ravagers get riders; 1 chief per 20 raiders (at least one) has double health |
| 0.90 | 5 | Apex | diamond; chiefs in netherite | Legendary on chiefs | 1 chief per 10 raiders (at least one) has double health |

**Raider types stay MineColonies' at every tier** (lead decision on RAIDS review O2): each culture keeps its own units, shares (10% chiefs, 30% archers), stats, loot and ship raids, so tier 0 is RAIDS section 2 unchanged. Witch, evoker and ravager are only extras unlocked at the higher tiers, never replacements; the double health upgrades the horde's own chiefs. Units, hand weapons and the armour RAIDS already gives chiefs stay MineColonies'; a piece RAIDS sets is only replaced by a better one.

Faction tech tier = `tier(evo)`, minus 1 (floor 0) for tribes and barbarians. A colony's tier never goes down.

`RaidMods { size_mult: 1 + 1.5 x evo, nights_mult: 1 - 0.5 x evo, tier }`. `size_mult` multiplies inside RAIDS 1.2's `floor(...)`, before the `raid_max_raiders` cap. `average_nights = max(min(5, raid_average_nights), round(raid_average_nights x nights_mult))` and `min_nights = max(min(3, raid_min_nights), round(raid_min_nights x nights_mult))`: the floors 5 and 3 never raise a lower configured value (tests), and `evo = 0` gives the configured values exactly. With the defaults 14/10: at 0.5 size x1.75, nights 11/8; at 0.9 x2.35, 8/6.

### 2.5 Showing it
Factions window (section 7). `/foundry evolution` (anyone): `Evolution 0.372 (Medieval): time 0.152, colony 0.093, industry 0.101, fighting 0.026`. `/foundry evolution set <permille>` (op 2, tests only; may lower). One chat line to all when a tier is crossed.

## 3. Factions

### 3.1 World roster (ids 0-3 keep today's meaning, so saved `Option<u8>` faction ids stay valid)

| Id | `FactionKind` | Type | Start / natural | MineColonies culture | Leader title | Colour | Trades |
|---|---|---|---|---|---|---|---|
| 0 | CivilSettlement | friendly settlers | 0 / -50..50 | abandoned-colony styles | Mayor | blue | bulk, exotic, slaver |
| 1 | CivilGuild | friendly settlers | 0 / -50..50 | abandoned-colony styles | Guildmaster | green | bulk, exotic |
| 2 | RoughUnion | rough outlanders | -85 / -100..-80 | abandoned-colony styles | Boss | brown | combat |
| 3 | Pirates | permanent enemy, locked -100 | -100 | pirates (ships), drowned pirates | Captain | black | none |
| 4 | GentleTribe (new) | tribal | 0 / -50..50 | abandoned-colony styles (incan, shire) | Elder | lime | bulk |
| 5 | FierceTribe (new) | tribal | -85 / -100..-80 | Amazons (`amazon_camp`) | War chief | purple | combat |
| 6 | Barbarians (new) | permanent enemy | locked -100 | barbarians (`barbarian_camp`) | Chieftain | red | none |
| 7 | DesertRaiders (new) | permanent enemy | locked -100 | Egyptians (`desert_camp`) | Pharaoh | yellow | none |
| 8 | Norsemen (new) | permanent enemy | locked -100 | Norsemen (ships) | Jarl | light_gray | none |

Each faction: name (24-name list per kind, seeded by **world seed**), leader name, an **ideology** of 2 precepts (below), colour, banner item (`minecraft:<colour>_banner`). `FactionKind` variants are appended (serde names, old saves load); `FactionBook::ensure` also appends missing ids at their start goodwill. Migration: the world roster adopts the names already saved in the first loaded camp for ids 0-3; other camps' books take the roster's names.

Ideology (two precepts per faction, seeded, never both of an opposite pair; the window calls them "Beliefs") [F]:

| Precept | Effect |
|---|---|
| Mercantile | trade goodwill x1.25 |
| Proud | losses from damage and killing x1.25 |
| Forgiving | upward drift x2 |
| Vindictive | upward drift x0.5 (opposite of Forgiving) |
| Body purist | organ penalty x2 |
| Warlike | raid pick weight x1.5, defenders +2 |
| Isolationist | gifts x0.75 |
| Industrious | colony growth rate x1.25, expansion chance x1.25 |

Leader NPC: a named, tagged entity at the faction's seat (the first inhabited colony of that faction any player discovers). If killed: goodwill -25 [F], a successor is named after 3 days.

### 3.2 Relations between factions
Static, derived from the world seed [F]: permanent enemies are hostile to every non-permanent faction and to each other with 50% per pair; friendly-settler/gentle pairs are ally (25%) or neutral; rough/fierce are hostile to a friendly faction with 60%, else neutral. Symmetric. Used by the window, by destruction rewards and by allied help.

### 3.3 Goodwill events (all in `factions.rs`; colony-sim wiki "Factions" values unless [F])

| Event | Change | State / where to wire |
|---|---|---|
| Release healthy prisoner | +12, +15 toward natural | wired (`jail.rs`) |
| Return a rescued member healthy | +16 | `events.rs` (B-8 send home) |
| Fulfil a trade request | +12 | constant only; wire when requests from factions exist |
| Trade | +1 per 500 silver (50 emeralds) | `traders.rs` (B-6) |
| Gift | 1 per 40 silver below 0, taper to 1 per 160 at 75+; +25% when it moves toward natural | `traders.rs` + the window's Gift button |
| Call a caravan | -15, once per 4 days | `traders.rs` (B-6) |
| Damage a member | ranged hp x1.5, melee hp x2 | engine hit hook on tagged members |
| Kill an allied visitor | -5 | `events.rs` guest_lost |
| Kill the lead trader | -20 [F] | `traders::caravan_lost` |
| Strip a downed member | -40 | strip action on guests and members |
| Harvest organs/limbs | -20 | wired for prisoners; also for downed members |
| Arrest or capture a neutral/allied member | set to <= -76 | wired |
| Execute a prisoner of a non-hostile faction | -20 [F] | `jail.rs` Execute order |
| Loot a chest in an inhabited colony | -5 per chest, once per chest [F] | engine container hook |
| Destroy their colony (hall broken or no one left) | set to <= -76, then -25 [F] | section 5.6 |
| Destroy a raider camp | +8 to non-hostile factions at war with them that have a known colony within 4096 blocks | section 5.6 |
| Destroy an enemy faction's colony | +20 to the same set | section 5.6 |

Locked factions never move. Drift unchanged (-0.4/day above the natural maximum, +0.2/day below the natural minimum). Each camp keeps the last 8 changes per faction (`Faction.recent: Vec<Change { day, delta, why: Why }>`, `serde(default)`).

### 3.4 Allies and enemies
- Caravans: any non-hostile faction (B-6 `visit_chance`, capped at its four-faction row); allies weighted x2 [F].
- Allied help: when a raid starts and an ally has a known colony within 2048 blocks, 50% chance that `2 + 2 x tier` of its fighters arrive at the colony edge after 60-120 s and leave when the raid ends; at most once per 4 days [F].
- Raid faction (replaces the faction line of RAIDS 11): RAIDS 2.1 rolls the culture; culture to faction: pirates 3, Norsemen 8, Egyptians 7, Amazons 5, barbarians 6 (2, the rough union, fights with barbarian units). If a hostile faction has a known colony within 4096 blocks, with 50% (75% when Warlike) its culture replaces the roll (ship raids still need water). A roll whose faction is not hostile to the camp becomes barbarians. No colony needs to exist for a raid.

## 4. Storage (`engine/regions.rs`)

`<world_dir>/foundry_settlements/world.json`: version, `Evolution`, **faction clock** (`u64`, advances by `debug_faction_speed` per game tick, never goes back), day counter, today's industry/kill counters, roster (9 rows: names, leaders, ideology, seats). Nothing in it grows with the world.
`<world_dir>/foundry_settlements/regions/r.<rx>.<rz>.json`: one **region** = 128 x 128 chunks (2048 blocks): `RegionState { version, expanded_to: u64, sites: Vec<Site>, empty_cells: Vec<SiteKey> }`. All site times are faction-clock ticks.

```
SiteKey = Seed { set: u8, cx: i32, cz: i32 } | Founded { epoch: u32, n: u8 }   // unique within its region; no global counter
Site { key, pos: [i32;2], y: Option<i32>, faction: u8, state: SiteState, name: String, style: String,
       population: f32, wealth: f32, tier: u8, last_tick: u64, ruined_at: Option<u64>, built: u16, looted: Vec<[i32;3]> (<= 32) }
SiteState = Planned | Inhabited | Abandoned | Ruined | Claimed
```

Rules: every field `serde(default)`; write to a temp file then rename; write dirty files on `level_save`, on unload and every `SAVE_EVERY`; a region is read only when a player is in it or in a neighbouring region and dropped after 5 minutes without one; **nothing ever lists or reads the whole folder**. An unreadable file is renamed `.bad` and logged, never overwritten silently. A region holds at most a few dozen sites (seed cells plus the 400-block spacing of 5.4), so a file stays under about 64 KB and the loaded set is bounded by the number of players. A dirty region is written before it is dropped. The faction tick runs before the `state.camps.is_empty()` early return in `engine/mod.rs`.

## 5. Endless faction colonies

### 5.1 Seed colonies (already infinite)
The structure sets already place colonies and camps without end. `core/sites.rs` reproduces vanilla `random_spread` (linear) so the mod knows candidates without loading chunks:
`s = rx x 341873128712 + rz x 132897987541 + seed + salt` (wrapping i64), Java `Random(s)`, `limit = spacing - separation`, `chunk = r x spacing + nextInt(limit)` for x then z. Seed from `level_seed`. Spacing/separation/salt are constants checked by a unit test against the JSON files. The three raider camp sets share spacing and salt, so they share candidate chunks; the biome decides which (if any) starts.

A candidate is only an attempt (biome may refuse it). Confirm with `level_find_nearest_structure(tag, StructureSearch::new(candidate, 0))`, one tag per set (`data/foundry_settlements/tags/worldgen/structure/<set>.json`); it builds the start without loading chunks. Budget: 2 probes per second, results cached in the region file (`empty_cells` for refusals). The SDK documents `radius` as rings of placement cells, so 0 is the origin's cell; **still check on PC** (compare with `/locate`); if not, fall back to confirming with `structures_at` when the chunk is loaded.

### 5.2 Who owns a seed colony
Deterministic from `hash(seed, set, cx, cz)`:
- `empty_colony` sites: `faction_inhabited_percent` (default 70) are **Inhabited** by faction 0, 1, 2 or 4 (weights 35/25/20/20; incan and shire favour 4); the rest stay **Abandoned** (W1 reactivate flow unchanged).
- `barbarian_camp` → 6; `desert_camp` → 7; `amazon_camp` → 5; `ship` → 3 or 8 (50/50).
- Name from the faction's list + site hash.

An inhabited colony's town hall **refuses the W1 claim** ("%s lives here"). This check does not wait for a probe: on hall use or break it computes the candidate cells around the hall and their owners (pure), loading the region at once. Chunks generated before this update keep whatever stands there: a site whose hall is already claimed by a player becomes `Claimed`.

### 5.3 Abstract life and lazy advance
Far colonies are numbers. `advance(site, now, evo)` (`now` = faction clock) on region load and before any read; closed form, so it costs the same after 1 day or 10 000:
- `d = now.saturating_sub(last_tick) / 24000`, then `last_tick = now`
- `tier = max(tier, faction_tier(evo))`
- colonies: `K = 12 + 4 x tier`; camps: `K = 8 + 3 x tier`
- `population = K - (K - population) x exp(-0.05 x d)`
- `target = population x (50 + 25 x tier)`; `wealth = target - (target - wealth) x exp(-0.03 x d)`
- Ruined sites do not grow. (Splitting an interval gives the same result while the tier is unchanged.)
New seed sites start at `population = 0.6 x K`, `last_tick = 0`, so a colony found late in the world is already grown.

### 5.4 Founding, growth, resettlement
Per region, in 10-day **epochs** (`faction_expansion_days`, 0 = off), epoch `e` covering faction-clock days from `e x 10`. A region runs **every** epoch from `expanded_to` to now, at most 36 per server tick (no catch-up spike, nothing skipped). Rolls come from `hash(seed, region, e, try)`. Founding reads only pure inputs (seed candidates of this region and its 8 neighbours with their hashed owners) and this region's own sites, never a neighbour's file or a probe result, so it does not depend on load or visit order:
- Found: `faction_expansion_percent` (15%) that a faction owning an inhabited seed candidate in the 3x3, or a site of this region, founds a colony or camp (`Planned`, `Founded { epoch: e, n }`). The spot is >= 200 blocks inside the region's edges (so founded sites of two regions are >= 400 apart), >= 400 blocks from every seed candidate and every site of this region, >= 8 chunks beyond every player claim and >= 256 blocks from world spawn; up to 8 tries. Claims are the only player-made input.
- Resettle: a site ruined for >= 20 days (`faction_resettle_days`) has 25% per epoch to be resettled (same or enemy faction), population `0.25 x K`.
There is **no world cap and no per-faction cap**. The only limit is spacing (400 blocks), which is density, not a total.

### 5.5 Building them in the world
A `Planned` or resettled site is built when its footprint chunks are loaded (`level_place_template` refuses otherwise) and no player is within 48 blocks: surface from `level_visit_surface_heights`, refuse slopes over 6 blocks or water over 20% (pick again), then `level_place_template` of the style's town hall, then houses, farm, guard tower on a fixed ring layout [F]; one template per tick **for the whole server** (a queue, nearest first). Raider camps place their camp template. `built` counts pieces so a restart resumes. Growth adds one piece when `population >= 4 + 3 x built` (max 10 pieces; a tier 0 colony reaches its third). `level_place_template` runs no processors, so `tools/make_faction_pieces.py` writes jigsaw-free copies of the pieces (each jigsaw replaced by its `final_state`).

### 5.6 Presence, damage and destruction (only near players)
A site is **active** when its centre chunk is loaded and a player is within 192 blocks. Then it has `min(floor(population), faction_npcs_per_site = 12)` tagged NPCs (attachment on `Holder::Entity`: faction, site): colony members use the colonist entity with the faction colour, guards `1 + tier` of them; camp members are the culture mobs with tier gear. They are discarded when the site deactivates. The colonist type is made persistent on join, so each NPC also carries its activation number: one that joins from disk with a stale number is discarded (no duplicates after a restart or an early chunk unload). Discarding is not a death. This is a presence, not the MineColonies job simulation: they stand, wander, defend.
- A killed member: population -1, goodwill (damage rule), evolution kill input.
- Colony destroyed: town hall broken by a player, or population < 1. Camp destroyed: population < 1. State `Ruined`, evolution destroy input, goodwill rows in 3.3. A ruined colony's blocks stay.
Hooks that see breaks and deaths must follow the existing deferral rule (`state::try_with_state` / `defer`).

### 5.7 Discovery
A site becomes **known** to a camp when one of its owners/officers comes within 256 blocks, or an allied caravan reveals the nearest unknown site of its faction. `Camp.known: Vec<Known { key, pos, faction, name, state, seen_day }>`, at most 64 per camp, the farthest-and-oldest forgotten first. This is the window's memory only; it limits no colony.

## 6. Config (`/foundry config`, add to `Rules`; ranges)

| Key | Default | Range |
|---|---|---|
| `evolution_enabled` | true | bool |
| `evolution_time_weight` | 6600 | 0..1000000 |
| `evolution_colony_weight` | 1000 | 0..1000000 |
| `evolution_industry_weight` | 8400 | 0..1000000 |
| `evolution_industry_daily_cap` | 5000 | 0..1000000 |
| `evolution_destroy_weight` | 29000 | 0..1000000 |
| `evolution_kill_weight` | 720 | 0..1000000 |
| `factions_enabled` (NPCs, founding, discovery) | true | bool |
| `faction_inhabited_percent` | 70 | 0..100 |
| `faction_expansion_days` | 10 | 0..1000 |
| `faction_expansion_percent` | 15 | 0..100 |
| `faction_resettle_days` | 20 | 1..1000 |
| `faction_npcs_per_site` | 12 | 0..32 |
| `debug_faction_speed` (faction-clock ticks per game tick) | 1 | 1..1000 |

`KEYS` is a fixed-size array: update its length, and add the `int_mut` / `bool_mut` arms. RAIDS adds keys to the same array.

## 7. Factions window (drawn, no chest menu)

Opened from the town hall overview (new fifth button, `Link::Factions`, row 7; the event list under it drops from 5 lines to 3 so it clears Close) and `/foundry factions` (players). `/foundry factions list` keeps the text output for scripts (B-2's PC step changes to it). A player with no colony sees the roster and evolution without goodwill; today every window is built from a `Camp`, so U1 adds that campless path.

`Screen::Factions { faction: u8, pane: u8 }`, `Body::Factions(FactionsView)`, a book-only window like Research (`BOOK_SIZE` 374 x 243), bump the wire `VERSION`. New actions: `Act::FactionSelect = 76` (row = list row), `Act::FactionPane = 77` (0 recent, 1 relations, 2 colonies), `Act::FactionGift = 78`; `Back` goes to `Screen::Camp`. If the RAIDS lane takes these numbers first, use the next free ones in 64-127.

```
x=25 (LEFT_PAGE, w 148)                    x=201 (RIGHT_PAGE, w 148)
y26  "Factions"                            y26  [banner 16x16] Oakhaven
y48  Evolution 0.37 - Medieval             y48  Mayor Edda Thorn
y60  [bar 148x7, ticks .2 .4 .6 .8 .9]     y58  Friendly settlers - tech: Medieval
y70  Time      0.15                        y70  [goodwill bar 148x9, -100..100, marks -75/0/75]
y79  Colony    0.09                        y82  +14 Neutral            Mercantile, Forgiving
y88  Industry  0.10                        y94  [Recent 44x16 @201][Relations 44x16 @253][Known 44x16 @305]
y97  Fighting  0.03                        y114 list [201,114,140,90], rows 11, track x343 w6
y112 9 rows [25,118,148,90], 10 each, no scroll recent:    "Day 12  +12  released a prisoner"
     Oakhaven          +14 (status colour)      relations: "Crow Hill Folk        Hostile"
                                                colonies:  "Millbrook  1240 m NE  inhabited"
                                            y214 [Back 44x16 @201]        [Gift 44x16 @305]
```
The kit scrolls one list per window (`compose::list_geom`): that is the right pane's. Goodwill bar fill: `BAD` hostile, `MUTED` neutral, `GOOD` ally. Distance and 8-point direction from the town hall. Tooltips: the evolution bar says what the current tier unlocks and the next threshold; a locked faction says "Never changes their mind". Gift gives one stack of emeralds from the player's inventory. The server resolves every row against its own `Targets`; Gift needs `Action::ManageHuts` (`click_needs`' default; there is no trade action). All strings through lang keys.

## 8. Tests (per slice) and PC proof

- E1: `evo_formula_and_monotone` (`S/(1+S)`; a small step adds `(1-evo)^2 x dS`), `order_independent_and_lazy_equals_daily`, `normal_play_is_half_at_day_60` (the 2.3 table), `idle_world_day_60`, `tier_thresholds`, `raid_mods_at_0_05_09`, `industry_cap`, `breakdown_sums_to_factor`, `weights_apply_only_forward`.
- F1: `roster_is_deterministic_per_seed`, `old_four_faction_save_gains_five`, `names_adopted_from_first_camp`, `relations_symmetric`, one test per new goodwill row and trait, `recent_keeps_eight`.
- S1: `random_spread_matches_vanilla_vectors` (values taken from `/locate` on a known seed), `set_constants_match_json`, `same_seed_same_sites_and_owners`, `advance_is_composable`, `no_world_cap_on_sites` (1000 regions give sites in every one with candidates), `founding_keeps_spacing`, `epochs_deterministic`, `founding_independent_of_load_and_visit_order`, `catch_up_is_36_epochs_a_tick_and_skips_none`, `clock_never_goes_back`.
- S2: `region_round_trip_and_missing_fields`, `bad_file_is_kept`, `only_neighbouring_regions_load`, `inhabited_hall_refuses_claim`.
- S3/S4: mock-world kill, destroy and rebuild-resume tests.
- U1: view wire round trip, compose layout inside the book, forged id refused (as `core/ui/tests.rs`).
- Save compat everywhere: JSON without the new fields loads with defaults.

PC proof (scripted, Windows PC): (1) found a camp, `/foundry evolution`, set 650, screenshot the factions window (all three panes); (2) `/locate structure #foundry_settlements:empty_colony` far out, compare with the mod's derived position (`/foundry sites near`), teleport there, screenshot the inhabited colony with its NPCs and the new "Known" row with distance; (3) `debug_faction_speed 1000`, screenshot a newly founded colony and show the region file count stays local; (4) TPS 20 with an active colony; (5) at speed 1000, `/foundry evolution` rises; kill a member (goodwill falls), destroy a raider camp (ruined, fighting input up); `/foundry raid` from a hostile faction shows tier armour.

## 9. Slices

| Slice | Size | Content | Files owned | Needs |
|---|---|---|---|---|
| E1 evolution core | S | maths, tiers, `raid_mods`, rules keys (all of section 6) | `core/evolution.rs`, `core/tests/evolution_tests.rs`, marked block in `core/rules.rs` | none |
| F1 roster and diplomacy | M | 9 factions, leaders, traits, relations, new events, history | `core/factions.rs`, `core/tests/faction_tests.rs`, `core/diplomacy.rs` | none |
| S1 sites core | M | spread maths, ownership, `Site`, advance, epochs | `core/sites.rs`, `core/expansion.rs`, their tests | E1, F1 |
| S1 built by MAP | - | already in `core/sites.rs`: `SETS`, `SiteKey`, `random_spread` candidates (5.1), seed owners and site names (5.2), and the five `tags/worldgen/structure/` tags; S1 adds `Site`, `advance`, epochs and the `/locate` vectors. MAP keeps its own per-player `Visited` list and in-memory probe cache (`core/map.rs`); `Camp.known` (5.7), region files and the hall refusal are not built | `core/sites.rs`, `core/map.rs` | - |
| WS world store and evolution wiring | M | `world.json`, faction clock, region files, daily tick, industry/smelt/kill inputs, commands | `engine/regions.rs`, `engine/evolution.rs`, marked blocks in `lib.rs`, `engine/mod.rs`, `engine/world.rs` (colonist placements) | E1, S1 |
| S2 discovery and claim gate | M | probing, structure tags, known list, hall refusal | `engine/discovery.rs`, `data/.../tags/worldgen/structure/`, marked blocks in `townhall.rs`, `camp.rs` | WS |
| S3 presence and destruction | M | NPCs, leader, damage/kill/loot goodwill, ruin | `engine/faction_npcs.rs`, `core/presence.rs` | S2, RAIDS R1 (raider types) |
| S4 founding in the world | L | template pieces, placement, growth, resettle | `engine/colony_build.rs`, `tools/make_faction_pieces.py` | S2 |
| F2 goodwill wiring | M | trade, gifts, call, trader, events, execute, strip (B-6's goodwill half, including `Caravan.faction` and a guest's faction, replacing the guess at `jail.rs:1132` and `trade.goodwill`) | `core/traders.rs`, `core/events.rs`, `core/jail.rs`, `core/trade_tests.rs` | F1; not beside B-6/B-8 lanes |
| U1 factions window | M | section 7 | `core/ui/factions.rs`, marked blocks in `ids.rs` (`Act::ALL`, `Link::ALL`), `view.rs`, `compose.rs`, `build.rs`, `core/screens.rs`, `engine/screens.rs` | F1, E1 (live values after WS, colonies pane after S2) |
| FR1 raids and allies | S | `raid_mods`, faction pick, tier armour and extras, allied help | marked hook lines in `core/raids.rs` | E1, F1, RAIDS R0 and R2 merged |

E1, F1 can run at once; then S1, F2, U1; then WS, S2, then S3 and S4 together. `mod.rs`, `camp.rs`, `commands.rs`, lang: marked blocks, integrator merges.

## 10. FEATURES.md row proposals (do not edit here; integrator numbers them)

| Tag | Area | Row |
|---|---|---|
| NEW-FE1 | World | Global evolution 0..1 from time, colony, industry and fighting, with breakdown and tunable weights |
| NEW-FE2 | World | Evolution sets faction tier, gear quality, raider types, raid size and frequency |
| NEW-FE3 | Factions | Nine world factions with leaders, traits, colours and relations (MineColonies raider cultures mapped) |
| NEW-FE4 | Factions | the colony sim goodwill events wired (trade, gifts, prisoners, harm, organs, executions, destruction) and drift |
| NEW-FE5 | Factions | Allies trade and help in raids; hostile factions raid |
| NEW-FE6 | World | Seed colonies are inhabited by factions or abandoned, without limit, with lazy far simulation |
| NEW-FE7 | World | Factions found, grow and resettle colonies; region storage |
| NEW-FE8 | UI | Factions window from the town hall and `/foundry factions` |

## 11. SDK check (814d486)

Present, no new API needed: `level_seed`, `world_dir`, `level_save`, `level_unload`, `level_find_nearest_structure`, `structures_at` / `structures_with_piece_at`, `level_biome_at`, `level_visit_surface_heights`, `level_place_template`, `spawn_mob`, `Holder::Entity` attachments, `chunk_load` (not needed: activation follows player positions), `furnace_smelt`, `living_death`.

Limits worked around, not blocking:
- Structure queries return ids only, not start bounding boxes: sites use a fixed 96-block radius.
- `level_place_template` runs no processors and no jigsaw assembly: pre-stripped templates (5.5).
- No structure-start hooks (open issue sunrise#5959): not needed, we derive and probe.

Open verification (S2): radius-0 probe behaviour; probe cost on the server thread (budget 2/s).
