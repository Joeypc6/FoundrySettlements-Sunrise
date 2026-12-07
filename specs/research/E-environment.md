# Theme E: environment (rooms, beauty, temperature, rot, deterioration, freezer)

Research only. Repo main d376ca06. Sources: our code, Sunrise SDK 814d486 (`crates/sunrise-mod-vocab/generated/mod_api_generated_host.rs`, `src/world/biome.rs`), the colony-sim wiki pages Beauty, Deterioration, Hypothermia (also covers Heatstroke), Food_poisoning, Cooler, Heater, Insulation, Temperature.
Confidence tags: **[wiki]** fetched this session; **[mem]** from memory, not re-verified (the Rot/Spoilage page returned 404 and the Temperature page gave no numbers); verify before coding.

## 0. What exists in the repo

| Piece | Where | State |
|---|---|---|
| Room flood fill, doors split, roofless = outdoors, caps 400 floor / 1600 volume cells | `core/rooms.rs::scan` (L371), `RoomBook::{sync,touch,update}` (L531-625) | unit-tested, never run on the PC |
| Room roles by the colony sim score table | `rooms.rs` (scores near L309; Dining = 12 x tables, L314) | done |
| Furniture classes | `rooms.rs::classify` (L63), `Item::{Bed,Cot,Table,Chair,Rec,Cooking,Work,Shelf,Decor}` | name-matching on ids |
| Stats (wealth, beauty, space, cleanliness, impressiveness) | `rooms.rs::Stats`, `impressiveness` (L225), `impressiveness_name` | formula done |
| Placeholder `value()`, `beauty()`, `clean()` | `rooms.rs` L121-170 | **placeholders, not `beauty.rs`** |
| Real beauty tables: `base_beauty`, `beauty_of(id, quality)`, `area_beauty*`, `need_target`, `mood_for_beauty`, `tick_need`, `cleanliness_of`, `area_cleanliness`, `is_filth`, `cleanliness_label` | `core/beauty.rs` (351 lines), `beauty_tests.rs` | pure maths, unit-tested; **called from nowhere in rooms/camp** (header says wiring comes with RM2) |
| Block-change queue for lazy rescans | `engine/rooms.rs::{changed,drain}`, `World::block_changes` | wired |
| `/foundry rooms` report | `engine/rooms.rs::report` | wired; no Jade / room screen |
| Sculptures | `core/sculpture.rs`: Size/Material/Quality, `beauty()` = base x material x quality (L212), `Placed` records keyed by pos in `Studio`, sculptor's table + 3 blocks `sculpture_small/large/grand` | unit-tested; material lives only in the `Placed` record, not on the block |
| Open sky | `World::sky_over` (core/mod.rs L589) -> `engine/world.rs` L352 `level.can_see_sky(host, p+1y)` | used only for one camp.rs call (L2162, `open_sky` for a colonist) |
| Food | `core/mod.rs::nutrition`, `COOKABLE`; camp keeps `meal_target` meals (camp.rs L598, L1520) | **no freshness / age anywhere** |
| Stockpile | `camp.rs::Runtime.stockpiles: Vec<Pos>` (containers), `stock()`, `available()`, reservations; hauling jobs | counts only: `World::container(pos) -> Counts` (item -> n) |
| Garment wear | `camp.rs` `wardrobe: Vec<Garment>` (side ledger with quality/wear/taint) | precedent for a side-ledger keyed outside the item stack |
| Corpses | `body.rs::corpse_age` (L1037) | only for medical/patient logic, no rot stage |
| Temperature, rot, deterioration, freezer, Jade/room UI | nothing | todo |

No code in the repo references biome, rain, or temperature (grep: only `sky_over`).

## 1. SDK APIs available (all on `LevelRef`, `Side: both`, never load chunks)

