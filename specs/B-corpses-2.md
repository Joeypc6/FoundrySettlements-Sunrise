# B-corpses-2: the Graveyard hut and "The Fallen", corpse processing, rot stink, butchering humans

Part 2 of `B-corpses.md` (read that first: corpse block + `Camp.corpses`, rot clock, grave/sarcophagus/crematorium, thoughts, stripping). Written 2026-12-06. **Docs only, nothing committed.** Proposed FEATURES rows 102-111 (the integrator renumbers: **final numbers 125-134, see REVIEW.md section 4**).
**Lead decisions kept:** the Undertaker's hut **is MineColonies' graveyard hut** (the same building, section 1.2); "left unburied" uses the wiki tick count (80000 the colony sim ticks = 32000 Foundry ticks, part 1 section 4); corpse beauty is **-50** (wiki); **no grave or cremation thought** (the wiki has none; sarcophagus +4 only); the other OD defaults of part 1 stand. **User correction (this part): butchering human corpses is ON by default** (a colony setting, with the colony sim's mood penalties).

## Source tags
| Tag | Source |
|---|---|
| `[MC:file]` | MineColonies source, `<minecolonies-src>\src\main\java\com\minecolonies\` (`MC:` below) or `...\src\datagen\generated\minecolonies\data\minecolonies\researches\` (`MCR:`) |
| `[VL:mob]` | vanilla loot table `<game-resources>/data\minecraft\loot_table\entities\<mob>.json` (the 26.3 data pack) |
| `[BE]` | colony-sim wiki "Butchery_Efficiency" (Cooking skill table, formula) |
| `[Ck]` | colony-sim wiki "Cooking" (Butchery Efficiency base 0.75 + 0.025/level; Butchery Speed base 0.4 + 0.06/level) |
| `[BT]` | colony-sim wiki "Butcher_table" (450 ticks, butcher spot 70%; page flags 66% damaged as unverified) |
| `[Hu]` | colony-sim wiki "Human" (human corpse: 140 meat, 75 leather, body size 1) |
| `[Th]` | colony-sim wiki "Thoughts" (butchered humanlike rows; observed corpse rows) |
| `[RS]` | colony-sim wiki "Rot_stink" (mood -10 / -16 / -6, lung rot MTB, severity stages) |
| `[Co]` | colony-sim wiki "Corpse" (rotten corpses cannot be butchered; 5% poisoning if eaten) |
**Unsourced numbers are tagged `[proposed]`** and listed as owner decisions where they matter.

---------------------------------------------------------------------------------------------------

## 1. The Cemetery hut (MineColonies Graveyard) and the Undertaker

### 1.1 What MineColonies has (all verified in the source)
* **Hut `graveyard`, max level 5** [MC: `core/colony/buildings/workerbuildings/BuildingGraveyard.java` `MAX_BUILDING_LEVEL = 5`]; blueprints `graveyard1..5` per style [MC: `src/main/resources/blueprints/minecolonies/<style>/mystic/graveyard1..5.blueprint`]. Unlocked by the research **Remembrance** (cost 8 `bone`, needs the town hall at level 2) [MCR: `civilian/remembrance.json`].
* **Job Undertaker**, **one worker per hut**, primary skill Strength, secondary Mana [MC: `core/colony/buildings/modules/BuildingModules.java:617` `graveyard_work`, `(b) -> 1`; `core/colony/jobs/JobUndertaker.java`]. The hut keeps a shovel (wood/gold level up) and 2 totems of undying in its inventory [MC: `BuildingGraveyard.java` `keepX`].
* **Grave blocks**: (a) `blockGrave`, the *death grave*: when a citizen dies inside the colony a grave block carrying the citizen's inventory is placed on the nearest free solid floor within 10 blocks (lava: no grave; water: nearest dry cell up to 16 away) [MC: `core/colony/managers/GraveManager.java:254-299` `createCitizenGrave`, called from `core/entity/citizen/EntityCitizen.java:1571-1580`]; it has variants DEFAULT and DECAYED and decays after `DEFAULT_DECAY_TIMER = TICKS_SECOND*60*10` = **10 minutes**, then a second 10-minute timer before removal [MC: `api/tileentities/AbstractTileEntityGrave.java:22`, `core/tileentities/TileEntityGrave.java:222-240`]. (b) `blockNamedGrave`, the *visual grave* in the graveyard: shows text lines **first name / last name / job** [MC: `GraveyardManagementModule.java` `buryCitizenHere`, which sets lines `[firstName, lastName, jobName]`; `api/tileentities/AbstractTileEntityNamedGrave.java` text lines; renderer `core/client/render/TileEntityNamedGraveRenderer.java`]. The list of names in the hut is `restingCitizen`, shown in the hut window [MC: `GraveyardManagementModule.serializeToView`, `core/client/gui/modules/building/GraveyardManagementWindow.java`].
* **Undertaker work loop** [MC: `core/entity/ai/workers/service/EntityAIWorkUndertaker.java`]: START_WORKING -> **EMPTY_GRAVE** (take the death grave's items; effort `EFFORT_EMPTY_GRAVE = 100`, +primary-skill level per action) -> **TRY_RESURRECT** (effort `EFFORT_RESURRECT = 400`, +secondary-skill level per action, enchant particles) -> if it fails **DIG_GRAVE** (mine the death grave block, XP 7.5) -> **BURY_CITIZEN** (walk to a free visual grave slot, `EFFORT_BURY = 400`, +primary skill, place the named grave and record the name in `restingCitizen`). With nothing to do: WANDER inside the hut (XP 2). Constants [MC: `api/util/constant/UndertakerConstants.java`]: `XP_PER_DIG 7.5`, `XP_PER_WANDER 2`. Research "Undertaker emergency" makes the undertaker run (iron boots, hut level 2) [MCR: `undertakeremergency.json`; `ResearchConstants.UNDERTAKER_RUN`].
* **Resurrection chance exists** [MC: `EntityAIWorkUndertaker.getResurrectChance`, `UndertakerConstants`]: `chance = 0.005 x hutLevel + 0.00125 x workerManaLevel + research(0.01 level 1, 0.03 level 2) + totemBonus`, **capped** at `0.025 + 0.005 x (highest Mystical Site level in the colony) + totemBonus`; totem bonus **0.05** (one totem) or **0.075** (several), only after the research "Raising the dead" (1 totem of undying, hut 5); a totem breaks with chance **0.01** per attempt. Research values: `resurrectchance1` (1 ghast tear, hut 3, +0.01), `resurrectchance2` (16 chorus fruit, hut 5, +0.03) [MCR: `civilian/resurrectchance1.json`, `resurrectchance2.json`, `raisingthedead.json`; levels `{0.01, 0.03}` in `core/generation/defaults/DefaultResearchProvider.java:109`]. One roll per death, and only before the burial.
* Research for the death grave's decay (`gravedecaybonus1/2`: +5 / +10 minutes; 64 rotten flesh at hut 3, 8 nether wart blocks at hut 5) [MCR; `DefaultResearchProvider.java:110`]: **not built** (Foundry's clock is the corpse rot of part 1, not a 10-minute grave timer).

### 1.2 Foundry mapping (copying MineColonies, adding the colony sim's corpse logic)
* **Building**: hut `cemetery` (MineColonies id `graveyard`, kept as an alias: `building.rs` already imports a medieval-oak `graveyard` blueprint and hut block, FEATURES/PLAN H1; `Clean` work column per H1a "Clean: composter, graveyard"). Levels 1-5, one Undertaker. Foundry names it **"Graveyard"** in English (MC's name; "Cemetery" is the zone name from part 1). Research topic **"Remembrance"** gates the hut recipe's use (cost 8 `bone`, requires Town Hall 2) copied from the MC research (a H2 `TOPICS` row).
* **Hut slots**: the named-grave slots are the `blockNamedGrave` positions inside the blueprint (`registerBlockPosition` in `BuildingGraveyard.java`). The Foundry importer maps them to `foundry_settlements:grave` blocks **in an `empty` state** (a dug, unmarked mound with a small wooden marker); the count per level is read by `tools/import_blueprints` and pinned in a test once measured (I did not parse the compressed blueprints; **the number per level is not stated here**).
* **Undertaker loop** (new `JobKey::Undertake`, planner in `src/core/undertaker.rs`; `Work::Clean`): maps one-to-one to MC, and **reuses part 1's jobs** instead of a second burial system:
  1. `EmptyGrave` -> the part-1 `Strip` job extended: the corpse's carried cargo (inventory) is taken (`Colonist.cargo`; today dropped at death, FEATURES row 13) before the garments; timing **100 effort** = `50 ticks / worker-speed` [proposed conversion: MC's effort units 100 : 400 : 400 give the ratio 1 : 4 : 4; base 50 ticks].
  2. `TryResurrect` (colonist corpses only, `Fresh`, never `Rotting`/`Skeleton`, **one roll per death**, before any burial): **200 ticks** (= 400-effort ratio) with an enchant-particle effect; chance exactly MC's formula: `0.005 x hut level + 0.00125 x worker level (Foundry level stands in for Mana: Foundry has no Mana skill; [proposed]) + research (0.01 / 0.03) + totem bonus (0.05 / 0.075) `, cap `0.025 + 0.005 x max Mystical Site level + totem bonus` (the `mysticalsite` hut exists in H1; 0 when none), totem break chance 0.01. Totem items are `minecraft:totem_of_undying`; the "Raising the dead" research is a TOPICS row with the same cost. **Success** (REVIEW: needs the full saved colonist record on the corpse, `Corpse.record: Option<Box<Colonist>>`, `#[serde(default)]`, filled by `on_death` for `origin == Colonist`; `Memorial` alone does not hold skills/bonds/body; B-downed's `Kidnapped.record` is the model): `Camp::resurrect(corpse)` restores the colonist (body fully healed, no wounds, no missing parts the death did not cause, mood thoughts of the death expire naturally, their memorial entry is struck out and a hearts effect plays; message "<name> was brought back"). **Owner decision OD9**: resurrection is not the colony sim; default **ON with MineColonies' numbers** (user asked to copy it "if it exists").
  3. `Dig/Bury` = part 1's `DigGrave` + `Bury`, but the target is a **free grave slot in the hut** (nearest-first replaced by MC's *random* free slot `getRandomFreeVisualGravePos`); `BURY = 400 effort` -> **200 ticks** [proposed]; XP 7.5 per grave to the undertaker's "Clean" skill track (`XP_PER_DIG`).
  4. The undertaker works through the queue in the order: corpses with `human && origin == Colonist` first, then guests/prisoners if `bury_strangers`, never animals (they go to butchering, section 2). A job with no corpse wanders in the hut (XP 2 per wander).
  5. With **no hut** the part-1 free jobs (any Haul colonist, cemetery zone, plots) keep working; the hut adds the resurrection chance, the named slots, "The Fallen" list and the faster, skilled loop. A grave outside the hut (a player-placed or dug grave) also has a record and a Jade card, just no hut list entry... it **is** in "The Fallen" (the list is the camp's, not the hut's).

