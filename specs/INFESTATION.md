# INFESTATION: hives, insects, clearing, hive jelly

Spec only. Written 2026-12-07 against Foundry `75a03c02` (local main), the ANIMALS amendment `99e72010` and Sunrise `origin/main` `846e8b1944`.
Builds on `specs/ANIMALS.md` (per-mob config, knock-outs, corpses, taming, allegiance) and `specs/MOBS.md` (data fields,
slice P0). **[CS]** = the colony-sim wiki pages on infestations and hives;
**[F]** = Foundry's own number. All numbers are rules or data. The colony sim ticks x 0.4 = Foundry ticks; days stay days.
Players see vanilla names only (ANIMALS, Naming): this text may say "as the large insect", nothing a player sees
does.

## 0. Target design

Three kinds of **hive site**, one record, one clearing job:

| Site | What it is | Makes insects | Spreads | Made by |
|---|---|---|---|---|
| `Hive` | block `foundry_settlements:hive` | yes | yes | an infestation |
| `Spawner` | a vanilla spawner or trial spawner of spider, cave spider or silverfish | vanilla does | no | world generation, players |
| `Nest` | a cluster of vanilla infested blocks | on breaking (vanilla) | no | world generation |

| Insect | Modelled on (spec text only) | Power **[CS]** |
|---|---|---|
| `minecraft:spider` | the large insect | 150 |
| `minecraft:cave_spider` | the medium insect | 75 |
| `minecraft:silverfish` | the small insect | 40 |

Vanilla entities, models and textures. Only **hive-born** insects (scoreboard tag `foundry.hive`) get Foundry stats and
behaviour; every other spider stays vanilla.

Reused: `Camp::temp_at` and the climate module; `core/raids.rs` raid level; `Work::Guard`, guards and flee handling;
FIRE's flammability table (`core/fire_materials.rs`); recreation, food poisoning (`core/poison.rs`), cooks;
`core/thoughts.rs`, `core/chronicle.rs`; ANIMALS corpses and butchering.

Storage:

```rust
// core/infest/mod.rs (pure)
pub enum SiteKind { Hive, Spawner, Nest }
pub struct Site { pub id: u32, pub kind: SiteKind, pub pos: Pos, pub cells: Vec<Pos> /* Nest, max 32 */,
    pub outbreak: Option<u32>, pub clear: bool /* marked */ }
pub struct Hive { pub born: u64, pub next_insect: u64, pub next_spread: u64, pub next_jelly: u64, pub outbreak: u32 }
```

`Camp.infest_sites: Vec<Site>` (`core/sites.rs` is already faction colonies) and
`Camp.infest: InfestState { last_outbreak, next_site, outbreaks }`, all `serde(default)`.
A hive's clocks live on its **block entity** (it works with no colony and survives unload); the camp list is an index,
refreshed from block place and removal.

### Tests (section 0)

Unit `infest::tests::save`: round-trip; old saves load empty; a removed block drops its site.
PC: `/setblock ~2 ~ ~ foundry_settlements:hive`, save, rejoin: `/foundry infest` lists it.

## 1. Where an infestation can start (the overhead mountain model)

A cell is **eligible** when all hold:

| Rule | Value |
|---|---|
| air cell with a sturdy floor, 2 high | |
| a spider (1.4 wide) is spawned only where a 2x2 floor with 2 high air fits; elsewhere the cave spider or silverfish takes its place | |
| overhead mountain: no sky, and at least `infestation_roof_depth` (8) **[F]** blocks of `#minecraft:base_stone_overworld`, deepslate, ores, dirt or gravel in the 24 above | RW: overhead mountain roof |
| dark: block light <= `infestation_max_light` (7) **[F]** | |
| temperature above -17 C **[CS]**; below -8 C the weight falls linearly to 0 at -17 C **[CS]** | `Camp::temp_at` / climate |
| within 30 blocks of a colony structure (hut block, bed, workstation, stockpile) **[CS]** | |
| not a sealed 1x1x2 cell **[CS]** | |
| at least 8 blocks from the town hall block **[F]** | |

The player's counters are therefore the colony sim's: solid fill (no empty cell), light, cold, or build away from deep rock.

The search samples at most 64 cells per tick around random colony structures; it never scans the whole claim. Weight of
a cell = darkness factor `(8 - light) / 8` x temperature factor.

### Tests (section 1)