| Need | API | Notes |
|---|---|---|
| Biome id at a block | `biome_at(host, pos) -> Option<String>` | `client_biome` for the client |
| Biome climate | `biome_properties(host, biome_id) -> Option<BiomeProperties{temperature: f32, downfall: f32, has_precipitation: bool, frozen: bool}>` | datapack biomes included. **Base temperature only** (vanilla also lowers it above y 80 and adds a noise patch for Frozen/other modifiers; not exposed) |
| Biome tag | `biome_in_tag(host, biome, "#minecraft:is_forest")` | e.g. `is_overworld`, `is_nether` for dimension climate |
| Raining anywhere | `is_raining`, `is_thundering` | boolean only; no rain level float |
| Raining at a block | `is_raining_at(host, pos)` | true only if raining AND open sky AND biome rains; also true for snow (Minecraft does not distinguish rain vs snow here; use biome temperature <0.15 for snow) |
| Sky exposure | `can_see_sky(host, pos)` (sky light == 15) | a glass roof passes full skylight so it reads as open sky; fine for exposure tests, wrong for "enclosed"; our rooms use blocks for the roof test |
| Light | `brightness(host, LightLayer, pos)`, `get_sky_darken` | usable for "dark room" later, not needed here |
| Dimension | `dimension(host)`, `dimension_type`, `day_time`, `game_time` | Nether/End: constant outdoor temp (design) |
| Item stack data | `item_slot`, `set_item_slot` (block entities), `ItemStack` | see "SDK gaps" for per-stack freshness |

**SDK gaps:** (G1) no per-region rain intensity float or snow-vs-rain flag; (G2) no height-adjusted / noise-adjusted real temperature at a block (`Biome.getTemperature(pos)`): we must approximate; (G3) no seasons, so no seasonal swing (the colony sim has them); (G4) `ItemStack` custom per-stack data: confirm that a component / custom NBT survives hopper-less container moves and that we can read it through `World::container`. Today `Counts` hides stacks, so freshness would need an engine-side per-container reader (`item_slot` loop) or a camp-side ledger (see section 5). (G5) no hook for "item entity lying outdoors" age (dropped items despawn at 5 minutes in vanilla; deterioration only meaningful for stockpile containers, not floor items).

## 2. Rooms (FEATURES 68, RM1)

**the colony sim rules** [wiki Rooms, already encoded]: room = closed region by walls+roof; doors split rooms; > 300 cells (we use 400 floor / 1600 volume) is outdoors. Impressiveness = 65 x avg(w,b,s,c)/... + 35 x min (done, `rooms.rs::impressiveness`, with the 500 x space cap). Role by score table (done).

**Have:** all of it, in pure logic with a mock world. Never exercised on real blocks.

**Missing / risks:**
1. **PC run** (the row says pending): needs a scripted test world with a bedroom, a dining room (dining tables!), a barracks, and an outdoor fence; check `/foundry rooms` output against hand counts and that lazy rescans fire on break/place.
2. **Dining table ids.** `classify` treats `*_table` and `table` as `Item::Table` *after* the Work list, so `crafting_table`, `smithing_table`, `fletching_table`, `cartography_table` are `Work` and `enchanting_table` is `Work` (matches!, L97). Grepping all MineColonies-derived blueprints (`data/foundry_settlements/foundry_blueprints/*`): the only "table" ids present are `minecraft:crafting_table` (2098 uses), `smithing_table` (204), `fletching_table` (74), `enchanting_table` (58), `cartography_table` (50). **There are no dining-table blocks in the blueprints at all.** MineColonies tavern/restaurant/kitchen tables are built from fence + pressure plate / carpet / slab / trapdoor (checked `medievaloak/tavern1`: palette has fences, stairs, trapdoors, barrels, signs, no table block). So a blueprint-built dining room will have `tables = []` and never score as Dining. Options (owner decision D1): (a) our own `foundry_settlements:dining_table` block placed by the blueprint converter wherever the original has a "table pattern" (fence post with pressure plate/slab/carpet on top) in `tavern`/`restaurant`/`kitchen`/`home` buildings; (b) detect the pattern in `classify` per cell (needs neighbour look-up, breaks the "one block asked once" scan budget); (c) add a manual "Dining" room hint (a placed `foundry_settlements:dining_table` the player puts). Recommendation: (a), done in the blueprint importer, plus `acts_as` mapping is not enough (it maps ids, not patterns).
3. **RC4 / RC1 use of rooms:** `Camp::dining_room_of`, `bedroom_of`, `rec_room_of` exist (rooms.rs L681-697); confirm eating (chore `TaskKind::Eat`) and the "ate without a table" thought read them. Not checked here (people theme).
4. `value()` is a placeholder for wealth; the colony sim wealth is market value of items in the room. Needs a real table (owner: keep approximate, document).
5. Roof test uses blocks (Air/furnishings open, everything else boundary), not `can_see_sky`; keep it. Use `sky_over` only for the outdoor-temperature link in section 4.

