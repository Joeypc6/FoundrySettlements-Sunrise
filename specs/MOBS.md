# MOBS: farm, pets, wild animals, night threats, golems, factions, events, bosses

Spec only. Written 2026-12-07 against Foundry `75a03c02` (local main), the ANIMALS amendment `99e72010` and Sunrise `origin/main` `846e8b1944`
(`.sunrise/sdk/surface.json`). Builds on `specs/ANIMALS.md` (the systems spec: data map, knock-outs, corpses, taming,
handler, allegiance, per-mob config, hunger); insects and hives are `specs/INFESTATION.md`.
**[CS]** = the colony-sim wiki; **[F]** = Foundry's own number. Every **[F]** number is a rule or data.
The colony sim ticks x 0.4 = Foundry ticks.
The review the spec review (round 1 `d1b06d70`, round 2 `4fc2e0bb`) is applied; section 18 answers it by finding number. VILLAGES is cited at
`bda9f9bd` (with its V1 / Sunrise #8301 update).

## 0. Target design (read first)

### 0.1 Rules for every mob here

1. A mob is the vanilla entity: never a new entity type, model or texture. **Players see vanilla names only** (ANIMALS,
   Naming): no the colony sim name in lang, ids, tags, rule keys, commands, Jade, guide pages or the mod page. This spec's
   text may say "as the colony sim's X". Models are vanilla or MineColonies. New item icons are original.
2. Every mob obeys ANIMALS 9A's mob rules: behaviour `vanilla` / `neutral` / `harmless`, and spawn switches `natural`,
   `spawner`, `event`. The rules beat this file: a `harmless` kind never attacks, also in events. `LevelRef::spawn_mob`
   skips 9A's hooks, so **every Foundry spawn in this file asks the `event` switch first** and, when off, picks another
   kind or does nothing (owner decision: a mob's event-spawn switch also stops Foundry events from spawning it). That
   covers caravan animals, rising dead, phantoms, events and hives. A golem a player orders or builds is not an event.
3. Per-kind numbers live in ANIMALS' data map `foundry_settlements:animal`. Section 0.3 adds fields to it. What a mob
   may become (tamed, downed, corpse) is never read from "it has a row": it is 0.5's `traits`.
4. Every behaviour has a switch (section 12). Off means vanilla.
5. Hooks never take the Foundry lock (ANIMALS 2.2). Periodic work runs on the camp tick, never per-entity per tick.

### 0.2 Reused

| Have | Where | Used for |
|---|---|---|
| human corpses (`Corpse`, `Origin`), graves, Undertaker, gear on the corpse | `core/corpses.rs` | rising dead (6) |
| `rest`, `asleep`, beds | `core/camp.rs` | sleepless phantoms (7) |
| RC3 events, `Guest`, `/foundry event <kind>` | `core/events.rs`, `engine/commands.rs:2086` | cured villagers, mob events |
| caravans, prices, drawn trade window | `core/traders.rs`, `core/ui/trade.rs` | witch and Piglin trade, pack caravans |
| raid level, amount, spawn points, cultures, `Active`, the `foundry_raid` tag | `core/raids.rs`, `core/raid_run.rs`, `engine/raid_world.rs` | undead nights, event size, Illagers |
| factions, goodwill, `Roster` | `core/factions.rs`, `core/diplomacy.rs` | Piglins, Illagers |
| thoughts, chronicle | `core/thoughts.rs`, `core/chronicle.rs` | all |
| Fisher | `core/fishing.rs` | water life (5) |
| `beekeeper` hut; herder huts, `Gather`, `Haul` training, pens | `core/building.rs`; ANIMALS 5 | farm work |
| doctor, hospital bed, carry | `core/surgery.rs`, ANIMALS 5.4 | zombie villager cure |
| damage record and repair (FEATURES 108) | `core/damage.rs` | Enderman block theft |

### 0.3 Data extensions (added to the ANIMALS schema by slice P0)

All optional. For a kind with a row, `tameable`, `downable` and `corpse` default to **true**; the rest change nothing
when absent.

| Field | Type [default] | Meaning |
|---|---|---|
| `tameable` | bool [true] | false: no taming, by player or colonist, and no text says it can be tamed |
| `downable` | bool [true] | false: ANIMALS' knock-out rolls never apply |
| `corpse` | bool [true] | false: it dies as vanilla (drops, experience), never a butcherable corpse |
| `breeds` | `[{ "key", "pack_slots", "train_bonus" }]` [none] | on taming one is picked and saved in `AnimalData.breed` |
| `pack_slots` | 0..9 [0] | stacks it carries as a pack animal |
| `kin_revenge` | bool [false] | same kind within 16 joins a revenge |
| `predator` | `{ "max_prey_size": f32 }` [none] | hunts when hungry |
| `thief` | `food` or `items` [none] | steals from stockpiles |
| `ward` | `phantom` or `raid` [none] | `phantom`: keeps phantoms off; `raid`: warns of raids |
| `mood` | thought id [none] | colonists within 8 of a tamed one get it |
| `hauls` | bool [false] | hauls when tamed, without training |

Water life (section 5) is **not** a field here (a row would make fish tameable): it is its own data map
`foundry_settlements:water_life` (`school`, `ink`, `helper`).

### 0.4 Shipped data rows (ANIMALS 1.2 schema; P0 adds them to the tag and map, INFESTATION's insect rows included)

Farm animals, llamas, camels, horses, creeper, spiders and zombies already ship with ANIMALS 1.3. Wildness for cat 0,
fox 0.75, turtle 0.75, wolf 0.85 **[CS]**; the rest **[F]**. `hunger` (nutrition a day, tamed only, ANIMALS 5A) **[F]**.

| Kind | wild | min | foods | train | hunger, grazes | other |
|---|---|---|---|---|---|---|
| wolf | 0.85 | 9 | bone, meats | advanced | 0.45 | nuzzle 12, `guards` |
| cat | 0 | 0 | cod, salmon | intermediate | 0.2 | nuzzle 12 |
| ocelot | 0.6 | 6 | cod, salmon | simple | 0.3 | |
| parrot | 0.4 | 4 | seeds | simple | 0.05 | nuzzle 24 |
| fox | 0.75 | 8 | sweet_berries, glow_berries, chicken | intermediate | 0.25 | |
| panda | 0.7 | 7 | bamboo | intermediate | 0.9 | nuzzle 48 |
| polar_bear | 0.9 | 10 | cod, salmon, meats | advanced | 0.9 | |
| turtle | 0.75 | 8 | seagrass | none | 0.2 | |
| frog, axolotl | 0.5 | 5 | their breeding food | none | 0.1 | |
| bee | 0.8 | 8 | `#minecraft:flowers` | none | 0 | `corpse` false, `downable` false |
| armadillo | 0.5 | 5 | spider_eye | none | 0.2 | section 4 |
| hoglin, ravager, sniffer | section 3 | | | | 0.8, 1.2, 1.6; hoglin and sniffer graze | |
| strider | 0.35 | 3 | warped_fungus | none | 0.5 | section 1 |
| allay | 0 | 0 | amethyst_shard | none | 0 | `corpse` false, `downable` false (9.3) |
| zombie_villager | | | | | 0 | `tameable` false, `corpse` false; downable (6.2) |
| spider, cave_spider, silverfish | INFESTATION 4 (replaces ANIMALS 1.3's spider numbers) | | | | | |

**No row at all** (so never tamed, downed or butchered): ender dragon, wither, warden, elder guardian, bat, cod, salmon,
pufferfish, tropical fish, squid, glow squid, dolphin, guardian, iron golem, snow golem.

**Shipped mob rules** (`foundry_settlements:mob_rules`): `witch` and `enderman` `neutral`. The creeper is ANIMALS 9B.

### 0.5 ANIMALS extensions (all built by P0; ANIMALS.md is not edited)

**One resolver** replaces "has a value in the map" as the test:

```rust
// core/mobs/traits.rs (pure)
pub struct Traits { pub tameable: bool, pub downable: bool, pub corpse: bool }
pub fn traits(kind: &str, row: Option<&AnimalDef>, tags: &[String]) -> Traits;
```

Applied in this order; a later step only takes away:

| Step | Case | Result |
|---|---|---|
| 1 | players, colonists, entities tagged `foundry_raid`, **ender dragon, wither, warden** (hard list in code, no data pack can undo it) | all false |
| 2 | no data-map row | all false |
| 3 | the row's `tameable`, `downable`, `corpse` | as written |
| 4 | tag `foundry.risen` (a risen corpse, 6.1) | all false |
| 4 | tag `foundry.visitor` (caravan animals, 1.2) or `foundry.hive_locked` (INFESTATION 4) | `tameable` false |

An infected colonist is always a `zombie_villager` (VILLAGES 5), so its row already keeps it from becoming an animal
corpse or being tamed; VILLAGES' `living_death` record is not cancelled by ANIMALS. A risen one is also kept from
converting (`living_conversion_pre` cancels for `foundry.risen`), so the tag cannot be lost to a drowned or zombie
conversion.

| ANIMALS type or rule | File (S0 / owner) | Extension |
|---|---|---|
| schema 1.2 | `core/animals/mod.rs` (S0) | the fields of 0.3 |
| `AnimalData` | `core/animals/mod.rs` (S0) | `breed: u8` (0 none; on the entity, so player-owned animals have it), `pack_key: u128` (0 none) |
| pack load | the world stack store that keeps `Corpse::gear_key` stacks | stacks with components live there under `pack_key`; the pure core sees only `(item, count)` rows |
| flag table 0.2 | `engine/animals/table.rs` (S0) | `Flags` gains `tameable`, `downable`, `corpse_ok` (from `traits`), `calm`, `hive` (tag `foundry.hive`), `mad` (tag `foundry.mad`), `loot` (tag `foundry.loot`, set while a fox carries stolen food). One P0 tag+flag writer adds or removes `foundry.mad`, `foundry.hive`, `foundry.hive_locked`, `foundry.held`, `foundry.risen`, `foundry.visitor`, `foundry.neutral`, `foundry.hostile` and `foundry.loot`, writing the scoreboard tag and updating (or inserting) the flag-table row together so tags set after join are seen at once |
| `Creature::is_threat()` 0.3 | `core/mod.rs` (S0), `engine/world.rs` | `Creature` gains `calm`, `mad`, `carrying_loot` (filled in `engine/world.rs` from the flag table). Threat = not downed, not corpse, not tamed, and (`mad` or `carrying_loot`, or `hostile` and not `calm`). A neutral witch, Enderman or unprovoked overworld hoglin is no guard threat; a mad wolf, a mad overworld hoglin, and a fox carrying stolen food are threats |
| knock-outs 2.1 | `c/knock.rs`, `e/downed.rs` (A1) | gate on `downable`, not on tameable |
| wake 2.3 | `e/downed.rs` (A1) | an entity tagged `foundry.held` does not wake (6.2) |
| corpses 3.1 | `c/corpse.rs`, `e/corpse.rs` (A2) | gate on `corpse_ok`, not on tameable |
| taming 4, `/foundry animal info` | `c/tame.rs`, `e/tame.rs` (T1) | gate on `tameable`; the refusal and info say why |
| mob rules 9A | `c/mobrules.rs`, `e/mobrules.rs` (M1) | per entity: kind rule `harmless` wins; else tag `foundry.hostile` means `vanilla`, tag `foundry.neutral` means `neutral`; else the kind rule. M1 keeps `calm` current |
| allegiance 9.1 | `c/allegiance.rs` (R1) | tag `foundry.visitor`: faction person of the caravan's faction (no `Owner` is set) |
| Targeting driver 9.3 | `e/goals.rs` (R2) | 10-tick driver (`set_target(..) \|\| set_brain_target(..)`, no `register_goals`) also drives `hive` (INFESTATION 4) and `mad` (10) mobs, which are Hostile to everyone not of their kind; `living_change_target` stays the filter |

**For the lead:** A1, T1, A2, M1, R1 and R2 each need their row above in their brief. S0 is being built against ANIMALS
`0b5a4302`/`78c3e2fc`; when `specs/ANIMALS-INTERFACES.md` lands, P0 builds on its frozen stubs and keeps their names.
Where an owning slice has already merged, P0 (or the first MOBS slice after it) makes the one-line gate change there.
ANIMALS 1.3's spider row is superseded (0.4), so S0's "shipped rows decode" test must not pin the old numbers.

### Tests (section 0)

Unit `mobs::tests::data`: each new field decodes and merges; shipped rows decode; a kind with spawn off is never chosen
by any picker; `harmless` beats events; the per-entity behaviour order.
Unit `mobs::tests::traits`, one case each: dragon, wither and warden with a pack-added row (all false); fish and bat (no
row); bee and allay (no corpse); `zombie_villager` (downable only); a `zombie` (all true) and the same tagged
`foundry.risen` (all false); a raider; a caravan llama; a hive-locked spider.
Unit `mobs::tests::threats`: a mad wolf is a threat; a mad overworld hoglin is a threat even when tagged `foundry.neutral`;
an unprovoked neutral witch, Enderman or overworld hoglin is not; a fox is a threat only while carrying stolen food
(`carrying_loot`); P0's tag+flag writer updates both tag and flag-table row for an entity that was unflagged at join.
PC (with A1, A2, T1 merged; Easy, player protected): kill a wither (`/summon minecraft:wither ~6 ~ ~ {NoAI:1b}`): nether
star drops, no entity tagged `foundry.corpse`; the same for an infected zombie villager (VILLAGES 5 setup: the ordinary
human corpse appears) and for a risen colonist (6.1 setup: `/foundry corpses` lists it again).
PC with P0 only: `/reload`, `/summon minecraft:llama ~2 ~ ~`, `/foundry animal info` lists `pack_slots 5`.

## 1. Farm animals and pack animals

ANIMALS already gives cow, mooshroom, sheep, pig, chicken, goat, rabbit, horse, donkey, mule, llama and camel their
taming, pens, huts and milk/shear/egg products. This section adds only what is missing.

| Kind | Added |
|---|---|
| cow, mooshroom, sheep, pig, chicken, goat, rabbit | nothing beyond ANIMALS |
| horse | `pack_slots` 4 |
| donkey, mule | `pack_slots` 6 |
| llama, trader_llama | `pack_slots` 5 |
| camel | `pack_slots` 7 |
| strider | tameable (0.35), `pen` false, `pack_slots` 5 |

### 1.1 Pack animals (extension: ANIMALS has no pack load)

- **Load**: at most `pack_slots` stacks, kept with their components in the world's stack store under
  `AnimalData.pack_key` (0.5), as a corpse's gear is. Separate from vanilla chests and saddles. Death, becoming a corpse
  and release drop it; a Carry On move keeps it (the key travels with the entity).
- **Player**: the animal window (ANIMALS 7.3) gets a *Pack* page: a text list (item, count), buttons *Load held stack*
  and *Unload* per row. No slot grid. This is how a strider carries goods over lava.
- **Haulers**: a `Haul` job whose source holds more than one load and lies 24+ blocks [F] from the stockpile takes a free
  tamed pack animal: `JobKey::PackHaul { animal }`, leash, load up to `pack_slots`, walk, unload, return it. Striders are
  never taken (colonists cannot walk on lava). Rule `pack_animals`.

### 1.2 Trader caravans bring pack animals

A caravan arrives with `1 + purse/400` [F] (max 3) llamas, or camels in desert biomes, leashed to the lead trader, tag
`foundry.visitor` (never tameable, allegiance as the traders', 0.5; no `Owner` is set). Each adds 15% [F] to the
caravan's stock. They leave with it; killing one costs `KILL_ALLIED_VISITOR`. With the kind's `event` spawn switch off
the caravan comes without them. Rule `caravan_animals`.

### Tests (section 1)

Unit `mobs::tests::pack`: slot limit; components survive load and unload; drop on death; hauler picks the nearest free animal, never a strider, never one
under 24 blocks; caravan animal count and stock factor.
PC: `/summon minecraft:donkey ~2 ~ ~`, `/foundry animal tame`, `/give @s minecraft:cobblestone 64`, Pack page, *Load
held stack*, save and rejoin, *Unload*: 64 back. `/foundry caravan bulk`: llamas arrive leashed and leave with the
caravan (screenshot).

## 2. Pets: wolf, cat, ocelot, parrot, fox

| Kind | Wild | Tamed |
|---|---|---|
| wolf | packs, `kin_revenge`, `predator` (prey size <= 1.4) | one of two traits, half each [F] (`breeds`): *Carries more* (`pack_slots` 2) or *Quick learner* (training steps -1, min 1) |
| cat | | `mood: pet_cat` (+2 [F], 8 blocks, no stack), `ward: phantom` |
| ocelot | | `ward: phantom` |
| parrot | | `ward: raid`, `mood: pet_parrot` (+1 [F]) |
| fox | `thief: food` | stops stealing |

- **Predators**: wild animals have no hunger (ANIMALS 5A), so a wild predator hunts on its own clock: at most once a
  day, 25% [F], the nearest prey within 24 (a tamed predator that is Starving does the same): wild or
  penned animals up to `max_prey_size`, or a colonist who is alone (no other within 16) and downed. Never players. A
  penned victim raises "A %s is hunting your animals!". Rule `predators`.
- **Phantom ward**: no Foundry phantom (7) spawns, and `player_spawn_phantoms` is denied, with a tamed warding animal
  within 16 [F].
- **Parrot warning** (RAIDS has no dusk notice of its own: it warns when the raid spawns): when `camp.raids.next` is
  pending at dusk, read before that nightfall books the next one, or an undead night or rampage (10) is due, one tamed parrot within the claim squawks at dusk (`entity.parrot.
  imitate.pillager`) and members get "Your parrot is restless. Something is coming." Once a night.
- **Fox theft**: at night a wild fox within 32 of a stockpile walks to it, takes 1 food item into its mouth (the vanilla
  held item), is tagged `foundry.loot` through P0's tag+flag writer (cleared on drop or tame), and flees. Killing or
  downing it drops the food. One theft per fox per day, 3 per colony per night [F]. A guard treats a fox carrying stolen
  food as a threat (`Creature::is_threat()`, 0.5). Rule `fox_theft`.

- **Village cats** (VILLAGES 2.4 asks): Foundry **wants** colonies to attract stray cats as villages do, under the cat's
  mob rules. If VILLAGES V1's PC run shows vanilla's cat spawner counts colonist beds, nothing is built. If it does not,
  slice P2 spawns them: once a day, 25% [F], while the colony has fewer than 1 cat per 4 colonist beds (max 3 [F]).

### Tests (section 2)

Unit `mobs::tests::pets`: trait pick and effect; training steps floor; predator chooses prey by size, never a player, never
a colonist in company; ward radius; one warning a night; theft caps.
PC: tame a cat beside a bed, open a colonist sheet within 8: "+2". Place a stockpile with 10 bread, `/time set midnight`,
`/summon minecraft:fox ~8 ~ ~`, wait 60 s: `/foundry corpses` unchanged, stock count 9, the fox holds bread (screenshot).
`/foundry animal tame` a parrot, `/foundry debug raid tonight`: at dusk the warning line appears.

## 3. Wild beasts: polar bear, panda, hoglin, ravager, sniffer

| Kind | Data (over ANIMALS 1.3) |
|---|---|
| polar_bear | `kin_revenge`, revenge_harm 0.9, `predator` (<= 1.0), body_size 2.2 |
| panda | `kin_revenge`, revenge_harm 0.5 |
| hoglin | wildness 0.7, foods crimson_fungus, carrot; `pen` true, herd swineherder; `kin_revenge`, revenge_harm 0.6; breeds with crimson fungus |
| ravager (as the colony sim's war beast) | wildness 0.9, min 12, foods meats, `tame_only_when_downed`, `guards`, trainability advanced, body_size 2.5 |
| sniffer (as the colony sim's rare passing beast) | wildness 0.97, min 16 [F], body_size 4.0, revenge_harm 1.0, revenge_tame 0.5, trainability intermediate |

**Overworld hoglins.** A biome modifier adds hoglins (weight 4 [F], group 2-3) to forest biomes. A hoglin is a `Monster`,
so each part of that is handled:

| Matter | Rule |
|---|---|
| marking | `finalize_spawn` outside the Nether adds the tags `foundry.overworld` and `foundry.neutral` (its editor writes tags, no NBT) |
| zombifying | on `entity_join_level`, `merge_nbt {IsImmuneToZombification:1b}` for the tag |
| switch | the biome modifier is fixed at registration: with `overworld_hoglins` off, `finalize_spawn` vetoes the spawn |
| despawn, Peaceful | persistence required, and `mob_despawn` keeps the tag (they are animals) |
| mob cap | persistent mobs leave the monster count, so spawning is vetoed with 4 [F] tagged hoglins within 128 blocks |
| threat | `calm` (0.5): guards ignore it until it is provoked |
| young | `baby_entity_spawn` with a tagged parent tags the child the same way |

Nether hoglins are untouched.

- **Ravager**: obeys ANIMALS allegiance once tame. A wild one, or one left from a vanilla raid, can be downed and taken.
  A **Foundry raid** ravager cannot (tag `foundry_raid`: ANIMALS 1.3's raider refusal stands). A tamed ravager never
  breaks leaves or crops (`entity_mob_griefing` denied).
- **Passing sniffer** (event `sniffer`, 10): one sniffer arrives at the claim edge with max health 100 [F] and tag
  `foundry.passing`, wanders 2 days, then walks out and is discarded. Killing it adds loot table
  `foundry_settlements:entities/passing_sniffer` (12-24 emeralds, torchflower seeds, pitcher pods [F]) at butchering or
  death. Taming it removes the tag and it stays.

### Tests (section 3)

Unit `mobs::tests::beasts`: kin revenge radius; tags only outside the Nether; switch veto; local cap; young tagged;
passing timer, leave, and tame cancels leave; bonus loot only with the tag; a raid ravager is refused.
PC (Easy, player protected): `/summon minecraft:panda ~3 ~ ~`, `/summon minecraft:panda ~5 ~ ~`, hit one: both approach.
`/foundry event sniffer`: message with direction; `/data get entity @e[type=sniffer,limit=1] Health` is 100. Down a
ravager (`/foundry animal down`), `/foundry animal tame`: it ignores you and fights a summoned zombie. In a new forest
chunk find a tagged hoglin: `/data get entity ... IsImmuneToZombification` is 1b, an armed guard beside it does not
attack, `/difficulty peaceful` leaves it.

## 4. Bees, armadillos, bats

- **Apiary** (beekeeper hut, MineColonies `BuildingBeekeeper`): the worker keeps the hives within the hut's range (level
  x 1, max 6 [F]). `JobKey::HiveHarvest { pos }` when `honey_level` is 5: takes shears (3 honeycomb) or a glass bottle
  (honey bottle) from stock by the hut's *Harvest* setting (comb / honey / both), sets `honey_level` 0 with
  `set_block_property`, which angers no bee. `Breed` with flowers while bees < hives x 3. No hive: reason "No beehive".
- **Armadillo**: `pen` true, herd shepherd, product `interact` brush -> `armadillo_scute`, interval 12000 [F].
- **Bats** (no data row: never tamed, downed or butchered): resting bats inside a claim leave 1 **guano** on the floor below
  them per day, max 8 items near one spot [F]. Guano (new item, original icon) crafts 1 -> 3 bone meal and is accepted by
  Foundry's farmers as fertiliser. Rule `bat_guano`.

### Tests (section 4)

Unit `mobs::tests::apiary`: harvest only at level 5; tool by setting; hive cap by hut level; guano clock and cap.
PC: build a beekeeper hut, `/setblock ~2 ~ ~ minecraft:beehive[honey_level=5]`, glass bottles in stock, hire: stock gains
a honey bottle, `/execute if block ~ ~ ~ minecraft:beehive[honey_level=0]` passes. `/summon minecraft:bat` under a roof
inside the claim, `/foundry debug mobs tick 24000`: guano lies below.

## 5. Water life and the Fisher

Counted once per cast: water mobs within 12 of the pond. The Fisher never attacks them.

| Condition [F] | Effect |
|---|---|
| 3+ fish (cod, salmon, pufferfish, tropical; `water_life` `school`) | bite chance x 1.25 |
| none at all | bite chance x 0.8 |
| squid or glow squid (`ink`) | 10% of catches are an ink sac or glow ink sac |
| dolphin (`helper`) | bite chance x 1.25 on top, luck +1 |

Rule `fisher_water_life` (off: the F57 behaviour). The Fisher hut page shows "Fish nearby: %s".
Fish, squid and dolphins have no animal data row, so they are never tamed, downed or butchered (0.4).

### Tests (section 5)

Unit `fishing` additions: each row and their product; off switch equals today's `catch_p`.
PC: a 7x7 pond, `/summon minecraft:squid ~3 ~ ~` three times, `/foundry debug mobs fish` (new: "ink, bite x0.8"), then
`/summon minecraft:cod ~3 ~ ~` three times: "school, ink, bite x1.25".

## 6. The restless dead (as the colony sim's shamblers)

### 6.1 Rising

At each nightfall, per colony, for every **human** `Corpse` that: is not buried; has `risen` false; is at least
`undead_rise_after_hours` old (24); and lies where the temperature is above 0 C: roll `undead_rise_percent` (25). At
most `undead_rise_cap` (4) rise per night. **Only human corpses rise**; animal corpses never do.

| Where it lies | Rises as |
|---|---|
| in or beside water | drowned |
| hot, dry biome | husk |
| otherwise | zombie |

- The corpse record and its block are removed; the mob spawns there with the name "Risen %s", tag `foundry.risen`,
  movement speed x 0.7 [F], persistent. It wears the corpse's armour and holds its weapon: the **real stacks are taken
  from the world store under `Corpse::gear_key`** (`gear` and `apparel` are only ids), with drop chance 1. The rest of
  the stored stacks and the garments stay under that key, which the mob keeps in `AnimalData.pack_key`, and drop with it.
- A risen one is never knocked out, tamed, made an animal corpse or converted (0.5).
- Killed: a new human `Corpse` (the same `name`, `origin`, `faction` and `person`) with `risen` true, which **cannot rise
  again** and still needs burial.
- `Corpse.person` (the dead colonist's id, set at death from this slice on) gives the bonds: colonists bonded to that
  person who see the risen get `saw_risen_friend` (-6, 6 days [F]). Older corpses have none.
- At dusk with candidates: "%s bodies lie unburied. Bury them before they rise."
- Graves, named graves, the Undertaker and a freezer room all prevent rising. Raider and prisoner corpses count.
- Mob rules apply to the kind it would rise as: `harmless` rises and only wanders; `event` spawn off means it does not
  rise.
- **Peaceful**: no corpses rise on Peaceful. `mob_despawn` keeps `foundry.risen` (so Peaceful never deletes a risen mob
  silently without a death), and when difficulty is Peaceful `e/risen.rs` turns any loaded `foundry.risen` back into its
  human `Corpse` (the same `name`, `origin`, `faction` and `person`, `risen` true, with worn, held and stored stacks
  returned under `gear_key`), so neither body nor gear is lost.

### 6.2 Zombie villagers and the cure

Data: `minecraft:zombie_villager` `tameable` false, `corpse` false, downable (0.4). The camp tags a downed one
`foundry.held` while a free hospital bed exists inside the claim, so it does not wake, and removes the tag otherwise.

Infection, the vanilla cure and **what a cured one becomes** are specified once, in `specs/VILLAGES.md` section 5 (rows
195, 196); its table in 5.3 wins. MOBS adds only the doctor:

- `JobKey::Cure { target }`, `Work::Doctor`, doctor level 3+ [F]: needs 1 golden apple and 1 medicine from stock and a
  free hospital bed. Carry (ANIMALS 5.4), lay down, treat; after 6000 ticks [F] the job calls VILLAGES'
  `cured(zombie_uuid)`. No villager is made.

| Cured by the doctor | Becomes (VILLAGES 5.3) |
|---|---|
| a recorded colonist | `Role::Cured` guest of **its own** camp (VILLAGES restores it and discards the zombie after spawn) |
| a wild one (no record) | `Role::Wanderer` guest: joins when a bed is free, else stays up to 3 days |

D2 reads `cured`'s answer: for a recorded colonist, **VILLAGES owns discarding the zombie** (only after the `Role::Cured`
guest has spawned, so a failed spawn retries without losing the colonist; VILLAGES 5.3), and D2 does not discard it. Only
when `cured` finds no record (a wild zombie villager) does D2 spawn the `Role::Wanderer` guest and discard the mob after
that spawn succeeds. VILLAGES V2 declares `Role::Cured`.

- Refusals: "No free hospital bed", "Waiting for a golden apple", "No doctor able to cure".

### Tests (section 6)

Unit `mobs::tests::undead`: candidate filter (buried, frozen, young, already risen, animal, peaceful); kind by place; cap;
gear stacks conserved across rise and kill; risen corpse never rises; `mob_despawn` keeps `foundry.risen` and switching to
Peaceful turns a risen mob back into its `risen` corpse with all gear stacks conserved; bonded colonists get the thought.
Unit `mobs::tests::cure`: job gates; the held tag follows the free bed; a recorded one is left to VILLAGES (D2 does not
discard it); a wild one becomes `Role::Wanderer` and is discarded only after spawn succeeds, joins or leaves.
PC (difficulty easy, `/effect give @s minecraft:resistance infinite 4 true`):
`/foundry config undead_rise_percent 100`, `/foundry config undead_rise_after_hours 0`, `/foundry corpse spawn Ada`,
`/time set midnight`: "Risen Ada" stands; kill it: `/foundry corpses` lists Ada, `risen`; next night nothing rises.
Peaceful check: let a second equipped corpse rise on Easy, then `/difficulty peaceful`: the risen mob is gone and
`/foundry corpses` lists it (`risen`) with its gear intact.
`/summon minecraft:zombie_villager ~2 ~ ~` (wild, no record), `/foundry animal down`, golden apple and herbal medicine in
stock, hospital bed: after the cure the zombie villager is gone and `/foundry guests` lists a **Wanderer** at the bed
(screenshot). A recorded one: VILLAGES 5 setup, then the same doctor steps: the same name returns as a Cured guest.

## 7. Sleepless phantoms

- New `Colonist.last_slept: u64` (`serde(default)`; 0 = now on load). Awake for `phantom_after_days` (3, vanilla's
  insomnia) days, at night, under open sky, no ward within 16: with 25% [F] per 1200 ticks, 1-2 phantoms spawn 20 blocks
  above, targeting the colonist, tag `foundry.nightmare`. They are discarded at dawn or once the colonist sleeps.
  At most 4 alive per colony [F].
- The colonist gets thought `sleepless` (-5 [F]) while over the limit.
- Players keep vanilla insomnia; only the cat ward (2) and the switch touch it (`player_spawn_phantoms`).
- Phantom `event` spawn off or `harmless`: none spawn.

### Tests (section 7)

Unit `mobs::tests::phantom`: day threshold; ward; sky; cap; clock reset on sleep; old save loads.
PC: `/foundry colonist awake <colonist> 4` (new debug command), `/time set midnight`, `/foundry debug mobs tick 6000`:
`execute if entity @e[type=phantom]` passes. Repeat with a tamed cat beside the colonist: it fails.

## 8. Undead raiders, Enderman, witch

### 8.1 Skeletons, strays, bogged

They come as **undead nights** (10.5). Single wild skeletons stay vanilla.

### 8.2 Enderman: the neutral thief

Shipped mob rule: `neutral` (9A: it targets only whoever attacked it; staring no longer provokes it). While unprovoked it
is `calm` (0.5): no guard attacks it.
- **Blocks**: vanilla pick-up stays, but inside a claim a taken block is recorded in the damage record (FEATURES 108) so
  repair puts it back (`entity_change_block`). Hut blocks, containers, graves, beds and doors are never taken
  (`entity_change_block_pre` cancels).
- **Stockpile**: at night a wild Enderman within the claim, with `enderman_theft_percent` (10) once per night, teleports
  beside a stockpile container, takes one stack of at most 8 items [F] (never tools, armour, or Foundry parts), keeps it
  in the pack store (`AnimalData.pack_key`, 0.5), and teleports 24+ blocks out. "An Enderman took %s x%s." Killing it drops the stack. It is
  persistent while it holds loot; after 3 days [F] the loot is gone with it.

### 8.3 Witch: the potion trader

Shipped mob rule: `neutral`. A witch of a raid or event (`finalize_spawn` with reason `Event`, `Patrol` or
`Reinforcement`) gets the tag `foundry.hostile` and behaves as vanilla (0.5).
- Right-click with an empty hand: the drawn trade window (8.4), emeralds **from the player's inventory**, seller "Witch":
  potions of healing, regeneration, night vision, fire resistance, water breathing; herbal medicine; glowstone, redstone,
  sugar, spider eyes. Stock is rolled from her uuid and the day, restocks every 3 days [F], purse 60-150 emeralds. She
  buys mushrooms, spider eyes, herbs. No colony is needed.
- **Provoked** (hurt by a player or colonist): hostile to that side for 1 day; trade refused: "The witch will not trade
  with you." Stored on the witch.
- A neutral witch is `calm`: no guard threat, inside a claim or out.

### 8.4 Sellers (slice T0, after VILLAGES V4)

Today the window is built on `camp.trade.caravan`: one per camp, the stockpile's emeralds, the colony as buyer. T0
introduces a seller:

```rust
pub struct Seller { pub kind: SellerKind /* Caravan(camp) | Witch(uuid) | Piglin(uuid) */, pub stock: Vec<Offer>,
    pub purse: u32, pub currency: String /* emerald, gold_ingot */, pub payer: Payer /* ColonyStock(camp) | Player(uuid) */ }
```

Mob sellers share the caravan's trade window; the caravan keeps its own settlement and colony inventory behaviour, V4's
settler rows and books included. Witch and Piglin sellers pay and are paid through the player's inventory; their stock and
purse are saved on the mob (attachment `foundry_settlements:seller`, seeded from the `foundry_settlements:sellers` data
map). The window closes when the mob dies or is over 8 blocks away; D4b and G4b add provocation and goodwill.

T0 rows: the witch **stocks** redstone and glowstone dust (emeralds, purse 60-150) and buys nothing yet; D4b adds her
mushrooms, spider eyes and herbs to `buys`. The piglin row has gold, a purse and no stock until G4b. Both currencies charge
140% and pay 60% of an item's value. Books and potions are refused, since an item id alone can't say which one.

### Tests (section 8)

Unit `mobs::tests::{enderman,witch,seller}`: protected blocks; theft caps and exclusions; loot conserved; stock by day;
provoked window; a gold-priced sale moves gold from and to the player; no money, no goods; the caravan's existing
`trade_tests` pass unchanged.
PC: `/foundry config enderman_theft_percent 100`, stockpile with 32 bread, `/summon minecraft:enderman ~6 ~ ~`, midnight,
tick: message, 24 bread left; kill it: 8 drop. `/summon minecraft:witch ~2 ~ ~` **beside an armed guard**, wait 60 s:
neither attacks. Use her: the window opens (screenshot GUI 2 and 3); buy a potion with emeralds from the inventory; hit
her: refusal line.

## 9. Golems and the Allay

### 9.1 Iron golem

- A player-built golem inside a claim the builder may manage becomes the colony's: tag `foundry.tamed`, owner
  `Colony`, restricted to the claim. Village golems (not player-created) are untouched. A built golem gets no
  `finalize_spawn`, so the builder is learnt from `entity_place`: a player placing a carved pumpkin is noted (uuid, pos,
  tick); a player-created golem joining within 3 blocks in that tick or the two after it is theirs.
- **Colony-built**: Town hall > Animals > *Golems*: *Order iron golem*, with a spot (the player's position). The builder
  delivers 4 iron blocks and 1 carved pumpkin and the golem is spawned there with `PlayerCreated:1b`. Research
  `golemcraft` (after the smithy) unlocks it. Max `golem_cap` (4).
- **Repair**: below 75% health, `JobKey::RepairGolem` (`Work::Smith`): 1 iron ingot = +25 health (vanilla).
- Allegiance: ANIMALS 9; it fights Hostile only, never allied animals.
- **Colonists and golems**: colonists summon none. The cancel is VILLAGES' (VILLAGES 2.4: join stopgap cancelling only
  non-player-created golems inside a claim with a colonist within 16 blocks until Sunrise #8301 lands; off with
  `villages.vanilla true`); G1 relies on it and adds no second one. Cats: section 2.

### 9.2 Snow golem

Same *Golems* page: 2 snow blocks + 1 carved pumpkin. A cheap turret: restricted to radius 0 around its post; colony
snow golems take no melting damage unless `snow_golem_melts`; their snowballs deal 1 damage and Slowness I for 2 s [F]
to Hostiles. Counts against `golem_cap`.

### 9.3 Allay

Data: `hauls` true, wildness 0.0, `corpse` false, `downable` false; vanilla gives it an item to adopt it, and ANIMALS'
sneak-use with an amethyst shard tames it for the colony (`hunger` 0). A colony Allay runs ANIMALS' Haul behaviour with no
training: one stack at a time, loose items in the claim to the stockpile.

### Tests (section 9)

Unit `mobs::tests::golems`: ownership from the pumpkin note; order materials; cap; repair threshold; snow damage rule; Allay hauls.
PC: order an iron golem with the materials in stock: it appears, Jade shows the colony; damage it
(`/damage @e[type=iron_golem,limit=1] 60`), the smith heals it. Snow golem in a desert: alive after 60 s; `/summon
minecraft:zombie` beside it: health below 20. `/summon minecraft:allay`, tame, `/give @s` then drop 8 bread: it ends in
the stockpile.

## 10. Mob events

One scheduler `core/mobs/events.rs`, per colony: next event after `mob_event_days` (8) +/- 50% days, none before day 6.
Weighted pick among enabled, possible kinds. `/foundry event <kind>` (the existing command) also takes `rampage`,
`insanity`, `migration`, `sniffer`, `undead`. A kind whose `event` spawn switch is off is never spawned. Size `n = clamp(raid_amount / 2, 3, 20)` with `raids::amount` and
`raids::level_of`; spawn point = the raid border search. No event during a raid.

| Kind (weight [F]) | What |
|---|---|
| `rampage` (3) (as the colony sim's manhunter pack) | `n` wolves, polar bears or hoglins (by biome) at the border, flagged `mad` (via P0's tag+flag writer) for 1 day, then calm and wild. The 10-tick driver (0.5, ANIMALS 4.2 / 9.3) sets targets with `set_target(..) \|\| set_brain_target(..)` (brain species such as hoglins need `set_brain_target`; passive kinds use ANIMALS' revenge driver). Colonists flee indoors (existing threat handling, 0.5) |
| `insanity` (2) | one wild animal within 96 goes mad (40%: every wild animal of its kind within 32): flagged `mad` (via P0's tag+flag writer) until downed, killed, or 1 day. The 10-tick driver (0.5, `set_target(..) \|\| set_brain_target(..)`, no `register_goals`) gives it its target; passive kinds use ANIMALS' revenge driver |
| `migration` (3) | 5-12 cows, sheep, llamas, rabbits or goats (by biome) cross the claim edge to edge and are discarded at the far side unless tamed or penned |
| `sniffer` (1) | section 3 |
| `undead` (2) | night only: `n` skeletons (strays when cold, bogged in swamps), walked to the town hall with `MobRef::move_to` every 100 ticks while they have no target (`restrict_to` only bounds wandering), discarded at dawn; no block breaking |

Each writes the chronicle and one message with a direction (`raid_run::direction`). Fire, kidnapping and goodwill are
never touched.

### Tests (section 10)

Unit `mobs::tests::events`: switches; spawn-off kinds skipped; size clamp; schedule and save round-trip; nothing during a
raid; migrants leave, tamed ones stay; undead dawn cleanup.
PC: for each kind `/foundry event <kind>`, screenshot, then `execute if entity @e[tag=foundry.event]` passes; `/time set
day`: undead gone. `/foundry config event_rampage false`, `/foundry event rampage`: refused.

## 11. Piglins, Illagers and old dangers

### 11.0 What each new faction can do (G4 adds both ids)

`FactionKind` drives exhaustive matches (key, title, type, leader, colour, banner, culture, tier, starting goodwill,
names, relations) and saved rows, so **G4 adds `Piglins` (id 9) and `Illagers` (id 10) together**, with every arm, a
length-driven `ALL`, old saves filling the new rows, and this table that every picker asks:

| | overworld site | caravan | call | raid culture | currency | type, start goodwill |
|---|---|---|---|---|---|---|
| the nine today | as now | as now | as now | as now | emerald | as now |
| Piglins | none | none | none | none | gold_ingot | Outlanders, -20 [F] |
| Illagers | found outposts only (11.2), never generated | none | none | Illager | none | Enemy, -100 |

So a Piglin goodwill of "Hostile" never books a raid.

### 11.1 Piglins: the Nether gold faction

- **Whose goodwill counts** for a player: the colony they own; else the best goodwill among the colonies they are a
  member of; a player with no colony gets plain vanilla piglins (no gift, no trade).
- Goodwill >= 0: Piglins and brutes ignore that player without gold armour (`living_change_target`). Hostile (<= -75):
  they attack even with gold. Between: vanilla.
- Gifts: right-click an adult piglin holding gold ingots while sneaking: +1 per 4 ingots [F]. Vanilla bartering is
  unchanged.
- Trade: empty-hand right-click at goodwill >= 0 opens the trade window (8.4), priced in gold from the player's inventory:
  quartz, blackstone, nether wart, magma cream, ancient debris (ally only), a saddled strider.
- Killing a piglin -5, a brute -10 [F].

### 11.2 Illagers in the raid system (G5, after FACTIONS-EVO FR1)

- `Culture::Illager` joins RAIDS: pillager (ranged), vindicator (melee), evoker (boss, with its vanilla vexes), ravager
  (horde beast). Vanilla entities and gear; stats from RAIDS' scaling applied as attributes. Vexes are discarded at raid
  end. G5 owns every place a culture touches: `core/raids.rs` (`Culture::ALL`, `culture_of_faction` 10), `raid_run.rs`
  (sounds, warnings), `core/raiders.rs` and `engine/raiders.rs` (the vanilla kinds get `RAIDERS` rows),
  `engine/raid_world.rs` (the spawn and the `foundry_raid` tag), the culture tests.
- **The pick.** `raids::pick_faction` is a stub today; FR1 fills it. G5 adds Illagers to it only while a known outpost
  stands or the colony is scouted or ominous; otherwise the Illager culture is never rolled.
- **Patrols are scouts**: a patrol within 128 of a claim marks it "scouted" if any member lives 6000 ticks [F] inside that
  range: the next raid comes 2 nights sooner and may be Illager. Killing the whole patrol first: no effect. "Illager
  scouts have seen %s."
- **Outposts are faction bases**: `find_nearest_structure` registers pillager outposts as sites of the Illager faction
  (FACTIONS-EVO). While a known outpost within 600 blocks stands, Illager raids are possible. Killing its captain and all
  pillagers within 32 destroys it: `ENEMY_CAMP_DESTROYED`, evolution destroy weight, no Illager raid for 20 days [F].
- Bad Omen: a player with it entering their claim schedules an Illager raid for the next night.
- Shown on the Frontier map as the faction site (FEATURES 112).
- Rule `illager_raids` off: no Illager culture, scouting or outpost sites; vanilla patrols stay.

### 11.3 Old dangers (as the colony sim's ancient dangers)

Ocean monuments, trial chambers and **ancient cities** within 256 of a claim, found by `find_nearest_structure` once a
day: record `Camp.dangers`, one message, a Frontier marker, and an automatic restricted zone for colonists (never for
players). **Cleared**: all three elder guardians dead, a trial vault opened by a member, or a warden killed by a member
inside the city. Chronicle, thought `old_danger_cleared` (+4, 10 days [F]), zone removed. Rule `old_dangers`.

### Tests (section 11)

Unit `mobs::tests::{piglins,illagers,dangers}`: old faction saves load; the capability table (no Piglin raid, caravan or
call); whose goodwill, with two colonies and none; goodwill tiers vs target; gift math; scout timer; outpost destroyed
once; Illager never picked without an outpost, scouting or omen; culture horde composition; cleared once.
PC: `/foundry goodwill piglins 20`, in the Nether `/summon minecraft:piglin ~2 ~ ~`: not attacked without gold, window
opens. `/foundry debug raider illager`: a pillager with raid stats. `/place structure minecraft:pillager_outpost` within
200 blocks of the colony, `/foundry debug mobs danger` (also records outposts): `/foundry mobs` lists it;
`/foundry debug mobs raid illager`, `/foundry debug raid now 20`: pillagers and an evoker approach.
`/foundry debug mobs patrol`: scouted line after 5 min. `/place structure minecraft:trial_chambers`,
`/foundry debug mobs danger`: marker and message.

## 12. Bosses

Ender dragon, wither and warden **die as vanilla**: behaviour, death, drops and XP. They are on the hard list of 0.5, so
ANIMALS never cancels their death, never knocks them out and never makes them a butcherable corpse. #262 (every mob
stays as a corpse) does not cover them, nor a kind tagged `c:bosses`: they die as vanilla, with their drops. What is left
is a record and a monument:

- On death, if the killer is a member or the death is within 128 of a claim: chronicle `What::Boss`, message "%s slew the
  %s.", thought `great_beast_slain` (+8, 10 days [F]) for the colony, and place `foundry_settlements:boss_remains`
  (blockstate `boss`) on the nearest free floor: model = vanilla dragon head / wither skeleton skull / a sculk-textured
  mound for the warden. It does not rot, counts +20 beauty [F], cannot be butchered, and breaking it drops nothing.
- **Dragon remains go to the town hall** of the killer's colony. A killer with no colony: the chronicle and message only.
- No free floor: the record only.
- Rule `boss_remains` (off: no block; the record stays).

### Tests (section 12)

Unit `mobs::tests::boss`: who counts; placement choice; dragon at the town hall; no colony; thought once.
PC: `/summon minecraft:wither ~6 ~ ~ {NoAI:1b}`, `/damage` it dead: nether star drops as vanilla, no entity tagged
`foundry.corpse`, remains block present (screenshot), the town hall chronicle lists it. Warden the same. The dragon:
in the End as a colony member, the same checks, remains at the town hall.

## 13. Config, commands, UI, Jade, lang

**Rules** (`/foundry config <key> [value]`, op 2, live):

| Key | Default |
|---|---|
| `pack_animals`, `caravan_animals`, `predators`, `fox_theft`, `overworld_hoglins`, `bat_guano`, `fisher_water_life` | true |
| `undead_rise` | true |
| `undead_rise_percent` (0..100) | 25 |
| `undead_rise_after_hours` (0..240) | 24 |
| `undead_rise_cap` (0..32) | 4 |
| `sleepless_phantoms` | true |
| `phantom_after_days` (1..30) | 3 |
| `enderman_theft_percent` (0..100) | 10 |
| `witch_trader` | true |
| `golem_cap` (0..32) | 4 |
| `snow_golem_melts` | false |
| `mob_events`, `event_rampage`, `event_insanity`, `event_migration`, `event_sniffer`, `event_undead` | true |
| `mob_event_days` (1..60) | 8 |
| `piglin_faction`, `illager_raids`, `old_dangers`, `boss_remains` | true |

**Commands** (op 2; at most one optional argument each): `/foundry event <kind>` (`rampage`, `insanity`, `migration`,
`sniffer`, `undead`), `/foundry mobs` (status: next event, rising candidates, known sites),
`/foundry colonist awake <colonist> <days>`, `/foundry debug mobs <tick|patrol|danger|fish|raid> [value]`
(`raid illager` forces the next raid's culture).
PC runs use the scripted harness `the PC test script` (own profile, offscreen), one mode per slice,
starting with `/gamerule advance_time false`, `/time set day` and a healed, resistant player.

**UI** (drawn windows only): animal window *Pack* page; Town hall > Animals > *Golems*; beekeeper hut *Harvest* setting;
witch and Piglin sellers in the trade window.

**Jade**: "Pack: %s/%s", "Carries more" / "Quick learner" (wolf), "Risen", "Passing through", "Colony golem", "Carrying
stolen goods", "Trades (right-click)", "Visiting with traders".

**Lang** (en_us and de_de, every `line!` with its English fallback; mob names are always vanilla's own):

| Key tail | en_us | de_de |
|---|---|---|
| wolf traits | Carries more / Quick learner | Trägt mehr / Lernt schnell |
| jade | Pack: %s/%s / Risen / Passing through / Colony golem / Carrying stolen goods / Trades (right-click) / Visiting with traders | Gepäck: %s/%s / Wiedergänger / Auf der Durchreise / Koloniegolem / Trägt Diebesgut / Handelt (Rechtsklick) / Mit Händlern zu Besuch |
| risen | Risen %s | Wiedergänger: %s |
| unburied | %s bodies lie unburied. Bury them before they rise. | %s Leichen sind unbestattet. Begrabt sie, bevor sie sich erheben. |
| parrot | Your parrot is restless. Something is coming. | Dein Papagei ist unruhig. Etwas kommt. |
| predator | A %s is hunting your animals! | Ein %s jagt eure Tiere! |
| theft | An Enderman took %s x%s. | Ein Enderman hat %s x%s mitgenommen. |
| witch refusal | The witch will not trade with you. | Die Hexe handelt nicht mit dir. |
| cure refusals | No free hospital bed / Waiting for a golden apple / No doctor able to cure | Kein freies Krankenbett / Wartet auf einen goldenen Apfel / Kein Arzt kann heilen |
| work | No beehive / Fish nearby: %s | Kein Bienenstock / Fische in der Nähe: %s |
| rampage | A rampaging pack of %s approaches from the %s! | Ein rasendes Rudel %s nähert sich aus %s! |
| insanity | A %s has gone mad! | Ein %s ist rasend geworden! |
| migration | A herd of %s is passing by. | Eine %s-Herde zieht vorbei. |
| sniffer | A sniffer is passing by, from the %s. | Ein Schnüffler zieht vorbei, aus %s. |
| undead night | The dead walk tonight. | Heute Nacht gehen die Toten um. |
| factions, culture | Piglins / Illagers / Illager (culture) / Chief (piglin leader) / Arch-illager | Piglins / Illager / Illager / Häuptling / Erz-Illager |
| scouts | Illager scouts have seen %s. | Illager-Späher haben %s entdeckt. |
| old danger | Something old and dangerous lies %s. Leave it sealed until you are ready. | Etwas Altes und Gefährliches liegt %s. Lasst es ruhen, bis ihr bereit seid. |
| boss | %s slew the %s. | %s hat %s bezwungen. |
| item, block | Guano / Remains of a great beast | Guano / Überreste einer großen Bestie |
| thoughts | Cat about / Parrot company / Saw a risen friend / Sleepless / Old danger cleared / Great beast slain | Katze in der Nähe / Papagei als Gesellschaft / Wandelnden Freund gesehen / Schlaflos / Alte Gefahr gebannt / Große Bestie erlegt |
| buttons, pages | Pack, Load held stack, Unload, Golems, Order iron golem, Order snow golem, Harvest, Comb, Honey, Both | Gepäck, Gehaltenen Stapel aufladen, Abladen, Golems, Eisengolem bauen, Schneegolem bauen, Ernte, Waben, Honig, Beides |

`guide.*` keys belong to MG1 (16). Tests: `lang_tests` parity; `rules_tests` per key; command registration parses.

## 14. Sunrise API gaps

**None confirmed**; nothing to route, so no PR search was needed. Checked in `surface.json` (SDK `846e8b1944`):

| Need | Hook or method |
|---|---|
| spawn control, tags, patrols | `finalize_spawn`, `mob_spawn_placement_check`, `potential_spawns`, biome modifiers, `modify_custom_spawners` |
| overworld hoglins, risen on peaceful | `entity_join_level`, `merge_nbt`, `mob_despawn`, `baby_entity_spawn` |
| golem builder, risen conversion | `entity_place`, `living_conversion_pre` |
| phantoms | `player_spawn_phantoms`, `LevelRef::spawn_mob`, `can_see_sky` |
| cure | `EntityRef::discard`; vanilla cure: `finalize_spawn`, `entity_join_level` (VILLAGES 5) |
| Enderman, ravager griefing | `entity_mob_griefing`, `entity_change_block_pre`, `entity_change_block`, `ender_entity_teleport` |
| targets (Piglins, mad animals) | `living_change_target`, 10-tick driver calling `MobRef::set_target` / `set_brain_target` (as `src/engine/world.rs`; `register_goals` is per entity type and cannot cover datapack mobs, and `MobRef::add_target_goal` takes the closed `GoalSpec`) |
| golems, snowballs | `LevelRef::spawn_mob`, `living_incoming_damage` |
| structures | `LevelRef::find_nearest_structure` |
| honey | `LevelRef::set_block_property` |
| event entities | `LevelRef::visit_entities_in`, `EntityRef::discard`, `MobRef::move_to`, `restrict_to` |

Prove on the PC before building on them (if one fails, search sibling hooks and open PRs, then file):
(a) `living_incoming_damage` fires for a 0-damage snowball and a changed amount applies; (b) `living_change_target` can
clear a piglin brute's brain target for good;
(c) `living_death` (or, failing that, `living_damage_post`) tells of the ender dragon's death (X1); (d) `entity_change_block_pre`
cancels an Enderman pick-up; (e) vanilla bee anger does not follow a property write; (f) a biome-modifier hoglin spawns in
an overworld forest and stays unzombified; (g) `living_conversion_pre` holds a risen zombie under water.

## 15. FEATURES rows

| # | Area | Feature | Status | Evidence |
|---|------|---------|--------|----------|
| 150 | Animals | Pack animals (horse, donkey, mule, llama, camel, strider): Pack page, hauling with them, traders arrive with them | Todo | MOBS P1 |
| 151 | Animals | Pets: two wolf traits, cat and parrot mood, cats ward phantoms, parrots warn of raids, colonies attract stray cats | Todo | MOBS P2 |
| 152 | Animals | Wild wolves and bears hunt when hungry; foxes steal stockpile food | Todo | MOBS P3 |
| 153 | Animals | Wild beasts: panda and bear revenge, overworld hoglins, tameable ravager | Todo | MOBS P4 |
| 154 | Animals | Apiary work for the beekeeper; armadillo brushing; bat guano | Todo | MOBS P5 |
| 155 | Work | Water life changes the Fisher's catch | Todo | MOBS P6 |
| 156 | Death | Unburied human corpses rise at night as zombie, husk or drowned | Todo | MOBS D1 |
| 157 | Health | Doctor job cures downed zombie villagers (who they become: rows 195, 196) | Todo | MOBS D2 |
| 158 | Threats | Sleepless colonists draw phantoms | Todo | MOBS D3 |
| 159 | Threats | Enderman thief; neutral witch trader | Todo | MOBS D4 |
| 160 | Colony | Iron golem defender (built, ordered, repaired), snow golem turret, Allay hauler | Todo | MOBS G1 |
| 161 | Events | Rampaging packs, animal insanity, herd migration, passing sniffer, undead nights; each switchable | Todo | MOBS G2, G3 |
| 162 | Factions | Piglin gold faction and trade (witch and Piglin sellers) | Todo | MOBS T0, G4 |
| 163 | Raids | Illager culture, patrol scouts, outposts as faction bases | Todo | MOBS G5 |
| 164 | World | Ocean monuments, trial chambers and ancient cities as old dangers | Todo | MOBS G6 |
| 165 | Colony | Dragon, wither and warden leave remains and a colony event | Todo | MOBS X1 |
| 166 | UI | Config switches, Jade lines and en/de text for all of MOBS | Todo | MOBS P0, MJ1 |
| 167 | UI | `/foundry guide` pages for all of MOBS, en and de | Todo | MOBS MG1 |

## 16. Slices and waves

**P0 first** and, like ANIMALS S0, it takes every shared edit with stubs that call per-slice files. P0 needs only
ANIMALS S0. Paths: `c/` = `core/mobs/`, `e/` = `engine/mobs/`; each slice owns its tests `core/mobs/tests/<name>.rs`.

| Shared file | P0 puts in it |
|---|---|
| `core/animals/mod.rs`, `engine/animals/table.rs`, `core/mod.rs`, `engine/world.rs` | the extensions of 0.5: `Flags`, the single P0 tag+flag writer (`foundry.mad`, `hive`, `hive_locked`, `held`, `risen`, `visitor`, `neutral`, `hostile`, `loot`), `Creature` fields (`calm`, `mad`, `carrying_loot`) filled in `engine/world.rs`, updated `Creature::is_threat()`; `c/traits.rs` and its tests are P0's |
| data map, tag, `water_life` map, mob rules | every row of 0.4 (INFESTATION's three insect rows too) |
| `core/jobs.rs` | `PackHaul { animal }`, `HiveHarvest { pos }` (`Harvest { pos }` is already the farm job), `Cure { target }`, `RepairGolem { golem }`, `BuildGolem { order }`, their `Action` and `Detail` variants |
| `core/camp.rs` | save fields (golem orders, event clock, `dangers`, `Colonist.last_slept`); planning, stage, `permitted`, tool and job lines calling `c/*`; the danger zone filter |
| `core/work.rs` | one fertiliser line (guano) |
| `core/corpses.rs` | `Corpse.risen: bool`, `Corpse.person: Option<u32>` (both `serde(default)`) |
| `core/thoughts.rs`, `core/chronicle.rs` | every MOBS thought; `What::Boss` |
| `core/events.rs` | `/foundry event` kind dispatch (`Role::Cured` is VILLAGES V2's) |
| `core/research_tree.rs` | `golemcraft` |
| `core/screens.rs`, `engine/screens.rs` | Golems and Harvest page branches |
| `engine/commands.rs` | branches calling `e/commands.rs` stubs |
| `core/rules.rs`, lang (all keys but `guide.*`) | section 13 |
| `engine/mod.rs`, `engine/state.rs`, `core/mod.rs`, `lib.rs` | modules, deferred notes, hook entry points calling `e/*` |
| guano item, `boss_remains` block | registration, models and placeholder art, recipes |

**Shared files edited after P0, only by these, merged in this order** (each rebases on the one before):

| File | Order |
|---|---|
| `core/traders.rs`, `core/ui/trade.rs` | VILLAGES V4, T0, then P1 (`traders.rs` caravan lines), then INFESTATION I6 (value) |
| `core/animals/ui_animal.rs` | ANIMALS U2, then P1 (Pack page) |
| `engine/animals/corpse.rs` | ANIMALS A2, then P1 (pack drop) |
| `core/factions.rs`, `core/diplomacy.rs` | G4 only (adds both faction ids) |
| `core/raids.rs`, `core/raid_run.rs`, `core/raiders.rs`, `engine/raiders.rs`, `engine/raid_world.rs`, culture tests | FACTIONS-EVO FR1 and VILLAGES V7 (`raid_run.rs`), then G5 |
| `core/fishing.rs` | P6 only |
| `engine/jade.rs`, `core/jade_view.rs` | ANIMALS J1, then MJ1, then INFESTATION I7 |
| `engine/guide_pages.rs`, `guide.*` lang | ANIMALS G2 and VILLAGES V7, then MG1, then INFESTATION IG1 |

A slice that finds another shared edit adds it as its own small commit and reports it. VILLAGES V2, V4 and V5 also edit
`core/camp.rs`, `core/events.rs`, `engine/mod.rs` and `lib.rs`: whichever of them and P0 merges second rebases.

| Slice | Owns | Needs | Hours |
|---|---|---|---|
| P0 seam, traits | the first table above | ANIMALS S0 | 20 |
| T0 seller abstraction (8.4) | `core/ui/trade.rs`, `core/traders.rs`, `e/seller.rs`, `c/seller.rs` | P0; VILLAGES V4 | 8 |
| P1 pack, caravans | `c/pack.rs`, `c/ui_pack.rs`, `e/pack.rs` | P0, T0; ANIMALS T1, H1, A2, U2 | 9 |
| P2 pets | `c/pets.rs`, `e/pets.rs` | P0; ANIMALS T1, B1, H5 | 6 |
| P3 predators, fox | `c/predator.rs`, `e/predator.rs` | P0; ANIMALS N1, R1 | 7 |
| P4 beasts, overworld hoglins | `c/beasts.rs`, `e/beasts.rs`, biome modifier data, loot table | P0; ANIMALS M1, R2 | 8 |
| P5 apiary, brush, guano | `c/apiary.rs`, `c/guano.rs`, `e/apiary.rs` | P0; ANIMALS H2 | 8 |
| P6 water life | `core/fishing.rs`, `c/water.rs`, `e/water.rs` | P0 | 4 |
| D1 rising dead | `c/risen.rs`, `e/risen.rs` | P0 | 8 |
| D2 doctor cure | `c/cure.rs`, `e/cure.rs` | P0; ANIMALS A1, A3; VILLAGES V2, V5 (`cured`) | 7 |
| D3 phantoms | `c/phantom.rs`, `e/phantom.rs` | P0 | 5 |
| D4 Enderman, witch | `c/{enderman,witch}.rs`, `e/{enderman,witch}.rs` | P0, T0, P1 (pack store); ANIMALS M1 | 8 |
| G1 golems, Allay | `c/golems.rs`, `c/ui_golems.rs`, `e/golems.rs` | P0; ANIMALS R2, H6; VILLAGES V1 | 10 |
| G2 scheduler, rampage, insanity (10-tick `set_target`/`set_brain_target` driver) | `c/events.rs`, `e/events.rs` | P0; ANIMALS T1, R2 | 8 |
| G3 migration, sniffer, undead night | `c/{herds,undead_night}.rs`, `e/{herds,undead_night}.rs` | G2, P4 | 7 |
| G4 Piglins, faction capabilities | `c/piglins.rs`, `e/piglins.rs`, `core/factions.rs`, `core/diplomacy.rs` | P0, T0; ANIMALS R1 | 10 |
| G5 Illagers | `c/illagers.rs`, `e/illagers.rs`, the raid files above | G4; FACTIONS-EVO FR1 | 14 |
| G6 old dangers | `c/dangers.rs`, `e/dangers.rs` | P0 | 5 |
| X1 bosses | `c/boss.rs`, `e/boss.rs` | P0 | 6 |
| MJ1 Jade | `engine/jade.rs`, `core/jade_view.rs` | the slices it shows; ANIMALS J1 | 4 |
| MG1 guide pages, en_us and de_de | `engine/guide_pages.rs`, `guide.*` lang | all | 4 |
| ART1 guano icon, three remains models | `tools/make_mob_art.py`, assets | P0 | 6 |

**Guide pages** (`/foundry guide`, at most five short lines each): `pack_animals`, `pets`, `wild_animals`, `farm_extras`
(apiary, brush, guano, Fisher), `the_dead`, `night_visitors` (phantoms, Enderman, witch), `golems`, `mob_events`,
`nether_trade`, `illagers`, `great_beasts` (bosses, old dangers).

Waves follow ANIMALS' waves 1-4 (its section 13). D1, D3, P6 and G6 need only the seam and may be pulled forward.

| Wave | Slices | Worker-hours | with +25% review | PC-hours |
|---|---|---|---|---|
| 5 farm and pets | P0, T0, then P1-P6 | 70 | 88 | 9 |
| 6 infestation | `specs/INFESTATION.md` | (there) | | |
| 7 undead and night | D1-D4 | 28 | 35 | 7 |
| 8 golems, factions, events | G1, G2, G4, G6, then G3, G5 | 54 | 68 | 11 |
| 9 bosses, Jade, guide, art, integration | X1, MJ1, MG1, ART1 | 20 | 25 | 3 |
| **MOBS total** | | **172** | **about 215** | **about 30** |

With INFESTATION (about 80 h, 10 PC-h): **about 295 worker-hours and 40 PC-hours**.

## 17. Owner decisions (2026-12-07; no open decisions)

1. Players see vanilla names only.
2. A mob's event-spawn switch also stops Foundry events from spawning it.
3. Only human corpses rise.
4. Dragon remains go to the killer's town hall.
5. Spider wildness is 0.4 and cave spider 0.3, from the wiki (INFESTATION 4).
6. The creeper's fuel is **Volatile Oil** (`foundry_settlements:volatile_oil`, ANIMALS).

## 18. Review response

Answers to the spec review (`d1b06d70`) for this spec; INFESTATION answers its own in its section 13.

| # | Level | Answer |
|---|---|---|
| 1 | blocker | Fixed. `tameable`, `corpse`, `downable` fields and the `traits` resolver with a hard boss list and per-entity tags (0.3-0.5); fish, bats and bosses have no row; unit and PC cases (section 0, 12) |
| 2 | blocker | Fixed. No the colony sim name for players: role names, `roles` lang, breed names, `manhunter`, "ancient danger" and the boar rule key are gone (0.1, 1-3, 10, 11, 13); the open decision is answered |
| 3 | major | Fixed. Each ANIMALS type and rule extended, with its file (0.5); pack stacks in the world store; caravan animals by tag, no `Owner`; `foundry.held` pauses waking; per-entity behaviour tags; a Foundry raid ravager cannot be taken (3) |
| 4 | major | Fixed. Capability table; G4 adds both ids; whose goodwill; G5 owns the pick and engine raid files, after FR1; the PC test forces the culture (11) |
| 5 | major | Fixed. Seller abstraction, slice T0 after VILLAGES V4 (8.4); D4 and G4 use it; in the estimate |
| 6 | major | Fixed. `calm` in `is_threat()` (0.5); the hoglin table: NBT on join, persistence, local cap, difficulty, young, switch veto (3) |
| 7 | major | Fixed. Shared-file table, after-seam owners and merge order, engine and test files per slice (16) |
| 8 | major | Fixed. MG1, row 167 |
| 9 | major | Fixed (revised in round 2, A). 10-tick `set_target` / `set_brain_target` driver + `living_change_target` filter, no `register_goals` (0.5, 10, 14, G2) |
| 11 | minor | Fixed. `HiveHarvest`; `Corpse.risen` flag instead of a recursive `Origin` |
| 12 | minor | Fixed. Stacks from `gear_key`; `Corpse.person`; the stage condition is dropped (6.1) |
| 13 | minor | Fixed. VILLAGES 5.3's table: recorded is `Role::Cured`, wild is `Role::Wanderer`, and the PC test expects that (6.2) |
| 14 | minor | Fixed. `/foundry colonist awake <colonist> <days>` |
| 15 | minor | Fixed. Parrot test is `camp.raids.next` at dusk (2); `foundry_raid` in `engine/raid_world.rs`; ANIMALS section 13 |
| 16 | minor | Fixed. Lang rows added (13) |
| 17 | minor | Fixed. Ancient cities; undead nights use `move_to`; golem builder from the pumpkin placement |
| 19 | minor | Fixed here: outpost step, PC cases for bosses, zombie villager, risen and the neutral witch beside a guard |
| 20 | minor | Fixed. 9.1 cites VILLAGES 2.4 (including the Sunrise #8301 join stopgap) and has no cancel of its own |
| R2-A | major | Fixed. Dropped `register_goals` / `AllyTarget`; 10-tick `set_target` / `set_brain_target` driver in 0.5, 10, 14 and G2 |
| R2-B | major | Fixed. `Creature::is_threat()` covers `mad` (including mad overworld hoglins) and `carrying_loot` (thieving fox), filled in `engine/world.rs`; P0 adds the single tag+flag writer for all MOBS/INFESTATION tags, with unit tests (0.5, 2, 16) |
| R2-C1 | major | Fixed. D2 discards only a wild zombie villager (after spawn succeeds); for a recorded colonist VILLAGES 5.3 discards after spawning the `Role::Cured` guest (6.2) |
| R2-C2 | minor | Fixed. No rising on Peaceful; `mob_despawn` keeps `foundry.risen` and Peaceful turns a loaded risen mob back into its `risen` human corpse with all gear conserved; unit and PC cases added (6.1, 14) |
| estimate | | MOBS 172 slice hours, about 215 with review; with INFESTATION about 295 worker-hours and 40 PC-hours |