Unit `infest::tests::spot`: each rule alone rejects; temperature weight at -17, -12.5, -8, 20; roof counting ignores
planks and glass.
PC: `/foundry infest here` prints the verdict for the player's cell and the failing rule: in the open "has sky"; in a
dug-out cave under 10 stone "eligible"; with a torch "too bright".

## 2. The infestation event

- Per colony, checked once a day: not before day `infestation_first_day` (10) **[F]**; at least `infestation_days` (20)
  **[CS]** since the last; not during a raid; fewer than `infestation_max_hives` (30) **[CS]** hives; then with 35%
  **[F]** if an eligible cell is found. Difficulty peaceful: never.
- Hive count `n = clamp(1 + raid_level / 150, 1, 6)` **[F]** (`raids::level_of`). The first hive on the chosen cell, the
  rest on eligible cells within 6.
- Each hive starts with a guard of insects: silverfish, cave spider, spider in turn, 2 per hive **[F]**.
- Message "An infestation! Insects are coming out of the rock %s of %s.", chronicle `What::Infestation`, a Frontier
  marker (`I`) while any hive of the outbreak lives, a parrot warning is **not** given (they come without notice).
- Forced: `/foundry event infestation` (the existing command; refused with the reason when no cell is eligible).
- **Deep mining** (the colony sim's deep drill): a miner breaking stone below Y 0 has `infestation_mining_permille` (1, i.e.
  0.1%) **[F]** to release 3-6 insects with **no hive** **[CS]**, at most once per 5 days.

### Tests (section 2)

Unit `infest::tests::event`: day gates; cooldown; count from level; hive cap; raid block; mining roll and cooldown.
PC: dig the test cave, `/difficulty easy`, `/effect give @s minecraft:resistance infinite 4 true`,
`/foundry event infestation`: hive blocks and insects present, message names a direction (screenshot).

## 3. Hives

Block `foundry_settlements:hive`: no new art (a model layering vanilla honeycomb block, mushroom stem and cobweb
textures), light 4 **[F]**, flammable (FIRE: flammability 1.0 **[CS]**), hardness so that a stone axe or sword takes
about 12 s, explosion-resistant as wood. Silk touch does not collect it.

| Behaviour | Rule |
|---|---|
| insects | every 6000 ticks **[F]**, while its living insects < 2 **[F]** and the outbreak's < `infestation_insect_cap` (24) **[F]** |
| spread | every 2 days **[F]**: a new hive on an eligible cell within 10 **[CS]**, never in the 8 cells around another hive **[CS]**, while hives < the cap. The distance-to-structure rule does not apply to spread |
| jelly | 20 **[CS]** every 10400-12000 ticks (RW 26000-30000), none while 40+ lie adjacent **[CS]** |
| cold | at -17 C or colder: no insects, spread or jelly (dormant) |
| heat | a hive's room counts as heated toward 38 C **[CS]** (a heat source in `core/heating.rs`) |
| healing | not modelled (a block has no health) |
| broken or burnt | drops 30 jelly **[CS]** (burnt: none), removes the site, 2 angry insects if the outbreak has none alive **[F]** |

Block ticks only run in loaded chunks; on load, clocks catch up with at most one action each.

### Tests (section 3)

Unit `infest::tests::hive`: caps; spread neighbourhood; dormancy; jelly cap and catch-up.
PC: one hive in the cave, `/foundry infest age <ticks>` 12000: jelly items beside it; 48000: a second hive within 10.
Rebuild the room's walls as packed ice **around** the hive (`/fill ... minecraft:packed_ice replace minecraft:stone`, which
leaves the hive block), then `/foundry debug temp at ~ ~ ~ -20`: the hive still stands and ageing makes nothing.

## 4. Insects

Hive-born only. Attributes set at spawn:

| Insect | max health **[F]** | armour **[F]** | attack | speed |
|---|---|---|---|---|
| spider | 40 | 4 | 5 | vanilla |
| cave spider | 24 | 3 | 3, vanilla poison | vanilla |
| silverfish | 10 | 12 | 2 | vanilla |

- Always hostile, in light too: the 10-tick targeting driver (ANIMALS 4.2 / 9.3, in `e/insects.rs` for `hive` mobs) sets
  targets via `set_target(..) || set_brain_target(..)` (as `src/engine/world.rs`) from the flag table's `hive` flag and
  the allegiance lookup (side `Monster`), with `living_change_target` as the filter. No `register_goals` (it is per
  entity type and cannot cover datapack mobs) and no `MobRef::add_target_goal` (closed `GoalSpec` enum). Vanilla spiders
  drop targets in light, so I1's probe must show the 10-tick driver **holding** a spider's target in full light for 30 s.