## 3. Beauty and cleanliness (FEATURES 70, 71 beauty side, 72)

**the colony sim numbers** [wiki Beauty]: need thresholds table: >=6 -> need 100% mood +15; 4.5 -> 85-100% +10; 2.5 -> 65-85% +5; -0.5 -> 35-65% 0; -3.5 -> 15-35% -5; -3.9 -> 0-15% -10; -4 -> 0% -15. **Already encoded exactly** in `beauty.rs::need_target / mood_for_need / mood_for_beauty`, rise 120/day, fall 60/day (`RISE/FALL_PER_TICK`) [mem on rates, encoded already]. Perceived cells: radius 8, 241 cells (`RADIUS`, `PERCEIVED_CELLS`). Floor beauty [wiki]: bare rough stone/soil -1, dirty floor tile -5, blood -30? the wiki page gives "blood -30 and vomit -40" but those are per-filth beauty and the colony sim's own filth defs use -3 ... **inconsistency: wiki text says dirty floor -5, blood -30, vomit -40 (scaled x10 thing?); our `beauty.rs::cleanliness_of` uses -2 vomit, -1.5 blood, etc., which is the *cleanliness* stat, a different one.** Check `beauty.rs::base_beauty` (L143) vs wiki before PC test (owner D2: accept ours).
Sculpture [wiki]: beauty = (base x material modifier + material offset) x quality multiplier; base small 50, large 100, grand 400 (ours: `Size::base_beauty` matches); quality x -0.1? [wiki: awful ~0, poor 0.5, normal 1, good 2, excellent 3, masterwork 5, legendary 8]: ours matches (`Quality::beauty_factor`). The colony sim has an *offset* per material (marble 1.35 x, +1) which we omit; items > 100 round to a multiple of 5.

**Have:** `beauty.rs` fully, with 10 unit tests; `sculpture.rs` fully with 7.
**Missing:**
1. **Wiring.** `rooms.rs` computes `Stats.beauty` from its own placeholder `beauty()`, not `beauty::beauty_of` / `area_beauty_stacked`. Replace: feed ids per cell to `beauty::area_beauty_q`, with quality from `Studio` for sculpture blocks and from garment quality for nothing else. Use room cells for room beauty, radius-8 disc for the colonist's perceived beauty (a colonist's "beauty need" needs a `Colonist.beauty_need: f32` field and a per-tick `tick_need(...)`; the camp.rs comment says swap `c.mood = ... + beauty` for `beauty::mood_for_need(c.beauty_need)`).
2. **Cleaning feed.** `is_filth(id)` marks which blocks the Tidy/clean job should clear; check there is a chore consuming it (not found in `chores.rs` grep: confirm with theme B). Filth blocks do not exist as real blocks: we need either vanilla stand-ins (cobweb, snow layer, mud) or our own `foundry_settlements:filth` / `blood` decals (art task). Without placeable filth, cleanliness only measures floor type (`clean()` in rooms.rs: dirt -1, mud -2, quartz +0.2).
3. **Room info screen / Jade.** `engine/jade.rs` has no room provider. Needed display (the colony sim inspect pane): role, impressiveness (name + number), wealth, beauty, space, cleanliness + label, temperature, owner. Jade: server-side provider on any block inside a room reading `RoomBook::room_at(pos)`. Cheap, as `report()` already builds the strings.
4. **Sculptures show material?** The block is one of 3 sizes, the material (wood/stone/metal) is only in `Placed`. Options (D3): (a) 9 blocks (size x material), (b) block-state property `material` + model variants per state (preferred, if the mod model API accepts blockstate-variant models; art: 3x3 textures), (c) keep a single look and show material in Jade/tooltip only. Also: `beauty()` uses material factor 1.0/1.0/1.1 and no offset; fine, decide whether to adopt the colony sim stuff offsets.
5. **RM4 beauty side.** The decor *want* triggers are thresholds on room impressiveness/beauty (e.g. room beauty < 2.5 or colonist need < 35 -> want ("Ada wants better surroundings")). Proposal: a colonist wants decor when `beauty_need < 35` for a full day, picks the cheapest fix by `beauty::base_beauty` per item cost (carpet 2, flower pot?, sculpture 50+). The request board itself is theme A.