### 1.3 Grave data: NAME and STATUS on every grave (user 1)
```rust
// src/core/graveyard.rs (new, pure)
pub enum Kind { Sim, Pet /*a named or tamed animal*/ }
pub struct GraveRecord {
    pub id: u32, pub kind: Kind,
    pub name: String,                 // "Ada Smith" / the pet's custom name
    pub ty: String,                   // "player" for Sims, else the entity type: "minecraft:wolf"
    pub cause: String,                // "died of heart failure" / "killed by a husk" (the Death::name text, Memorial.cause)
    pub died_day: u64,                // game day of death (tick / 24000)
    pub died_tick: u64,
    pub job: Option<String>,          // "Farmer, level 4" (Memorial.profession + level), None for pets
    pub level: u32,
    pub age_years: Option<u32>,       // Sims: see below; pets: age in days / 24 (`days alive`) when known
    pub killer: Option<String>,       // from CorpseEvent.killer / attacker type
    pub buried_day: u64, pub grave: Pos, pub buried_by: Option<String>,   // the undertaker or hauler
    pub remembered: Vec<String>,      // Memorial.remembered (top memories)
    pub in_sarcophagus: bool,
}
```
* **Age**: Foundry colonists have **no age** today (grep of `people.rs`/`camp.rs`: none). `Colonist.age_years: u8` (new, `#[serde(default)]`, set at recruitment **18-45** uniformly [proposed]; old saves get 30); age at death = that + (days alive / 60) [the colony sim: 60 days per year (colony-sim wiki "Time") **not fetched in this pass: proposed**]. The grave says "Aged 31". **OD10:** keep age at all or show only "lived N days in the camp"; default: show both, age only if known.
* **Pets**: only entities with a custom name or tamed owner (`CorpseEvent.name != ""`) get a record; wild animals never. Foundry has no bond system (B-corpses OD for BondedAnimal), so "kin" is not claimed.
* `Memorial` (existing, `people.rs:421`) is extended **in place** with `grave: Option<u32>` pointing at the record; `Camp.graves: Vec<GraveRecord>` saved `#[serde(default)]`.
* **Reading it on the grave** (three ways):
  1. **Jade/tooltip** on the grave block: line 1 name, line 2 `"Died day 12: killed by a husk"`, line 3 `"Farmer, level 4 - aged 31"`, line 4 `"Buried day 13 by Bram"` (via `Camp::block_lines(pos)`; no new SDK needed).
  2. **Sign-style text** on the block: the named grave shows `[name part 1, name part 2, job]` like MC (3 lines). Foundry blocks have no block-entity text, so the world side is a **vanilla sign** (`oak_sign`/`oak_wall_sign`) placed on the cell in front of the grave with `[name, "Day 12", cause (short), job]` **if** `World::set_sign_text` exists. It does not in the current trait (`grep sign` over `core/mod.rs`, `engine/world.rs` finds none): **gap S4**, MISSING-APIS candidate (consuming session confirms before any upload). Until then Jade is the reading path.
  3. **"The Fallen" menu** (below).