- **Defence [CS]**: attack colonists, players, tamed animals within 10 of any hive of the outbreak, and whoever hurts
  them. With no target they return (`restrict_to` the hive, radius 10). Raiders and mobs are fought too.
- They break no blocks. Doors stop them; spiders climb walls, so a wall alone does not.
- Heat: above 100 C around them they take fire damage **[F]** (the colony sim's heatstroke tactic).
- Persistent while their hive stands; once the outbreak has no hive they become ordinary despawnable mobs.
- ANIMALS 9A's mob rules win: `harmless` never attacks, even from a hive; `neutral` only retaliates. Hives and events
  spawn with `LevelRef::spawn_mob`, which skips 9A's hooks, so they ask the kind's `event` spawn switch themselves; off
  removes it from hives (all three off: no infestation starts). Vanilla spawners follow the `spawner` switch.
- **Corpses and taming** (the wiki's numbers replace ANIMALS' shipped spider numbers for **every** spider, hive-born or
  not, and add silverfish; data only, which owner decision 4 there allows; MOBS P0 ships the rows. ANIMALS' section 9
  spider test tames by command and is unaffected):

| Kind | wild **[CS]** | min | trainability | hunger | other |
|---|---|---|---|---|---|
| spider | 0.4 | 4 | advanced | 0.56 **[CS]** | `tame_only_when_downed`, `guards`, revenge 0.5, `pack_slots` 2 |
| cave_spider | 0.3 | 3 | advanced | 0.4 | `tame_only_when_downed`, `guards`, revenge 0.5 |
| silverfish | 0.2 | 2 | simple | 0.1 | `tame_only_when_downed`, `guards`, revenge 0.5 |

  Tamed insects eat `spider_eye` and hive jelly.

  A hive-born insect cannot be tamed while any hive of its outbreak stands **[CS]**: "Its hive still stands." It carries
  `foundry.hive_locked` (MOBS 0.5 `traits`, written via MOBS P0's tag+flag writer); the camp tick, and its next join if
  it was unloaded, removes the tag once the outbreak has no hive. A tamed one loses `foundry.hive` (via the same writer),
  never breeds **[CS]**, and a tamed silverfish never burrows into stone (`entity_change_block_pre`). **Only hive-born
  insects are tougher.**

### Tests (section 4)

Unit `infest::tests::insects`: attribute table; defence radius; 2x2 clearance; tame refusal and release; harmless and spawn-off.
PC: with a hive, walk to 15 blocks: no pursuit past 10 from the hive; `/foundry animal down` a hive spider,
`/foundry animal tame`: refused; break the hive, tame again: succeeds. `/data get entity @e[type=spider,limit=1,
sort=nearest] attributes` shows max health 40.

## 5. Spawners and infested stone

- **Found** by: the spawners among loaded block entities of claim chunks (`LevelRef::block_entities`, one chunk per
  tick); a spawner counts when `SpawnData.entity.id` (or the trial spawner's config) is one of the three insects.
- **Nests**: a miner or a player breaking or being about to break an infested block, and the mine zone's existing scan,
  flood-fill the touching infested cells (max 32) into one site. Miners never break a known nest cell: they mine around
  it ("Insects in the rock").
- Only spider, cave spider and silverfish spawners are sites (owner decision); every other spawner is left alone.
- Sites appear in the Infestation list and on Jade. Vanilla behaviour of spawners and infested blocks is unchanged.
- Rule `infestation_sites` (off: only real hives are tracked).

### Tests (section 5)

Unit `infest::tests::sites`: spawner id filter; nest flood fill and cap; miner avoids; a broken spawner drops the site.
PC: `/setblock ~4 ~ ~ minecraft:spawner{SpawnData:{entity:{id:"minecraft:cave_spider"}}}` and a 3x1 line of
`minecraft:infested_stone`; break one infested block: `/foundry infest` lists a spawner and a nest. A zombie spawner is
not listed.

## 6. Clearing: a colony job

- **Marking**: Town hall > *Infestation* page: each site with kind, distance, depth, insects alive, buttons *Clear* /
  *Leave*. Guards **auto-clear hives only** (rule `infestation_auto_clear`, default true); spawners and nests always wait
  for the button, so mob farms survive (owner decision).
- `JobKey::ClearSite { site, slot }`, `Work::Guard`. Party: slots 0 and 1 for a hive outbreak or spawner, slot 0 for a
  nest **[F]** (one colonist per key). The site record holds `party: [Option<ColonistId>; 2]` and `gathered`: each guard
  walks to the nearest reachable cell within 12 and waits; when every slot is filled and there, they advance together.
  A slot freed by death or hunger sends the other back to wait. Stages: fight (existing `Attack`), then
  `Action::Smash` on the hive or spawner (200 ticks / speed), or on each nest cell (the silverfish is fought).
- A guard below 35% health falls back to the gathering cell (existing flee threshold applies).
- Refusals through the reason system: "Needs 2 guards", "No path to the hive", "Guards have no weapons".
- No path: the player digs the way; colonists do not tunnel.
- Civilians treat hive insects as threats (flee) and never take jobs within 12 of a living hive.
- **Reward**: when an outbreak's last hive and insects are gone: message "The infestation is cleared.", thought
  `defeated_infestation` (+4, 10 days **[CS]**) for every colonist, XP 6 to the guards. Players may do all of it by
  hand with the same reward.

### Tests (section 6)

Unit `infest::tests::clear`: two guards claim two slots and advance only together; one guard waits with "Needs 2 guards"; a nest needs one; auto only for hives; refusal texts; civilians' keep-out; reward once.
PC: hive in a lit tunnel off the colony, two armed guards hired: they gather, kill, smash; `/foundry thoughts <name>`
shows +4. With one guard: "Needs 2 guards".

## 7. Hive jelly

New item `foundry_settlements:hive_jelly` (original icon). Stack 64.

| Property | Value |
|---|---|
| nutrition (colonist units, `core::nutrition`) | 2 **[F]**; players: 1 hunger, quick eat (0.8 s) |
| rot | never **[CS]**; deteriorates outdoors like other goods |
| eaten raw | no raw-food mood penalty; recreation +8 **[CS]**; food poisoning 2% **[CS]** |
| cooking | counts as one meat in cook recipes (the meal then gives no recreation) |
| trade value | 1 emerald per 5 **[F]** (`traders::value`) |
| animals | food for the three insects (`animal_food`: 0.25) |

### Tests (section 7)

Unit `infest::tests::jelly`: nutrition; never spoils; recreation; cook substitution.
PC: `/give @s foundry_settlements:hive_jelly 40`, put in stock, `/foundry needs <name> 10 80`: the colonist eats it;
`/foundry info <name>` shows recreation up.

## 8. Config, commands, UI, Jade, lang

**Rules** (`/foundry config <key> [value]`, op 2, live):

| Key | Default |
|---|---|
| `infestations` (the event and hive spawning; off freezes hives) | true |
| `infestation_first_day` (0..1000) | 10 |
| `infestation_days` (1..1000) | 20 |
| `infestation_max_hives` (0..128) | 30 |
| `infestation_insect_cap` (0..96) | 24 |
| `infestation_roof_depth` (1..24) | 8 |
| `infestation_max_light` (0..15) | 7 |
| `infestation_spread` | true |
| `infestation_mining_permille` (0..100) | 1 |
| `infestation_sites`, `infestation_auto_clear` (hives only) | true |

**Commands** (op 2; at most one optional argument): `/foundry infest` (sites and clocks), `/foundry infest here`,
`/foundry infest age <ticks>`, `/foundry infest clear` (removes all hives and hive-born insects),
`/foundry event infestation`.

**UI**: the *Infestation* page of the town hall, a drawn window; no chest grid.

**Jade**: hive "Insects %s, next hive in %s", "Dormant (too cold)"; insect "Hive-born"; spawner "Insect nest",
"Marked for clearing". Insects keep their vanilla names.

**Lang** (en_us and de_de, every `line!` with its English fallback):

| Key tail | en_us | de_de |
|---|---|---|
| block, item | Insect hive / Hive jelly | Insektenstock / Stockgelee |
| jade | Insects %s, next hive in %s / Dormant (too cold) / Hive-born / Insect nest / Marked for clearing | Insekten %s, nächster Stock in %s / Ruht (zu kalt) / Aus dem Stock / Insektennest / Zum Räumen markiert |
| event | An infestation! Insects are coming out of the rock %s of %s. | Ein Befall! Insekten brechen %s von %s aus dem Fels. |
| cleared | The infestation is cleared. | Der Befall ist beseitigt. |
| tame refusal | Its hive still stands. | Sein Stock steht noch. |
| reasons | Needs 2 guards / Guards have no weapons / No path to the hive / Insects in the rock | Braucht 2 Wachen / Die Wachen haben keine Waffen / Kein Weg zum Stock / Insekten im Fels |
| page | Infestation / Clear / Leave / Hive / Spawner / Nest | Befall / Räumen / Lassen / Stock / Spawner / Nest |
| thought | Defeated an insect infestation | Insektenbefall besiegt |
| cell verdicts | eligible / has sky / roof too thin / too bright / too cold / no building near | geeignet / unter freiem Himmel / Decke zu dünn / zu hell / zu kalt / kein Gebäude in der Nähe |

Tests: `lang_tests` parity; `rules_tests` per key; command registration parses.

## 9. Sunrise API gaps

**None confirmed**; no PR search was needed.

| Need | Answered by (SDK `846e8b1944`) |
|---|---|
| hive block with its own clock | block entity, `block_entity_tick` |
| roof, light, sky, temperature | `LevelRef::block_state`, `brightness`, `can_see_sky`, `biome_properties` |
| spawners | `LevelRef::block_entities`, `block_entity_data` |
| spawn and stat insects | `LevelRef::spawn_mob`, `LivingRef::set_attribute_base` |
| always hostile, defend | 10-tick driver calling `MobRef::set_target` / `set_brain_target` (in `e/insects.rs`; no `register_goals`), `restrict_to`, `living_change_target` |
| silverfish burrowing, burnt hive | `entity_change_block_pre`, `block_burn`, `block_drops` |

Prove on the PC in slice I1: (a) `brightness` returns block light separately on the server; (b) the spawner's entity id
is readable from block entity data; (c) the 10-tick `set_target` / `set_brain_target` driver keeps a spider attacking in
full light for 30 s (vanilla drops the target in light).

## 10. FEATURES rows

| # | Area | Feature | Status | Evidence |
|---|------|---------|--------|----------|
| 140 | Threats | Infestation event under overhead mountains (darkness, temperature, distance, cooldown; switchable) | Todo | INFESTATION I1, I2 |
| 141 | Threats | Hives: insects, spreading, dormancy in cold, flammable | Todo | INFESTATION I2 |
| 142 | Threats | Hive insects (spider, cave spider, silverfish): stats, defence, tame after the hives fall | Todo | INFESTATION I3 |
| 143 | Threats | Deep mining can wake insects | Todo | INFESTATION I2 |
| 144 | World | Insect spawners and infested stone are tracked as hive sites; miners avoid nests | Todo | INFESTATION I4 |
| 145 | Work | Guards clear hive sites; civilians keep away; reward thought | Todo | INFESTATION I5 |
| 146 | Food | Hive jelly: from hives, eaten and cooked | Todo | INFESTATION I6 |
| 147 | UI | Infestation page, Jade lines, map marker | Todo | INFESTATION I7 |
| 148 | Config | `infestation*` rules and `/foundry infest` | Todo | INFESTATION I0 |
| 149 | UI | `/foundry guide` pages for infestations, en and de | Todo | INFESTATION IG1 |

## 11. Slices (wave 6, after MOBS wave 5; I0 may be built beside MOBS P0 and merges after it)

**I0 takes every shared edit**, with stubs that call per-slice files. Paths: `c/` = `core/infest/`, `e/` =
`engine/infest/`; each slice owns its tests `core/infest/tests/<name>.rs`. I0 needs ANIMALS S0 (flag table).

| Shared file | I0 puts in it |
|---|---|
| `core/jobs.rs` | `ClearSite { site, slot }` (one claim per slot: the board holds one colonist per key), `Action::Smash`, the reason variants |
| `core/camp.rs` | `infest_sites`, `infest`; planning and stage lines calling `c/*`; civilian keep-out; the miner's nest skip |
| `core/chronicle.rs`, `core/thoughts.rs` | `What::Infestation`; `defeated_infestation` |
| `core/heating.rs`, `core/fire_materials.rs` | the hive as a heat source; the hive's flammability row |
| `core/mod.rs` (`nutrition`), `core/perish.rs`, `core/recreation.rs`, `core/poison.rs`, the cook recipe list | one line each calling `c/jelly.rs`; module line |
| `core/rules.rs`, lang (all keys but `guide.*`) | section 8 |
| `engine/commands.rs`, `core/screens.rs`, `engine/screens.rs` | `infest` command and page branches calling stubs |
| `engine/mod.rs`, `lib.rs` | modules, hook entry points calling `e/*` |
| hive block with its block entity, hive jelly item | registration, models and placeholder art, loot |

The insect data rows are MOBS P0's. **After I0**, shared files are edited only in these orders: `core/traders.rs`
(MOBS T0, P1, then I6: the value line); `engine/jade.rs`, `core/jade_view.rs` (MOBS MJ1, then I7);
`engine/guide_pages.rs`, `guide.*` lang (MOBS MG1, then IG1).

| Slice | Owns | Needs | Hours |
|---|---|---|---|
| I0 seam | the table above, `c/mod.rs` (save types), `e/mod.rs` | ANIMALS S0 | 10 |
| I1 PC probe, spot search | `c/spot.rs`, `e/spot.rs` | I0 | 6 |
| I2 event, hives, mining | `c/{event,hive}.rs`, `e/hive.rs` | I1 | 9 |
| I3 insects (10-tick `set_target`/`set_brain_target` driver) | `c/insects.rs`, `e/insects.rs` | I0; MOBS P0; ANIMALS M1, R2, T1, A1, N1 | 9 |
| I4 sites | `c/sites.rs`, `e/sites.rs` | I0 | 5 |
| I5 clearing job | `c/clear.rs`, `e/clear.rs` | I2, I4 | 9 |
| I6 jelly | `c/jelly.rs` | I0 | 5 |
| I7 page, Jade, marker | `c/ui.rs`, `e/view.rs`, the Jade lines | I2, I4; MOBS MJ1 | 5 |
| IG1 guide pages (`infestation`, `hives`, `clearing`, `hive_jelly`; en_us, de_de) | the guide files | all; MOBS MG1 | 3 |
| IART1 jelly icon, hive model | `tools/make_infest_art.py`, assets | I0 | 3 |

Order: I0; then I1, I3, I4, I6, IART1; then I2; then I5, I7; then IG1.

**Estimate:** 64 worker-hours; with review (+25%) **about 80**. **PC: about 10 PC-hours** (probe 1.5, eight slice runs,
one integration pass 1.5).

## 12. Owner decisions (2026-12-07; no open decisions)

1. Only spider, cave spider and silverfish spawners are hive sites.
2. Guards auto-clear hives only; spawners (and nests) wait for the button, so mob farms survive.
3. Only hive-born insects are tougher.
4. Spider wildness 0.4, cave spider 0.3, from the wiki.
5. Players see vanilla names only. A mob's event-spawn switch also stops hives and the event from spawning it.

## 13. Review response

Answers to the spec review (`d1b06d70`) where it touches this spec.

| # | Level | Answer |
|---|---|---|
| 1 | blocker | MOBS 0.5's `traits`: hive-born insects are locked against taming by tag; no change to corpses |
| 2 | blocker | Fixed. No borrowed name in ids, lang, Jade or tests; the `roles` rows are gone (0, 4, 8) |
| 7 | major | Fixed. I0's shared-file table, merge orders, engine and test files per slice (11); insect data rows moved to MOBS P0 |
| 8 | major | Fixed. IG1, row 149 |
| 9 | major | Fixed (revised in round 2, A). 10-tick `set_target` / `set_brain_target` driver in `e/insects.rs` + `living_change_target` filter, no `register_goals`; I1 probe (c) shows it keeping a spider attacking in full light for 30 s (4, 9, 11) |
| 10 | major | Fixed. `ClearSite { site, slot }`, party and gather state, unit cases with two guards and one (6) |
| 11 | minor | Fixed. `Camp.infest_sites` |
| 16 | minor | Fixed. Jade and "Guards have no weapons" rows (8) |
| 18 | minor | Fixed. 2x2 clearance for spiders; walls no longer claimed to stop them (1, 4) |
| 19 | minor | Fixed. The cold test fills around the hive (3); the spider number change is stated (4) |
| R2-A | major | Fixed. Dropped `register_goals` / `AllyTarget` in favour of the 10-tick `set_target` / `set_brain_target` driver (4, 9, I1, I3) |
| estimate | | 64 slice hours, about 80 with review, about 10 PC-hours |