**SDK:** nothing needed; all pure maths + block ids. Blueprint-converted carpets/flowers already appear in `classify` SOFT list.

## 4. Temperature (FEATURES 73, 74)

**the colony sim rules**
- Colonist comfortable range [wiki Insulation]: naked human 16 C to 26 C. Insulation values [wiki, material x apparel factor x quality mult]: heavy beast wool 28 C cold / 12 C heat, cloth 18/18, birdskin 10 cold, wood 8/4, metals 3/0; quality multiplier 0.9 (poor) .. 1.8 (legendary). A pawn's total cold insulation lowers min comfy, heat insulation raises max (apparel theme D owns the garment numbers; our `garments.rs` should expose `insulation_cold/heat`; none today).
- Hypothermia [wiki]: starts at 10 C below min comfortable; severity per 60 ticks += max(0.00075, (deg below comfy - 10) x 0.0000645). Stages: >0.04 shivering (consciousness -5%, manipulation -8%), >0.20 minor (-10 / -20% / moving -10%), >0.35 serious (-20 / -50% / -30%, pain +15%), >0.62 extreme (consciousness <=10%, pain +30%), 100% death. Recovery per 60 ticks: max(0.0015, min(0.015, 0.027 x severity)).
- Heatstroke [wiki]: starts at 10 C above max comfortable; severity per 60 ticks += max(0.000375, 0.0000645 x curve(ambient - (max+10))), curve points (0,0),(25,25),(50,40),(100,60),(200,80),(400,100),(4000,1000). Stages as hypothermia without manipulation penalty. Same recovery.
- Mood thoughts when merely uncomfortable (not hypo/heat) [mem: "Cold" about -4..-8 scaled by degrees under min, "Hot" similar; "Freezing"/"Hot" at the extreme]: verify; propose -1 per 3 C beyond comfort, max -10.
- Heater [wiki]: 21 heat/s, 175 W high / 17 W low, target default 21 C. Cooler [wiki]: -21 heat/s per side, 200 W / 20 W, default target 21 C; freezer rooms set a few C below 0. Passive cooler floor 17 C. Campfire cannot exceed 30 C.
- Room equalisation [wiki Temperature, qualitative only]: rooms exchange heat with neighbours/outdoors every ~120 ticks; roofs, walls, doors, vents have conductances; bigger rooms and squarer rooms change more slowly. Exact rate [mem, unverified]: per equalize step each exposed wall/roof cell moves the room by `(T_neighbour - T_room) x ~0.12 x insulation_factor / cell_count`, thin (non-thick) roofs conduct, overhead mountain roofs insulate fully. Treat as design, not 1:1.
- Outdoor temperature [mem]: biome base + daily swing (~ -7..+7 C, hottest mid-afternoon) + seasonal swing (biome-specific, e.g. temperate forest 17 C avg, boreal -2, tundra -8, desert 28, ice sheet -35).

**What we have:** nothing. `Room` has no temperature field; `RoomBook::update` is the right hook for a periodic thermal step.