* **"The Fallen"** (cemetery list menu, `screens.rs`, integrator): a chest-page list reachable from the Graveyard hut's module page (MC's `GraveyardManagementWindow` equivalent) and from the Town Hall page. Rows: head/pet icon, **name**, one line of status `"Day 12 - killed by a husk"`. Clicking a row opens its page: name, cause, game day, job and level, age, killer, buried by, buried at x y z, the memories (up to 5), and for a Sim the "Remembered" lore; Sims first, then pets, newest first; 45 rows per page, prev/next. Keys `screen.foundry_settlements.the_fallen`, `.fallen_row`, `.fallen_page`. Lang German "Die Gefallenen". The list also has a count header `"7 resting"` (MC `restingCitizen.size()`).
* **Beauty/decor**: the grave blocks have part-1 beauty (+0.5 empty / +1.0 occupied); the Graveyard hut's blueprint adds the named graves; a field of graves is a pleasant place by that value (no thought, per the lead decision).

---------------------------------------------------------------------------------------------------

## 2. Corpse processing: the butcher table and the Undertaker/Butcher job

### 2.1 Workstation and job
* New block `foundry_settlements:butcher_table` (hook + cleaver on a bloodless wooden bench; recipe 4 planks + 1 iron ingot + 1 `shears`... [proposed]); it can be placed anywhere or is placed by the Graveyard blueprint (an extra block in the imported blueprint list: the importer adds one on the cemetery hut's floor plan `[proposed]`).
* `JobKey::Butcher { corpse: u32, table: Pos }`, `Work::Clean` for the Undertaker (primary) and `Work::Cook` for any colonist with Cook priority > 0 as a fallback (the colony sim: cooks butcher; [BE] uses the **Cooking** skill; the Undertaker's Foundry level is used when it is its own job). Stages: fetch (the part-1 `PickUpCorpse` carry, 0.8 speed) -> walk to the table -> `Action::Butcher { corpse }` -> put the products into the stockpile (existing put path). The corpse and its `worn` garments are consumed: **garments are stripped first** (part 1 `Strip`), the products are the mob's drops, the gear (bows) stays an item.
* **Gore setting** (part 1 section 4b): the flesh visuals of butchering and processing (chunk particles, red splash, blood decal on the table) show only with `gore` ON; OFF shows a `poof` puff and the product popping out. Products, times, thoughts and yields are identical. Body-part and brain/meat icons stay clean in both modes.
* **Time** [BT] `450 ticks (7.5 s)`; Foundry job time follows the B-1 rule (the colony sim ticks x 0.4): **180 ticks** at speed 1.0, divided by the butcher's speed (below). A stack of corpses is processed one at a time.
* **Which corpses**: every `CorpseKind` of part 1. Rotting human corpses are refused [Co]: "Rotten corpses cannot be ... butchered". **Foundry exception for mobs (user)**: a mob corpse in stage `Rotting` is processed at **x0.5 yield** [proposed]; a `Skeleton`-stage corpse yields only bones (below); a human corpse must be `Fresh` ([Co]).
* **Priority**: the planner takes corpses by this order: stinking undead (section 3) first (so they stop stinking), then other mobs, then humans (if allowed), animals last; any corpse older than 1 day moves up one place [proposed].

### 2.2 Efficiency (the colony sim's butchery efficiency)
[BE]: efficiency = (**0.75 + 0.025 x Cooking level**) x Manipulation factor x Sight factor (x Ranching precept 1.2: not built), **capped at 1.5**; "level 10 is the maximum from skill, higher only raises speed" (table: 0 -> 75%, 5 -> 87.5%, 10 -> 100%, 20 -> 125%) [BE]. Yield = base amount x efficiency; the page's example is 40 x 90% = 36 [BE]. Speed [Ck]: base 0.4 + 0.06 per level (the linear combination is implied by the table's base/bonus factors; the page does not print it).
* Foundry skill mapping: the TS2 table already maps Foundry level to the colony sim skill `s = clamp((level - 1) x 2, 0, 20)` (TS2-rot-ledger section 4); I use the same: level 1 -> s 0 -> 75%, level 6 -> s 10 -> 100%, level 10 -> s 18 -> 120%.
* Manipulation factor: [BE] shows 91.88% at 125% manipulation, i.e. `1 + 0.9 x (m - 1)` above 100% (importance 0.9, quoted in the page's stat table; below 100% the same slope is **inferred**); Foundry `m = Body::capacities().manipulation`. Sight factor: importance 0.4, max 1.0 [BE]: `1 + 0.4 x (sight - 1)` capped at 1 (**inferred**, same caveat). `Capacities` already has both fields (`body.rs:315`).
* **Rounding**: each product's count is `roll x efficiency`, stochastically rounded (floor + a Bernoulli of the remainder) [proposed; the colony sim rounds randomly (`GenMath.RoundRandom`), the wiki page does not name it].
* A **butcher spot** (70% yield [BT]) is **not built**: only the table.

### 2.3 Drops: vanilla loot tables as the source
`tools/make_butchery.py` reads the vanilla `entities/*.json` loot tables (above path) and writes `data/foundry_settlements/butchery/<mob>.json` = `[ { item, min, max, chance, needs_killer, extra } ]` (no engine call needed; the file is generated, so a different Minecraft version regenerates it). The function `butchery::roll(mob, killed_by_colonist: bool, eff, rng)` is pure.
* Generic rules: **looting enchantments are ignored** (0 level); `set_count uniform(min,max)` clamped at 0 (spider eye `min -1`: [VL:spider]); a pool with several entries and `rolls 1` picks one entry with equal weight (vanilla `weight 1` each); conditions `killed_by_player` count as true when the corpse's `killer` is a colonist or the player (`CorpseEvent.killer` from B-downed) and false otherwise; `furnace_smelt` (cooked drops) is ignored; rider/jockey and music-disc conditions are ignored (no riders); **rare drop chances are the vanilla `unenchanted_chance`**.
* Added to every table `[proposed]`: **bones** `U[0,2]` for bipedal and four-legged vertebrates where vanilla has none (zombie family, villagers, pillagers, animals; matching the skeleton's own bone roll [VL:skeleton] `set_count uniform 0..2`), and for humans (`[Hu]` gives no bone; `[proposed]`).

| Mob | Vanilla drops [VL] (count / chance) | Foundry additions | Source |
|---|---|---|---|
| **Zombie** | rotten_flesh U[0,2]; if killed by colonist: one of iron_ingot / carrot / potato, total chance **2.5%** (1/3 each); (red_mushroom only on a zombie horse, ignored) | **bone U[0,2]**, **brain x1** | [VL:zombie] |
| **Husk** | rotten_flesh U[0,2]; rare iron_ingot / carrot / potato **2.5%**; rabbit_foot only on a rabbit mount (ignored) | bone U[0,2], brain x1 | [VL:husk] |
| **Drowned** | rotten_flesh U[0,2]; **copper_ingot 11%** if killed by colonist (this game version drops copper, **not gold**; the user said "iron or gold": vanilla 26.3 has no gold here, so copper is used, `[VL:drowned]`) | bone U[0,2], brain x1 | [VL:drowned] |
| **Zombie villager** | rotten_flesh U[0,2]; rare iron_ingot / carrot / potato 2.5% | bone U[0,2], brain x1 | [VL:zombie_villager] |
| **Skeleton** | arrow U[0,2], **bone U[0,2]** | **its gear**: the equipped bow is part of the corpse's gear (`CorpseEvent.wearing`) and is returned whole (a stripped item), plus arrows from the table | [VL:skeleton]; `CorpseEvent.wearing` (B-downed section 6) |
| **Stray** | arrow U[0,2], bone U[0,2], tipped_arrow U[0,1] if killed by colonist | bow (gear) | [VL:stray] |
| **Bogged** | arrow U[0,2], bone U[0,2], tipped_arrow U[0,1] if killed by colonist | bow (gear) | [VL:bogged] |
| **Spider**, **Cave spider** | string U[0,2], spider_eye U[-1,1]->0..1 if killed by colonist | (no bones: arthropod) | [VL:spider], [VL:cave_spider] |
| **Creeper** | gunpowder U[0,2] (music discs only if a skeleton killed it, ignored) | none (no bones) | [VL:creeper] |
| **Wither skeleton** | coal U[-1,1]->0..1, bone U[0,2], skull 2.5% if killed by colonist | bow/sword gear | [VL:wither_skeleton] |
| **Witch** | 1..3 rolls of glowstone_dust/sugar/spider_eye/glass_bottle/gunpowder/stick U[0,2], redstone U[4,8] | bone U[0,2] | [VL:witch] |
| **Any other mob** | its vanilla table, generated | bone U[0,2] **if** in `has_bones` (humanoid, quadruped, bird; not slime, blaze, ghast, phantom, spider-likes, creeper) `[proposed list]` | [VL:*] |
| **Animals** (cow: leather U[0,2], beef U[1,3]; pig: porkchop U[1,3]; chicken: feather U[0,2], chicken; sheep: mutton U[1,2]) | the same tables | bone U[0,2] | [VL:cow], [VL:pig], [VL:chicken], [VL:sheep] |
| **Human corpse** (colonist, guest, prisoner, raider) | `foundry_settlements:human_meat` and `human_leather`: the colony sim gives **140 meat and 75 leather** [Hu]; Foundry scale `[proposed]` **1 item = 35 the colony sim units: 4 meat (140/35) and 2 leather (75/35, floor)**, bones U[0,2] | their `worn` garments are stripped first (part 1) | [Hu] |

* **Brain** `foundry_settlements:brain` (`[proposed]`, new item, no gore: a plain grey-pink rounded jar-like "sample", art per the BN2 no-gore rule). Source: every **zombie-family** corpse always drops 1 (x efficiency, stochastic) and a human corpse drops 1 as well when butchered. **Uses `[proposed]`:** (a) a **research ingredient**: the RC4 Medicine topic costs `x4 brain`, the BN1 Bionics topic `x2 brain`; (b) the Graveyard research "Raising the dead" accepts `x1 brain` in place of the totem; (c) **owner decision OD11**: a later "brain tonic" medicine. Default: (a) and (b) only.
* **Undead stack check**: the user's list says "zombie, husk, drowned: rotten flesh, bones, rare iron/gold, brain": yes, with the vanilla rare drop as above (copper for drowned in this data version).
* **Expected yields at efficiency 1.0** (used by the unit tests): zombie rotten flesh mean 1.0, bone mean 1.0, brain 1; skeleton arrow mean 1.0, bone mean 1.0, plus the bow; spider string mean 1.0; creeper gunpowder mean 1.0; drowned copper mean 0.11 (killed by colonist) or 0.
* **Placing the products**: into the stockpile through the existing put path; rotten flesh etc. enter the TS2 ledger as ordinary lots (`rotten_flesh` never rots per TS2's table); bones `minecraft:bone` and `minecraft:string` do not rot.

---------------------------------------------------------------------------------------------------

## 3. Rot stink (the colony sim) and unburied mob corpses

### 3.1 What the colony sim says [RS] and what it does not
* "Corpses that aren't in below zero temperature produce rot stink constantly" [RS]; rotting food only briefly, with little effect.
* Moods [RS]: **Rot stink -10**, **Awful rot stink -16**, **Rot stink lingering -6** (raw; Foundry doubles them: -20, -32, -12). The page does **not** say which gas level triggers which, nor the radius or concentration: **those are Foundry choices below**.
* Sickness [RS]: exposure raises "Rot stink exposure" severity; **lung rot** chance grows with it; mean time to lung rot **8 days at 50% severity, 0.5 days at 100%**; without exposure severity falls **15% per day**; stages Minor 15-35%, Major 35-50%, Serious 50%+; lung rot gives **+10% pain and -10% breathing**. Gas masks etc. reduce build-up (not built).

### 3.2 Foundry model (`src/core/stink.rs`, new, pure)
* **Sources**: every corpse in state `Lying` (not buried, cremated or carried) whose `rot_temp(pos)` is above 0 C, with weight by stage: **Fresh 0.25, Rotting 1.0, Skeleton 0** (the wiki says "constantly"; the weight is the Foundry proxy for gas concentration, `[proposed]`). **Undead mob corpses are born at `rot = 1.0` (already Rotting)**: zombie, husk, drowned, zombie villager, zombified piglin, and stinking from the second they fall; they reach Skeleton after 2.5 days (`rot` 2.0) like any corpse. **Skeleton-type mobs** (skeleton, stray, bogged, wither skeleton) are born in the `Skeleton` stage (no stink). Everything else rots as in part 1 (Fresh -> Rotting after 2.5 days above 0 C; frozen = no stink).
* **Stink level at a position** `S(p) = sum over sources of weight x falloff(d)`, `falloff(d) = 1` for `d <= 3` blocks, linear to 0 at `STINK_RADIUS = 8` blocks `[proposed; the wiki gives no radius]`; if a closed room boundary separates the colonist from the corpse the effective distance is **doubled** `[proposed]`. Cost: corpses are capped at 96, the stink pass runs every 200 ticks (the social pass) over colonists only.
* **Moods** (B-1 thoughts, raw values from [RS], one stink thought at a time, the highest wins): `S >= 1.0` -> **Rot stink -10** (until the level drops, then *lingering*); `S >= 3.0` -> **Awful rot stink -16**; on leaving the cloud **Rot stink lingering -6 for 1 day** (24000 ticks) `[proposed duration; [RS] gives none]`. Thresholds `[proposed]`: one rotting corpse within 3 blocks, or four Fresh ones; three rotting corpses for "awful". Psychopaths are **not** exempt (the wiki lists no nullifier for the mood).
* **Exposure and lung rot**: each colonist has `Colonist.stink_exposure: f32` (0..1, saved `#[serde(default)]`). While `S >= 1.0` it rises **+0.5 per day** (`[proposed]`: 50% after one day, 100% after two); when `S < 1.0` it falls **15% per day** [RS]. Stages shown on the colonist sheet: Minor 15-35%, Major 35-50%, Serious 50%+ [RS]. Every 1200 ticks a colonist with exposure >= 15% rolls for lung rot with mean time `MTB(E)`: **8 days for 15% <= E <= 50%** (flat; the page gives only the 50% point, `[proposed]`) and **geometric between 8 days at 50% and 0.5 days at 100%**: `MTB = 8 x (0.5/8)^((E - 0.5)/0.5)` [RS endpoints; the interpolation is `[proposed]`]; `P(per roll) = 1 - exp(-1200 / (MTB x 24000))`. **Lung rot** (BP1-infection style `Body` condition, hooks the ILL stub's `Body.illness` slot until ILL lands): **pain +10%, breathing -10%** [RS]; it ends **5 days** after exposure is back under 15% `[proposed; [RS] gives none]`, or sooner with a doctor's tend (RC4: tended = 3 days) `[proposed]`.
* **Show it** (gore-independent: gas, not gore): green **smell particles** around each source with weight >= 0.25: `minecraft:happy_villager` (green sparkles) 3 per source every 40 ticks, plus a low `minecraft:spore_blossom_air` drift for Rotting sources, only within 24 blocks of a player (`engine/stink_fx.rs`); capped at **24 emitters per pass** (nearest to the player first). Needs a **`World::particles(pos, kind, count)`** method that the trait does not have (`grep particle` in `core/mod.rs` and `engine/world.rs`: none): **gap S5**, MISSING-APIS candidate; the stink thoughts work without it. Jade on a stinking corpse says `"Rotting corpse: stink 3 (awful) within 8 blocks"`.
* **Zombie rule (user)**: zombie-family corpses are in the undertaker's queue first (section 2.1), and the "bury or process" request is raised for them immediately (no 0.25-day wait): `burial::raise_requests` gets `urgent = stinking undead`. They are not buried in graves (graves accept humans by default); they are **processed** at the table or cremated (**crematorium accepts non-human undead** `[proposed]`: the crematorium's animal filter does not apply to undead, which are not animals) or left (they reach Skeleton in 2.5 days and are removed after 10 more).
* **Unburied mob corpses in general** rot like every corpse (part 1 `Corpse.rot`), stink by weight, and are cleaned by the same queue; non-human, non-undead mobs have **no observed-corpse thought** (humans only).

---------------------------------------------------------------------------------------------------

## 4. Butchering humans (colony setting, **ON by default**)

* `CorpsePolicy.butcher_humans: bool` (**default true**, user correction), toggled on the Town Hall settings page (part 1 hall settings, 1 more toggle). The colony sim's default bills exclude humanoids and the setting can be changed per bill [BT]; Foundry's default is the user's: ON. Because the product is human meat and leather, a second toggle `butcher_colonists` (butcher a dead **colonist** of the camp, default **false**; the memorial and grave take priority) and `eat_human_meat` (**not built**; human meat is not food in this spec, only hauled/stored/cremated; **OD12**).
* **Mood penalties** [Th]: **"I butchered humanlike" -6**, 6 days, stack limit **10**, stacking multiplier **0.75**, applied to the butcher; **"We butchered humanlike" -6**, 6 days, stack **1**, applied to every other colonist of the camp. **Nullified by Psychopath and Bloodlust** (the page also lists Cannibal and the Inhumanized hediff: Foundry has neither, **skipped**). The wiki's Butchery page says the same (-6 to colonists on the map, a stacking -6 to the butcher) [BT]. Stored raw -6 and doubled by `SCALE`: **-12 each**; the butcher stacks `2 x 6 x (1 + .75 + .5625...)`.
* `thought.foundry_settlements.butchered_humanlike` and `.we_butchered_humanlike` (defs in `src/core/corpse_thoughts.rs`, part 1 file; the apply call is in the `Butcher` action when `corpse.human`).
* Other thoughts the wiki lists nearby (**not built**, no cannibalism): "Ate corpse" -12 / 1 day, "Raw cannibalism" -20 / 1 day [Th]. If the owner enables eating human meat later, these are the rows to use (documented here so nobody invents numbers).
* A human corpse in the `Rotting` stage is **refused** [Co]; the corpse's Jade card says "too rotten to butcher". A butchered corpse is consumed (record removed, no grave, the memorial for a colonist notes "butchered" if `butcher_colonists` was on).

---------------------------------------------------------------------------------------------------

## 5. Integration (shared hunks; owned files)

* **New files**: `src/core/graveyard.rs` (`GraveRecord`, `Kind`, `resurrect_chance`, "The Fallen" row builders), `src/core/undertaker.rs` (planner, loop), `src/core/butchery.rs` (efficiency, speed, `roll`, `has_bones`, human yields), `src/core/stink.rs` (levels, thoughts, exposure, lung rot MTB), `src/core/tests/{graveyard,butchery,stink}_tests.rs`, `src/engine/stink_fx.rs`, `tools/make_butchery.py` (vanilla loot -> `data/foundry_settlements/butchery/*.json`), `tools/make_brain.py` (item model/texture/lang for `brain`, `human_meat`, `human_leather`, `butcher_table`).
* **Hunks** (integration commit, after part 1): `camp.rs`: `Camp.graves`, `Colonist.age_years`, `Colonist.stink_exposure`, `CorpsePolicy.butcher_humans/butcher_colonists`, `stink_pass` in the social pass, `JobKey::{Undertake, Butcher}` gate lines (`has("Remembrance")` for the hut, `has("Raising the dead")` for totems), `Camp::resurrect`; `jobs.rs`: the two keys + `Action::{Butcher, TryResurrect}`; `corpses.rs` (part 1): `CorpseKind` already has Hostile/Animal, add `Corpse.gear: Vec<String>` and `Corpse.killer: Option<ColonistId>` and the "born Rotting/Skeleton" flags by type (`corpses::born_stage(ty)`); `people.rs`: `Memorial.grave`; `building.rs`: hut `graveyard` is already imported, adds the `butcher_table` to the hut blueprint (importer list), levels 1-5 resurrection weights; `modules.rs`: TOPICS rows **Remembrance** (8 bone, TH2), **Raising the dead** (1 totem or 1 brain, hut 5), **Undertaker emergency** (iron boots, hut 2; runs: speed 1.3 `[proposed]`), **Resurrect chance I/II** (ghast tear / 16 chorus fruit; +0.01 / +0.03) copied from [MCR]; `screens.rs`: "The Fallen" page, hall toggle, colonist-sheet lines (stink exposure, lung rot, age), corpse Jade; `engine/jade.rs`: grave and stink lines; `engine/commands.rs`: `/foundry grave list|add`, `/foundry corpse spawn zombie|skeleton|spider|creeper|cow`, `/foundry stink`.
* **Dependencies**: part 1 (corpse block, rot, jobs), B-downed `CorpseEvent` (`killer`, `wearing`, `name`), B-1 (thoughts), B-4 (Colonist died etc.), H2 (research rows, request board), TS1/TS2 (`rot_temp`), BP1-infection / ILL (lung rot hook), RM3 (beauty -50 applies here too), RC4/BN1 (brain cost rows: **REVIEW: `RC4-medical.md` and `BN1-bench-research.md` do not yet mention brains; the OD11 decision requires adding Medicine x4 and Bionics x2 brain to their research rows**). B-downed `CorpseEvent.killer` is `Option<ColonistId>`; the grave record's `killer: Option<String>` is derived (name or entity type).

## 6. Proposed FEATURES rows (renumbered by the integrator)

| # | Area | Feature | Status | Evidence |
|---|---|---|---|---|
| 102 | Death | Graveyard hut (MineColonies, levels 1-5) with an Undertaker: empties the body, tries a resurrection, digs and buries into named grave slots; research Remembrance | Todo | |
| 103 | Death | Resurrection chance copied from MineColonies (level x 0.005 + worker x 0.00125 + research, cap 2.5% + mystical site bonus, totems), colonists only | Todo | |
| 104 | Death | Every grave records and shows NAME and STATUS: cause, game day, job and level, age, killer; Sims and named pets; Jade and sign text | Todo | |
| 105 | Death | "The Fallen": cemetery list menu with a detail page per grave | Todo | |
| 106 | Death | Corpse processing at a butcher table by the Undertaker/cooks: vanilla loot-table drops plus bones, scaled by the colony sim butchery efficiency (75% + 2.5%/level) | Todo | |
| 107 | Death | Zombie family drops rotten flesh, bones, rare iron/copper and a new brain (research ingredient); skeletons bones, arrows and bows; spiders string and eyes; creepers gunpowder | Todo | |
| 108 | Env | Rot stink: rotting and undead corpses cause -10 / -16 / -6 mood nearby, exposure builds lung rot (MTB 8 d at 50%, 0.5 d at 100%); green smell particles | Todo | |
| 109 | Death | Zombie corpses must be processed, burned or buried; they stink until then and are queued first | Todo | |
| 110 | Mood | Butchering humans: colony setting, **ON by default**; "I butchered humanlike" -6 (butcher, stacks) and "We butchered humanlike" -6 (everyone), 6 days | Todo | |
| 111 | Death | Butcher table block, human meat/leather and brain items (clean icons in both gore modes) | Todo | |

## 7. Unit tests (VM, `cargo test --lib`)

`butchery_tests.rs`
1. `efficiency_table`: level 1 -> 0.75, level 6 -> 1.00, level 10 -> 1.20, level 11+ capped 1.25 by skill; with manipulation 1.25 and level 6 -> 1.0 x 1.225 = 1.225 (the [BE] 122.5% row), 1.5 cap at manipulation 1.5 and s 20 ([BE] 150%).
2. `speed_linear`: 0.4 at s 0, 1.0 at s 10 (0.4 + 0.6), 1.6 at s 20; job ticks = 180 / speed.
3. `zombie_yield_mean`: 20000 trials, eff 1.0: rotten_flesh mean 1.0 +- 0.03, bone mean 1.0, brain exactly 1; with eff 0.75 means 0.75; rare drop (iron/carrot/potato combined) 2.5% +- 0.4% only when `killed_by_colonist`, 0 otherwise.
4. `husk_and_drowned`: husk rare 2.5%; drowned copper 11% (colonist kill) and no gold ever; drowned brain 1.
5. `skeleton_stray_bogged`: arrow and bone U[0,2]; skeleton returns its bow gear whole; stray tipped arrow U[0,1] only with a colonist kill; no brain, no flesh.
6. `spider_creeper`: spider string U[0,2], spider eye U[0,1] only with a colonist kill (min -1 clamped), creeper gunpowder U[0,2], no bones for either.
7. `other_mobs_and_animals`: cow beef U[1,3] + leather U[0,2] + bone; wither skeleton coal + bone; slime no bone (`has_bones`); an unknown mob uses the generated table and bones only when `has_bones`.
8. `human_yield`: human meat 4, leather 2, bones U[0,2], garments stripped first; a Rotting human is refused; a Rotting mob yields x0.5.
9. `stochastic_rounding`: roll 3 x eff 0.75 = 2.25 -> counts are 2 or 3 averaging 2.25 over 20000 trials.
10. `loot_json_matches_vanilla`: `make_butchery.py` output for the nine mobs above equals the numbers in the `[VL]` files (zombie 0..2, drowned 0.11, ...), a drift guard.

`stink_tests.rs`
11. `stink_area`: one Rotting corpse: `S` = 1.0 at 3 blocks, 0.5 at 5.5, 0 at 8 and beyond; a closed room wall doubles the distance (5 blocks away behind a wall = 10 -> 0); four Fresh corpses at 3 blocks = 1.0 -> "Rot stink"; three Rotting = "Awful"; a frozen corpse and a Skeleton give 0.
12. `stink_moods`: -10 / -16 raw = -20 / -32 Foundry; leaving the area gives lingering -6 raw (-12) for 24000 ticks then none; the highest tier wins; psychopath still gets it.
13. `undead_born_rotting`: zombie, husk, drowned, zombie villager, zombified piglin corpses start at `rot = 1.0` and stink at t = 0; skeleton, stray, bogged, wither skeleton start Skeleton and never stink; after 60000 ticks above 0 C an undead is Skeleton (`rot` 2.0), in a freezer it stays Rotting but stinks 0.
14. `exposure_and_lung_rot`: exposure +0.5/day while `S >= 1`, -0.15/day otherwise, stage names at 15/35/50%; `MTB(0.5) = 8 d`, `MTB(1.0) = 0.5 d`, `MTB(0.75) = 2 d` (8 x (1/16)^0.5), below 15% no rolls; lung rot gives pain +0.10, breathing -0.10 and ends 5 days after exposure < 15% (3 if tended).
15. `particles_budget`: with 40 sources only 24 emit per pass, nearest first; no emitter beyond 24 blocks of a player.

`graveyard_tests.rs`
16. `grave_record_fields`: a colonist death + burial creates a record with name, cause, died day, job and level, age, killer, buried day, buried by, grave position; a pet record only for a named animal; a wild unnamed animal never.
17. `grave_lines_and_fallen_rows`: Jade lines equal the four documented strings; "The Fallen" rows sorted Sims then pets, newest first; 45 per page; the detail page lists the five memories.
18. `resurrect_chance`: hut level 1, worker level 1 -> 0.00625; level 5 + level 10 -> 0.025 + 0.0125 = 0.0375 clipped to the cap 0.025; with research II (+0.04) and a mystical site 3 the cap is 0.04; one totem adds 0.05 to both chance and cap; several totems 0.075; totem break roll 0.01; only colonist `Fresh` corpses roll, once.
19. `resurrect_restores`: success brings the colonist back healed, removes the record and the memorial line, re-adds them to the roster.
20. `undertaker_order`: one hut worker handles colonist corpses before strangers; strangers refused unless `bury_strangers`; slots filled with random free positions; a full graveyard raises the "no space" request.
21. `old_save_loads`: saves without `graves`, `age_years`, `stink_exposure` load (age 30, none).

`corpse_thought_tests.rs` (part 1 file, extended)
22. `butcher_human_setting_default_on`: `CorpsePolicy::default().butcher_humans` is true, `butcher_colonists` false.
23. `butchered_humanlike_thoughts`: the butcher gets -12 (Foundry) stacking x0.75 up to 10 for 6 days; every other colonist gets -12 once for 6 days; psychopath and Bloodlust get none; with the setting off no human corpse is queued and no thought appears.

## 8. PC tests (the PC test script, mode `people`, steps P6-P8)

* **P6, bury a Sim and read the grave**: a camp with a Graveyard hut (built or placed) and an Undertaker; kill a colonist (`/foundry body hit`); the Undertaker picks the body up, tries the resurrection roll (enchant particles, `/foundry grave chance` prints the value), digs and buries into a slot; look at the grave: Jade shows name, "Died day N: cause", job/level/age, "Buried day N by <undertaker>"; open "The Fallen" from the hut and the Town Hall page: the row and its detail page match; screenshots `people-p6-grave.png`, `people-p6-fallen.png`. Then `/foundry grave resurrect <name>` with a forced chance of 1.0 for the success path (flagged in the log).
* **P7, process a zombie and a skeleton**: `/foundry corpse spawn zombie` and `skeleton` next to a butcher table with a level-6 Undertaker; green smell particles and "Rot stink" -20 on a colonist standing within 3 blocks of the zombie (screenshot `people-p7-stink.png`); the zombie goes first in the queue; after the job the stockpile holds rotten flesh, bones and a brain (counts printed by `/foundry corpse yield` match section 2.3 within the printed ranges), the stink thought turns to lingering and expires; the skeleton yields arrows, bones and its bow; a second zombie left alone turns Skeleton after 2.5 days (fast-forward as in P1) and is removed later.
* **P8, human butchering**: a raider corpse (fresh) is butchered: the butcher gets "I butchered humanlike" and the others "We butchered humanlike" (`/foundry thoughts`), toggling the Town Hall setting off stops the job.

## 9. Gaps
* **S4** no `World::set_sign_text`: grave sign text via a vanilla sign needs it (fallback Jade only). **S5** no `World::particles`: smell particles need it (fallback none; thoughts unaffected). **S6** `CorpseEvent` has `wearing: Vec<String>` (ids only: bows need no stack data); if it lacks enchant data that is fine here.
* The graveyard blueprint's number of named-grave slots per level: not measured (compressed blueprints); the importer prints it, then a test pins it.

## 10. Owner decisions (defaults chosen)
* **OD17 RESOLVED (lead):** gore OFF look is used until the client APIs (S7-S9) exist.

* **OD9 RESOLVED (lead): ON, MineColonies' numbers, colonist corpses only.** Resurrection (MineColonies copy): default ON, MC numbers, colonist corpses only. Say OFF to cut it.
* **OD10 RESOLVED (lead): generate 18-45.** Age on graves: Foundry colonists have no age; default: generate 18-45 at recruitment and show it.
* **OD11 RESOLVED (lead): the brain is a research ingredient.** Brain use: research ingredient (Medicine x4, Bionics x2) and the "Raising the dead" substitute; a brain-based medicine only if you want it.
* **OD12 RESOLVED (lead): human meat is not eaten.** Human meat/leather: stored and cremated only, not edible (no cannibalism in Foundry). Eating it would add the [Th] rows (Ate corpse -12, Raw cannibalism -20).
* **OD13 RESOLVED (lead): our own dead are not butchered.** `butcher_colonists` (butcher a dead colonist of the camp): default off.
* **OD14 RESOLVED (lead): the stink numbers are [proposed].** Rot stink thresholds, radius 8, lingering 1 day, exposure rate +0.5/day: Foundry choices (the wiki has none); tell me if the numbers feel too harsh (the moods are the colony sim's -10/-16/-6 raw, i.e. -20/-32/-12 on the Foundry scale).
* **OD15** Time convention: this part follows the B-1 rule (the colony sim ticks x 0.4: butchering 180 ticks). Part 1's grave dig (16 s) uses the wiki's seconds; they differ by about 20%, harmless; unify if you prefer.
* **OD16 RESOLVED (lead): no gold from drowned.** The drowned drops copper (this version's table), not gold; zombie/husk rare drops are iron/carrot/potato. If you want gold, say so (a Foundry addition, not vanilla).