**Proposed Foundry model (design, owner D4)**
1. `outdoor_c(pos) = f(biome.temperature, day_time)`: map Minecraft base temperature to C piecewise: t=0.0 -> -10 C, 0.8 (plains) -> 17 C, 2.0 (desert) -> 40 C (below 0: -0.5 -> -25 C frozen). Day swing +/-6 C using `day_time` (sinusoid, peak at ~tick 8000, trough ~20000). Nether: constant 45 C inside/outside; End: -20. `biome.frozen` adds -8. `is_raining_at` -4 C while it rains. Height lapse: -0.65 C per 10 blocks above y 80 (approximate; G2).
2. Room temp: store `t_c: f32` per `Room`, step each `RoomBook::update` (every 120 ticks = 6 s like the colony sim): `t += (outdoor - t) x k`, `k = 0.12 x exposed_surface / volume x insulation_mult`; `insulation_mult` from wall/door blocks (stone 0.6, planks 0.9, wool 0.5, glass 1.5 (roof glass leaks), iron door 0.6) and `0.3` if roofed by a block that has a solid block above it (mountain). Heaters/coolers add `+/- (heat_per_second x 6 / volume)` each step. A campfire/furnace/lava/ torch adds a small trickle (+0.5 C cap to 30 C for campfires, matches the colony-sim cap).
3. Outdoor colonists use `outdoor_c`; indoor ones use the room temp of `room_at(pos)`; effect via a `Comfort` check with garment insulation: temperature trouble ramps hypothermia/heatstroke as hediffs in `body.rs`. Use the colony sim's formulas above directly (per 60 ticks; Foundry ticks are 20/s, so scale by 20/60 per tick, or a once-per-3s step).
4. Heater/cooler blocks: new blocks (stove/fireplace/heater, cooler is later). Heater = placeable block consuming fuel (coal/charcoal/logs from the stockpile) or, powered, later; same pattern as the ice box decision below.
5. Show room temperature in the room info (Jade) and a thought row in the colonist screen.

**SDK:** `biome_at`, `biome_properties`, `is_raining_at`, `day_time`, `dimension`: sufficient for the approximation. Gaps G1-G3.

## 5. Rot / spoilage (FEATURES 75)

**the colony sim rules** [mem; the Rot page returned 404, verify before coding]
- Rot progress per tick = `rate(T) x 1`; `rate(T)`: T <= 0 C: 0 (frozen, no rot); 0..10 C: linear 0 -> 1 (so T/10); T >= 10 C: 1. (This is why a 4-5 C fridge is 0.4-0.5x speed and a sub-zero freezer is perfect.) Rot ticks: days x 60000.
- Time to rot ("days to rot" at rate 1): human/animal corpses ~2.5 days to become rotten, dessicated after 2x that [verify]; raw meat/fish ~4 days; eggs ~15; simple/fine/lavish meals ~4 days (wiki shows ~4 for meals); packaged survival meal / pemmican / hay are far longer (pemmican ~70, survival meals 'never' [verify]); raw plant foods (berries ~15?, rice/corn 25-50 [verify]); chemicals / drugs rot slowly (some none).
- Rotting corpse: stage "fresh" -> "rotting" (gives -? mood to witnessing pawns, filth beauty) -> "dessicated"; rotting food is destroyed when fully rotten (becomes "rotten" and is removed / unusable). Fully rotten corpses cause the "Rotting corpse" beauty/cleanliness penalty in the room (our `cleanliness_of("corpse") = -3.0`).
- Food poisoning [wiki]: corpses 5% flat; raw food 1-4% (mostly 2%); cooked meals have two rolls: kitchen cleanliness roll chance = (room cleanliness + 2) x 0.05 / 3 clamped 0..5% (outdoors 2%), then a cook-skill roll if that fails: 5% at skill 0, 4,3,2% at 1-3, 1.5% at 4, 1% at 5, 0.5% at 6, 0.25% at 7, 0.15% at 8, 0.10% at 9-20. A poisoned batch poisons the whole batch; chance diluted by stack size at eating. Hediff lasts 24 h: initial 0-4 h, major 4-20 h, recovering 20-24 h; vomiting (MTB 0.3/0.2/0.4 days), pain +20/+40/+20%, consciousness x0.6/0.5/0.6, moving x0.8/0.5/0.8, manipulation x0.9/0.8/0.9, eating speed x0.5/0.3/0.5.

**What we have:** food handling by item counts only (`nutrition`, `meal_target`, `stock`). No age, no rot, no poisoning. `Counts` is a map item -> n.

**Gap and design (owner D5):** a stack has no age. Choices:
- **A. Camp-side ledger (recommended):** `Runtime.freshness: HashMap<(Pos, String), VecDeque<(count, born_tick)>>`. Items enter the stockpile by our own haul/cook jobs, so we know `born = now` at deposit and at `take`. A tick pass (every 120 ticks per container) computes `rot_rate(T_container)` from the container's room/outdoor temp (section 4) and the ice box (section 6), and advances `rot_progress`; when >= days x 24000 (Foundry day length, check `time` units), the item is replaced by `minecraft:rotten_flesh` (spoiled food, same as vanilla rotten flesh) via `put/take` through a new `World` method `replace(pos, item, n, with)`. Pros: works for any container (also player-filled), saved with the camp; cons: stacks the player moves by hand are re-born (accept; or scan slots with `item_slot`).
- B. Item component age tag (needs G4 and a hook on container moves): exact but invasive.
- C. Only the stockpile and cook meals rot: cheap approximation that still delivers the colony-sim loop.
Body parts / corpses: use the same ledger for `foundry_settlements:body_part` items (from `body.rs` amputations); owner decision made: body parts may only be stored in freezers (so a non-freezer stockpile refuses them or lets them rot at 1x). Corpses are entities (colonist death): rot clock on the corpse record; vanilla has no corpse block, so use a gravestone / body block (check theme C).
- Poisoning: roll at cook time (`chores`/cook job) using the room cleanliness of the kitchen room (`Room.stats.cleanliness`), outdoors 2%; keep a per-batch `poisoned` flag in the ledger.
Mood: eating rotten raw food is not offered (colonists refuse rotten), but "Ate rotten food / raw" thoughts [mem] -? skip.

## 6. Deterioration (FEATURES 76)

**the colony sim rules** [wiki Deterioration]
- Items lose HP per day while outdoors or unroofed: rate per item (e.g. packaged survival meal 0.25 HP/day, rice 6 HP/day; items with 0 or no rate do not deteriorate).
- Multipliers: rain x5 (rain falling on the cell); marsh/any water tile x3.
- Safe: indoors (roofed) and shelved items (a shelf protects). Never deteriorating: metals, stone, persona cores, artifacts, minified furniture/buildings.
- Worn apparel deteriorates while worn; equipped weapons/utility do not.
- Value falls with HP: 100% at >= 90% HP, 50% at 60% HP, 10% at 50% HP. Apparel at <= 50% HP gives -3 "Ratty apparel"; any worn item < 25% HP: -5 "Tattered apparel".
- Real per-item rates: base `Deteriorates` rate is the item's own stat (many resources have 2 HP/day: wood 2? textiles/leather 2; food 6?) [mem, not verified].

**What we have:** `garments.rs` has wear (side ledger); nothing for stockpile deterioration. Stockpile `ZoneKind::Stockpile` zones are plain regions; containers in them are usually chests/barrels.

**Design (D6):** only *unroofed* stockpile **containers** deteriorate: i.e. check each stockpile container with `sky_over(pos)` (`can_see_sky`) and `is_raining_at`; if open to the sky, every `120` ticks apply `rate x 1` (x5 in rain, x3 never) to the *wearable/cloth/leather/wood/food* items in it via the freshness ledger (section 5) as "HP" `0..max`; on 0 the item disappears (or becomes a lesser item, e.g. leather->rotten_flesh no). Simpler: deterioration = items lose `d` units per day (a percent of the stack) rather than HP. Chest/barrel indoors are safe (a roof of any block above: `sky_over == Some(false)`). Item list: food, cloth/wool/leather/hide, paper/books, planks/logs, garments (the wardrobe already tracks wear); never: stone, ores, metals, glass.
Jade/chests: show "exposed" on the stockpile container when open to the sky (a complaint thought "stockpile in the rain" to the hauler / a notification once a day).
**SDK:** `can_see_sky`, `is_raining_at` OK. No gap, but rain-under-glass: glass lets sky light through so a glass-roofed storeroom counts as exposed (flag only; the colony sim also treats glass-less skylights as no roof; D7: treat as protected if the block above is any non-air block: use block test, as rooms do).

## 7. Ice box freezer (FEATURES 77)

Decision made: ice box cooled by **packed or blue ice refilled by haulers, no power**; powered later.

**the colony sim references** [wiki]: freezer is a room kept below 0 C by coolers (-21 heat/s each, 200 W); recommended a few degrees below 0 for buffer; airlock of two doors; each extra cooler 1 C lower than the last. Passive cooler floor 17 C.

**Proposed ice box (design, D8 numbers)**
- Block `foundry_settlements:ice_box` (a chest-like container) holding perishables; a hauler job `RefillIce` fills the ice slot(s) with `minecraft:packed_ice` / `blue_ice` (also accept ice) from the stockpile; ice melts: 1 packed ice per 2 game days per box (blue ice 4 days); while the ice slot is non-empty the box's internal temperature is `-4 C` (packed) / `-10 C` (blue), else it follows the room temperature. Only items *inside the ice box* get `rot rate = 0` (T <= 0). A hot room (> 25 C) burns the ice 2x faster (use outdoor temp as a multiplier).
- A **cold room** variant: a roofed 1-chamber room whose `Room.t_c` is held by ice blocks inside it (each packed ice placed: -3 C trickle cap to -10 C). Only if the owner wants a walk-in freezer later; same temperature engine as section 4.
- **Body parts only in freezers:** `ice_box` accepts the body part item; a stockpile `Counts` view marks `body_part` as "needs freezer": haulers send them to the nearest ice box or leave them where they are; missing freezer -> a complaint (hauler/doctor line: "No freezer for the remains of X"); this is the "complaints when missing" row. Check `chores.rs` for the complaint channel (theme A/B).
- **Rot of food in an ice box:** ledger rate = 0 while cold. Also corpses laid in it.
- Haul load: a refill job per box every `~2 days`; if no ice in stock, a "Needs ice" request line.
**SDK:** nothing new; ice items are vanilla; container read via `World::container`/`put`/`take` already.

## 8. Owner decisions

- **D1** Dining tables in blueprints: add `foundry_settlements:dining_table` via the blueprint importer (recommended), or detect fence+plate/slab pattern, or manual hint. (Without this no MineColonies-built building yields a dining room.)
- **D2** Beauty values: keep our `beauty.rs` tables (not the wiki's x10 filth numbers) after a check; confirm.
- **D3** Sculpture material display: blockstate property + 3x3 textures (recommended) vs 9 blocks vs Jade-only.
- **D4** Temperature model: use the approximate Minecraft-temperature to C mapping, day swing +/-6 C, rain -4 C, no seasons. Or add a day-of-year seasonal cycle (a colony `season` derived from `game_time`, 28 days/season?).
- **D5** Rot tracking: camp-side ledger per container (recommended) vs per-stack components vs stockpile-only.
- **D6** Deterioration: percent-of-stack loss per day for unroofed containers (recommended) vs per-item HP.
- **D7** Roof test for stockpiles: block above (recommended) vs `can_see_sky`.
- **D8** Ice box numbers: packed ice lasts 2 days, blue ice 4 days, internal -4 / -10 C. Powered fridge later.
- **D9** Day length: confirm Foundry's day = 24000 ticks so the colony sim rot days map 1:1 to Minecraft days (the colony sim day = 60000 ticks; scale by 0.4).
- **D10** Wiki numbers to verify before coding: Rot page (404 today: try `Rot`/`Spoiling`/`Food`), room equalisation constants, thermal thoughts, and per-item deterioration rates.

## 9. Build order

1. PC run of rooms (RM1) + dining table block (D1). 2. Wire `beauty.rs` into `rooms.rs` + `Colonist.beauty_need` + Jade room provider (RM3). 3. Temperature engine (outdoor_c, room `t_c`, comfort check, hypothermia/heatstroke hediffs). 4. Ledger + rot + poisoning. 5. Ice box + haul + body-part freezer rule + complaints. 6. Deterioration of exposed containers. 7. Sculpture material blockstates.
