# ANIMALS: knock-outs, corpses, taming, handling, hunger, allegiance, mob rules

Spec only. Written 2026-12-07 against Foundry `a63889cc` (local main), branches `foundry/jade-plugin` (`7381ce13`) and
`foundry/carryon` (`58743f0d`), SDK `846e8b1944` (`.sunrise/sdk/surface.json`) and Sunrise `origin/main`.
Numbers marked **[CS]** come from the colony-sim wiki (Animals, Taming, Tame_Animal_Chance, Train_Animal_Chance, Wildness,
Bond, Pen, Animal_bed). Numbers marked **[F]** are Foundry's own: the wiki does not give them. All **[F]** numbers are
rules or data, never constants buried in engine code. Time conversion is B-1's: Foundry ticks = the colony sim ticks x 0.4;
The colony sim's "days" stay days.

**Scope: the systems.** Per-species behaviour (farm, pets, wild, undead, golems, factions, events, bosses) is
`specs/MOBS.md`; infestations are `specs/INFESTATION.md`. This spec ships data only for the basic farm animals, the
creeper (9B) and the two downed-only hostile kinds. Amended 2026-12-07 with the owner's decisions (section 14) against
Sunrise `origin/main` `846e8b1944`; sections 5A and 9A-9C add the creeper, Volatile Oil and the colony sim hunger numbers
(wiki: Saturation, Malnutrition, Grass, Cow, Sheep, Pig, Chicken, Horse). 

The colony sim skill 0..20 maps to Foundry's 1..10 (`people::MAX_LEVEL`) as `s = 2 x level`.

## Naming (owner rule)

**No name borrowed from the reference game appears anywhere a player sees it**: lang, item and damage-type ids,
tooltips, Jade, commands, guide pages, public docs and the mod page. We copy behaviour, not names or art. A creeper is
called "Creeper"; the fuel it gives is **Volatile Oil** (`foundry_settlements:volatile_oil`). This also binds
`specs/MOBS.md` and `specs/INFESTATION.md` rows built on this spec.

**Cheap rename.** "Volatile Oil" is the working name (the owner may change it). The item id is **one constant**
(`VOLATILE_OIL` in `core/animals/volatile_oil.rs`; code, rules and tests use it) and the display name is **only in the
lang files**: no other string spells it.

## 0. Target design (read first)

### 0.1 What already exists and is reused

| Have | Where | Used here for |
|---|---|---|
| `Work::Ranch` column; huts `cowboy`, `chickenherder`, `swineherder`, `shepherd`, `rabbithutch`, `beekeeper`, `stable` with MineColonies blueprints | `core/mod.rs:145-169`, `core/building.rs:26-32` | the Animal Handler (section 5) |
| Pasture zones, `rt.animals`, `plan_ranching` (`Breed`, `Shear`), `breed_food` | `core/work.rs:130-140,510-535` | pens, feeding, gathering |
| `Work::Hunt`, `JobKey::Hunt`, `chores::GAME` | `core/chores.rs:9` | hunting link |
| Corpse rot stages and curve (`Corpse::advance`, `perish::rate`, `FRESH_DAYS` 2.5, `ROTTING_DAYS` 2.5, `DESSICATED_DAYS` 10) | `core/corpses.rs` | animal corpse rot |
| Butcher table design (`butcher_table`, `JobKey::Butcher`, efficiency 0.75 + 0.025/level) | `specs/B-corpses-2.md` section 2 (not built) | built here, section 3 |
| Downed pose and low box (`prone::lie`, `entity_size`), `downed::clamp_hit` | `engine/prone.rs`, `core/downed.rs` | pattern for animals |
| Thoughts (`ThoughtDef`) | `core/thoughts.rs` | bonding |
| Factions (`diplomacy::relation`, `Roster::relation`, `FactionBook`) | `core/diplomacy.rs:146,278`, `core/factions.rs` | allegiance |
| `Rules`, `/foundry config` | `core/rules.rs` | all switches |
| `state::try_with_state`, `state::defer`, `state::held` | `engine/state.rs` | hook safety |

### 0.2 One rule for where animal data lives

An animal is the vanilla (or modded) entity. It is never replaced by a block, item or copy.

| Data | Stored on | Why |
|---|---|---|
| Flags `foundry.tamed`, `foundry.downed`, `foundry.corpse` | the entity's **scoreboard tags** | the saved truth: survives reload and Carry On |
| `AnimalData` (owner, order, master, training, decay clock, bond, product clocks, downed-until, rot, tame cooldown, hunger) | **entity attachment** `foundry_settlements:animal` (persistent) | works for wild and player-owned animals with no colony |
| AI stopped | `MobRef::set_ai_paused` (the engine saves it) | physics keeps running: it falls and can be pushed |
| Colony index `HerdAnimal` (uuid, kind, name, last pos, marks, pen, a cached copy of `AnimalData`) | `Camp.herd: Vec<HerdAnimal>` (`serde(default)`) | the UI lists unloaded animals; handlers plan from it. The entity wins whenever it is loaded |

```rust
// core/animals/mod.rs (pure)
pub enum Owner { Colony(u32 /* camp id */), Player(u128) }
pub struct AnimalData { pub owner: Option<Owner>, pub down_until: u64, pub corpse: Option<CorpseState>, pub next_tame: u64,
    pub food: f32, pub malnutrition: f32, pub fed_at: u64 /* 5A */,
    pub order: Order /* Follow | Stay | Free */, pub master: Option<MasterRef /* Colonist(id) | Player(uuid) */>,
    pub bonded: Option<MasterRef>, pub training: [u8; 4], pub decay_at: u64, pub next_product: Vec<u64> }
pub struct CorpseState { pub died: u64, pub rot: f32, pub last: u64, pub burnt: bool }
pub struct HerdAnimal { pub uuid: u128, pub kind: String, pub name: String, pub pos: Pos,
    pub marks: Marks /* tame, slaughter, release */, pub pen: Option<u32 /* zone id */>, pub data: AnimalData /* cache */ }
```

`Camp.herd` is not `rt.animals` (that stays the per-scan list of creatures in pasture zones). Name collisions to avoid:
the new module is `core/animals/`.

The pose is not saved by the engine: `entity_join_level` re-applies it for entities tagged `foundry.downed` or
`foundry.corpse`.

**Live flag table** (`engine/animals/table.rs`, S0). Damage hooks get a `HitHost`, which cannot read tags, and the camp
scan needs the same answers. So one table keyed by entity id holds `Flags { tamed, downed, corpse, baby, owner:
Option<Owner> }`. It is filled from `entity_join_level` (tags and attachment), emptied by `entity_leave_level` and at
server stop, written by the one function that changes a state (it writes tag and row together), and re-read from the
tags every 20 ticks for flagged entities (a hand `/tag` is picked up). Its lock is a short `RwLock` of its own, never
held across a host call. Hit hooks, `World::creatures`, allegiance and the Carry On listener read it.

### 0.3 What the camp sees

A downed animal or a corpse is alive to the engine, so `core::Creature` gains `tamed`, `downed`, `corpse`, `baby` and
`owner`, filled from the table, and `Camp::watch` (`core/camp.rs`) filters. S0 owns this code and its tests.

| List | Takes |
|---|---|
| `rt.threats`, and the refugee count in `core/events.rs` (one `Creature::is_threat()`) | hostile, not downed, not corpse, not tamed (R1 adds back a tamed mob whose owner is Hostile to the camp) |
| `rt.animals` (pastures) | not downed, not corpse; wild or tamed |
| `rt.wild` (hunting) | `chores::GAME`, not downed, not corpse, not tamed |
| `plan_ranching` `Breed`, `Shear` | from `rt.animals`, not babies |
| new `rt.downed`, `rt.corpses` | the rest of the same scan, for rescue and butcher jobs |

`World::creatures` today keeps only `Monster` and `Creature`: it also keeps every kind with a data-map value (axolotls,
modded water animals). `woolly` comes from a `shear` product row and `breed_food` from the first entry of `foods`,
with the present vanilla table as the fallback for unlisted kinds.

Existing saves: animals already in pasture zones stay **wild**. `Breed` and `Shear` serve them as today; the herd lists
only tamed animals, and the Wild page offers them for taming. Nothing is adopted silently.

Tests `animals_tests::camp`: a corpse, a downed spider and a tamed zombie are not threats and are not counted; a downed
or tamed pig is not hunted; a downed or baby sheep is not shorn; an axolotl and a modded water animal are seen.

## 1. Per-type data (datapack, any mod's animals)

### 1.1 Files

| File | What |
|---|---|
| `data/foundry/tags/entity_type/tameable.json` | the `#foundry:tameable` tag. Packs append with `"replace": false` |
| `data/foundry_settlements/data_maps/entity_type/animal.json` | data map `foundry_settlements:animal` (NeoForge format) |

Registration: `r.register_data_map(AnimalMap)` (`DataMap<Entry = EntityTypeKey>`, `supports_tags` true,
`DataMapSync::Optional` so the client knows which kinds lie down). Our file's first key is `"#foundry:tameable"` with an
empty value `{}`, so **tag membership alone makes a mob tameable** and "has a value in the map" is the one test for
tameable (the SDK has no entity-type tag query, and none is needed). `merge` overlays field by field, so a pack may set
only `wildness`. Defaults are applied when a value is read, never written into our file, so a mod jar loaded before
Foundry keeps its own numbers.

### 1.2 Schema (all fields optional; default in brackets)

```json
{ "values": {
  "#foundry:tameable": {},
  "minecraft:cow": {
    "wildness": 0.0,
    "min_handling": 0,
    "foods": ["minecraft:wheat"],
    "trainability": "none",
    "body_size": 2.4,
    "revenge_tame": 0.0,
    "revenge_harm": 0.0,
    "pen": true,
    "herd": "cowboy",
    "nuzzle_hours": 0,
    "tame_only_when_downed": false,
    "guards": false,
    "products": [
      { "type": "interact", "use": "minecraft:bucket", "result": "minecraft:milk_bucket", "interval": 24000 }
    ]
  }
} }
```

| Field | Meaning (default) |
|---|---|
| `wildness` | 0..1 [0.5]. 1.0 cannot be tamed |
| `min_handling` | the colony sim scale 0..20 [`round(10 x wildness)`] |
| `foods` | item ids or `#tags` [`["minecraft:wheat"]`] |
| `trainability` | `none`, `simple`, `intermediate`, `advanced` [`none`] |
| `body_size` | the colony sim body size [1.0] |
| `revenge_tame`, `revenge_harm` | 0..1 chance [`max(0, wildness - 0.5) x 0.2` [F], same] |
| `pen` | penned livestock: stays in pens, never decays [false] |
| `herd` | building id of the herder hut that owns the kind [none: any handler] |
| `nuzzle_hours` | mean the colony sim hours between nuzzles, 0 = never [0] |
| `tame_only_when_downed` | taming works only on a downed animal [false] |
| `guards` | stands guard even without obedience training (for hostile mobs) [false] |
| `hunger` | nutrition eaten per day (5A) [`0.36 x body_size` [F]] |
| `grazes` | eats grass (5A) [false] |
| `own_taming` | `{ "attachment", "key" }`: where the animal's own mod saves the owner's UUID. Foundry takes that owner over once, so pens, hunger and the Handler apply, and never tames it a second time; one that leaves no body (`corpse: false`) takes no slaughter order [none] |
| `products[].type` | `interact` (use `use` on it, an empty hand when omitted, take `result` x `count`, plus any `extra` list), `shear` (shears; the mob's own shearing), `lays` (the mob drops `result` itself: handlers only collect), `timed` (Foundry spawns `result` every `interval` ticks: for mobs with no behaviour of their own) |

### 1.3 Shipped defaults

Farm animals, the creeper and the downed-only hostile kinds. Wildness for cow, goat, pig, sheep, chicken, donkey 0,
horse 0.35, creeper 0.6 **[CS]**; hunger for cow, horse 0.86, sheep 0.36, pig 0.8, chicken 0.22, creeper 0.86
**[CS]**. Everything else **[F]**.

| Kind | wild | min | foods | train | pen | herd | grazes, hunger | products |
|---|---|---|---|---|---|---|---|---|
| cow | 0 | 0 | wheat | none | yes | cowboy | yes 0.86 | milk (interact bucket, 24000) |
| mooshroom | 0 | 0 | wheat | none | yes | cowboy | yes 0.86 | milk; stew (interact bowl) |
| goat | 0 | 0 | wheat | none | yes | cowboy | yes 0.4 | milk |
| sheep | 0 | 0 | wheat | none | yes | shepherd | yes 0.36 | shear |
| pig | 0 | 0 | carrot, potato, beetroot | none | yes | swineherder | yes 0.8 | |
| chicken | 0 | 0 | `#minecraft:chicken_food` | none | yes | chickenherder | yes 0.22 | lays egg |
| rabbit | 0.25 | 3 | carrot, dandelion | none | yes | rabbithutch | yes 0.18 | |
| horse, donkey, mule | 0.35 | 3 | apple, sugar, hay_block, golden_carrot | intermediate | yes | stable | yes 0.86 | |
| llama, trader_llama | 0.35 | 3 | hay_block, wheat | intermediate | yes | stable | yes 0.7 | |
| camel | 0.35 | 3 | cactus | intermediate | yes | stable | yes 0.9 | |
| creeper (9B) | 0.6 | 6 | wheat, hay_block | none | yes | cowboy | yes 0.86 | Volatile Oil 11 + gunpowder 2 per 24000 |
| spider, cave_spider | 0.85 | 12 | spider_eye | intermediate | no | | no, 0.5 | `tame_only_when_downed`, `guards`, revenge 0.5 |
| zombie, husk | 0.95 | 14 | rotten_flesh | simple | no | | no, 0.5 | `tame_only_when_downed`, `guards`, revenge 0.6 |

The shipped tag lists exactly these. Spiders and zombies are the owner's list of hostile tameables and may change: it
is data only. Other species are added by MOBS.md's rows (a first draft of pet and wild values is in this file at
`e2601f56`, section 1.3). A pack may add any mob except players, `foundry_settlements:colonist` and Foundry raiders
(hard refusal in code: they are people).

### 1.4 How to add a modded animal

1. In a data pack (or the mod's own jar data), add its id to `data/foundry/tags/entity_type/tameable.json`:
   `{ "replace": false, "values": [ { "id": "alexsmobs:moose", "required": false } ] }`. This alone gives the defaults.
2. To tune it, add `data/foundry_settlements/data_maps/entity_type/animal.json`:
   `{ "values": { "alexsmobs:moose": { "neoforge:conditions": [ { "type": "neoforge:mod_loaded", "modid": "alexsmobs" } ],
   "value": { "wildness": 0.6, "foods": ["minecraft:apple"], "herd": "stable", "pen": true } } } }`.
3. `/reload`, then `/foundry animal info` beside the animal prints the resolved values.

### Tests (section 1)

Unit `animals_tests::data`: defaults from an empty value; field overlay merge; `min_handling` default; bad types are
refused whole (`decode` returns `None`) and logged; every vanilla row above decodes from the shipped file.
PC: `/reload` with a test pack adding `minecraft:strider`; `/summon minecraft:strider`, `/foundry animal info` shows
`wildness 0.5 (default)`; override `wildness` to 0.1 in the pack, `/reload`, info shows 0.1.

## 2. Knocked-out (downed) animals

### 2.1 Triggers and why

Chosen: **the colony sim's "downed instead of dead" roll plus blunt knock-outs.** No tranquilizer in this version: it needs a
new projectile, item art and a recipe, and the two rules below already give a player a deliberate way to knock an animal
out (use a blunt weapon).

| Case | Result |
|---|---|
| A lethal blow on a standing tameable animal | downed with `animal_death_down_percent` (33 **[F]**), else dies |
| A blow leaves health at or below 25% **[F]** | downed with `animal_low_health_down_percent` (15 **[F]**) |
| Either, with a **blunt** weapon | always downed, never dies from that blow |
| Any lethal blow on an already downed animal | dies |
| `/kill`, void, `generic_kill`, slaughter, a hunter's or guard's kill order | dies, no roll |
| Babies | same rules |

**Blunt** = a direct melee hit (direct and causing entity are the same) by a player or a colonist, with an empty hand or
an item in `#foundry:blunt` (`data/foundry/tags/item/blunt.json`: all shovels, mace, stick, bamboo), read from the
hook's `causing_weapon`. A wolf, spider or zombie bite, a fall or fire is never blunt: those kill by the first two rows'
rolls. Not downed: players, colonists (own system), raiders, anything not tameable.

Pure core: `pub fn knock(c: &Blow { health_after, max, blunt, lethal, already_down, forced_death }, rules, roll) -> Hit
{ Hurt, Down, Die }`.

### 2.2 Hooks

- `living_incoming_damage` (a `HitHost`): note `(entity id, blunt)` in a static map, and read the flag table for corpse
  immunity and ally damage. No state lock, no entity reads.
- `living_death`: on `Down`, `living.set_health(1.0)` and `Flow::Cancel` (the SDK's rule: a cancelled death must heal),
  then apply the downed state. Runs before the existing colonist branch returns; colonists are excluded by kind.
- `living_damage_post` (also a `HitHost`): the 25% rule only **queues the id**; the next level tick rolls and applies.
- A **forced** set (entity ids) skips the roll: `/kill` and void by damage type; slaughter, hunting and guard kill jobs
  by the camp marking their target before the blow.
- Applying the state needs only host calls, the attachment and the table. Updating a `HerdAnimal` uses `try_with_state`
  else `state::defer(Deferred::Animal(note))`: kills made under the lock (slaughter, hunting, the `/foundry animal`
  commands) re-enter these hooks.

### 2.3 The state

Enter: tag `foundry.downed`; `set_ai_paused(true)`; `set_target(None)`; `detach_leash`; `stop_riding`, eject passengers;
`set_pose(Sleeping)`; `set_persistence_required`; `down_until = now + animal_downed_seconds x 20` (default 120 s **[F]**).

- Look: **the renderer does not do this by itself.** Sunrise lays only villagers and players on their side
  (`sunrise-client/src/mobs/render.rs:1242`), so Foundry rotates the model on the client:
  - `render_living_pre` (`MobRender` gives `id`, `kind`, `baby`): if the kind has a data-map value (synced), note
    `id -> (width, height)` from `entity_type_dimensions(kind)`, halved for a baby.
  - `living_model_posed` (fires for the body and for each wool, armour or equipment model posed on its own; layers that
    share the body pose follow): if that id is noted, `living.pose` is `Sleeping` and `bed_orientation` is none, write
    the **root** part through `FrameModelPoseEdit::set_pose`: `z_rot` +90 degrees and, in texels (`W`, `H` = size x 16;
    model space has y down and the feet at 24), `x` +`24 - H/2`, `y` +`24 - W/2`. The flank then rests on the ground.
- **Camels** (and wardens and breezes) refuse `set_pose`. A downed or dead camel **sits** instead, vanilla's own sitting
  state through `merge_nbt` (`LastPoseTick` negative); Jade names the state. A pack-added warden or breeze stays upright
  and relies on Jade.
- Box: vanilla's sleeping box is 0.2, too small to click. `entity_size` answers `[max(width, 0.6), 0.5, 0.3]` for the
  Sleeping pose when the kind has a value in the data map (both sides; no state). Villagers and players are excluded.
- **A1 proves the look and box on the PC first** (a cow, a wolf, a spider, a chicken, a saddled horse, a sheep with
  wool, a mooshroom, one modded mob, a camel). Watch for: parts are keyed by name, so a model with a child also named
  `root` may turn twice (then write its single top child instead), and block layers drawn outside the posed models.
  The same probe checks that `merge_nbt` keeps tags, AI pause and Foundry's goals, and that a mob dying in its own tick
  (fire, fall) accepts the writes made inside `living_death`. If the root cannot carry the pose, the gap to file is a
  living draw transform hook (NeoForge `setupRotations`), after searching sibling hooks and open PRs.
- A downed animal takes damage, is carried (Carry On, section 8; handlers, section 5), cannot breed, be milked, sheared
  or ridden (`entity_interact` consumes the click, except taming food and the Foundry window).
- Chickens lay eggs outside the AI step: while downed or dead, `merge_nbt {EggLayTime: 2147483647}`; on waking set it to
  6000.
- Other mobs stop hunting it: `living_change_target` clears a target the table marks downed or corpse.

Wake (timer, in `entity_tick_post` for tagged entities only, every 20 ticks): remove tag, health = 30% of max **[F]**,
`set_ai_paused(false)`, `set_pose(Standing)`. On an animal bed it heals 2x as fast and wakes in half the time **[F]**.

### Tests (section 2)

Unit `animals_tests::knock`: each table row; blunt never kills; downed + lethal dies; rules at 0 and 100; timer and bed
speed.
PC (day, peaceful, `advance_time false`, healed, as `the PC test script`):
`/foundry config animal_death_down_percent 100`, `/summon minecraft:cow ~2 ~ ~`, attack with a diamond sword until down:
`/data get entity @e[type=cow,limit=1,sort=nearest] Tags` has `foundry.downed`, screenshot shows it on its side, it does
not walk for 30 s; wait out `/foundry config animal_downed_seconds 20`: tag gone, it walks. Save and rejoin while down:
still lying. Blunt: `/give @s minecraft:iron_shovel`, with percent 0 it still goes down.

## 3. Animal corpses and butchering

Merges `specs/B-corpses-2.md` section 2 for animals. **Changed from it:** no generated `data/foundry_settlements/
butchery/*.json` for animals. The corpse is the entity, so butchering runs the mob's own death and gets its real loot
table, equipment, saddle, chest contents, wool colour and modded custom drops. B-corpses-2's human and humanlike parts
stay as written and later reuse the table and job.

### 3.1 Becoming a corpse

With `animals` and `animal_corpses` on (default true), a tameable animal's death (the `Die` result, any killer) is
cancelled in `living_death`: health 1, tags `foundry.corpse` (never `foundry.downed`), `set_ai_paused`, `set_silent`,
Sleeping pose, persistence required, equipment untouched, `AnimalData.corpse = { died, rot: 0, last: now, burnt:
was on fire }`. No experience or drops yet: both come at butchering (3.3).

A corpse is inert: `living_incoming_damage` cancels all damage except `generic_kill`, `out_of_world`, `lava` (a corpse
in lava is destroyed, equipment dropping) and the butcher's own blow; burning is cleared on downed and dead undead, so
daylight does nothing to them;
`living_change_target` never targets it; clicks other than the butcher click are consumed; `living_heal` cancelled.

Creepers also explode when they die (9B).

Not turned into corpses: untagged kinds, `/kill`, deaths in lava or the void, and any death when the cap is reached:
`animal_corpse_cap` (128, counted over loaded corpses) makes the oldest loaded corpse rot away first.

### 3.2 Rot and saves

Rot reuses the corpse curve. Refactor `Corpse::advance` into `corpses::advance(rot: &mut f32, rate, dt)` and call it
from both. Every 200 ticks per loaded corpse (`entity_tick_post`, staggered by id):
`rate = perish::rate(temperature)` where temperature is the room's (`Camp::temp_at`) inside a colony and the climate
module's outdoor value elsewhere; `dt = now - last`, so an unloaded corpse catches up on load.

| Stage | Butcher gives |
|---|---|
| Fresh (< 1) | the death drops x butcher efficiency |
| Rotting (< 2) | x efficiency x 0.5; counts toward rot stink for colonists (add to `observe_corpses`' `stinking`) |
| Dessicated (< 3) | 1-2 bones only |
| 3 | discarded; equipment and chest contents drop (kill with the drop list reduced to equipment) |

Saves: entirely on the entity (tags + attachment). `Camp.herd` drops the row of a dead colony animal and keeps nothing.
Slaughter and haul jobs find corpses by tag in the camp radius.

### 3.3 Butchering

- Block `foundry_settlements:butcher_table` (B-corpses-2: 4 planks + 1 iron ingot + 1 shears). Herder huts' blueprints
  are not edited: the player places it. No butcher spot (B-corpses-2 decision).
- `JobKey::Butcher { target: u64, table: Pos }`, `Work::Cook` (the colony sim cooks butcher). One column only:
  `JobKey::work()` returns one, and there is no fallback.
  Stages: carry the corpse to the table (section 5.4) then `Action::Butcher`, 180 ticks / speed.
- Player: sneak + right-click a corpse with an axe: 100% of drops, experience and player-only drops (spider eye),
  one durability.
- Mechanism: put `(entity id, factor, drop position)` in a static `BUTCHERING` mutex, set fire ticks if `burnt` (cooked
  meat), remove the corpse tag, then for a player `hurt` it lethally with `minecraft:player_attack` from that player
  (vanilla then gives experience and player-only drops); a colonist uses `entity.kill()`, which gives neither (said in
  the guide). `living_death` lets it through; `living_drops` scales each stack by
  `factor` (stochastic rounding, equipment never scaled) and moves it to the table. Neither hook takes the Foundry lock:
  `kill()` runs under it.
- Efficiency = 0.75 + 0.025 x s (B-corpses-2), s = 2 x Cook level.
- Gore setting: ON adds red particles and a blood decal at the table, OFF a poof (B-corpses-2 section 2).

### Tests (section 3)

Unit `animals_tests::corpse`: stage yields; stochastic rounding sums; equipment unscaled; catch-up rot over an unload;
cap picks the oldest; shared `advance` keeps `corpse_tests` green.
PC: `/foundry config animal_death_down_percent 0` and `animal_low_health_down_percent 0`,
`/summon minecraft:sheep ~2 ~ ~ {Color:14}`, kill it: one lying sheep, no item entities
(`/kill @e[type=item]` first, then `execute if entity @e[type=item]` fails). Sneak-use an axe: red wool and mutton drop.
`/foundry animal rot 1500` then butcher: half yield; `rot 2500`: bones. `/foundry config animal_corpses false`: instant
drops again. Save, rejoin: corpse still there, still lying.

## 4. Taming

### 4.1 Who and how

| Tamer | Action | Owner afterwards |
|---|---|---|
| Player | **sneak** + right-click with a food of the kind (plain clicks keep breeding) | the player's colony when the animal stands in a colony the player may manage, else the player |
| Handler | the animal is marked **Tame** (Animals tab, hut window, or `/foundry animal mark tame`); job `Tame` | the colony |
| Vanilla taming (wolf bone, cat fish, parrot seeds, riding a horse) | unchanged; `entity_tame` adopts the animal (tag, attachment, herd row) | as player |

One attempt uses one food item. Chance **[CS]**: `p = (0.04 + 0.03 x s) x 2 x (1 - wildness)`, clamped 0..1.
Player `s` = `player_tame_skill` (rule, default 8). **`min_handling` gates colonists only**: a player may try any
kind below wildness 1.0 and pays for wildness in the chance (spider about 8% an attempt). `tame_only_when_downed` kinds refuse
unless downed. After a failed attempt the animal accepts no attempt for 12000 ticks **[RW 30000 x 0.4]**.
`animal_tame` (vanilla path) is not cancelled or re-rolled.

**Born tame [CS].** In `baby_entity_spawn`, if either parent is tamed the child takes that owner (the first tamed
parent): tag, attachment and herd row on the child, or on its `entity_join_level` when the unspawned child takes no
tag. Young hatched from eggs (chicks from thrown eggs, turtles, frogs) are wild.

**No conversion.** `living_conversion_pre` is cancelled for tamed, downed and corpse mobs (read from the table), so a
tamed husk does not drown into an untamed mob and lightning does not take a tamed pig. A player shearing a mooshroom is
not told to that hook, so `entity_interact` refuses shears on a tamed, downed or dead mooshroom.

### 4.2 Failure

On a failed roll, with `revenge_tame x tame_revenge_percent / 100`: the animal turns on the tamer for 600 ticks **[F]**.
Kinds with attack goals get `set_target`. Passive kinds have none, so Foundry drives the revenge for both: every 10
ticks `move_to` the tamer and, in reach, `hurt(tamer, "minecraft:mob_attack", max(2, attack_damage))`. It ends on
timeout, tamer death, distance over 24, or the animal going down. `revenge_harm` uses the same state when a colonist
harms a wild animal (hunting).

### 4.3 What taming gives

Tag `foundry.tamed`, `AnimalData.owner`, persistence and, for a colony animal, a herd row.

**Vanilla owner NBT.** Foundry writes **no owner UUID**, for colony or player animals: Follow, Stay and Free are
Foundry's own, and a written owner would make the animal follow one player and make Carry On refuse every other officer
(its `allow` does not override pet ownership). Only horses, donkeys, mules, llamas and camels get `Tame: 1b` through
`merge_nbt`, so they can be ridden and saddled.

A pet tamed the vanilla way (wolf, cat, parrot, horse) stays **player-owned** with vanilla's own sit and follow, even
inside a colony. Its owner may press **Give to colony** in the animal window: Foundry removes the vanilla owner and
sitting state, and the colony's orders apply.

Orders (animal window, section 7.3): **Follow** (`move_to` the master when over 6 blocks; teleport when over 32),
**Stay** (`restrict_to` here, radius 2), **Free** (pen or area). Release: clear everything, wild again.

Player animals have Follow, Stay, Free, Release and bonding, all kept in `AnimalData`; training and jobs are colony
only. Colony vs player: a colony animal obeys members with `ManageHuts`; a player animal obeys its owner (and ops). The
same ownership test gates slaughter, butcher, orders and Carry On.

### Tests (section 4)

Unit `animals_tests::tame`: chance at (level 1, wild 0), (level 10, wild 0.85), wild 1.0 = 0; min skill; cooldown;
revenge roll scaling; owner choice inside and outside a claim; permission table; the player ignores `min_handling` and
a colonist does not; offspring owner; conversion veto.
PC: `/foundry config tame_revenge_percent 0`, `/summon minecraft:cow ~2 ~ ~`, `/give @s wheat 16`, sneak-use until
tamed: chat line, `Tags` has `foundry.tamed`, Jade shows the owner (after J1). Revenge: a test pack gives
`minecraft:pig` `wildness 0.99, revenge_tame 1.0`; `tame_revenge_percent 100`, sneak-use wheat: the pig attacks.
Vanilla wolf bone taming still works and gains the tag. Breed two tamed cows: the calf is tamed. Tamed pig,
`/summon minecraft:lightning_bolt` on it: still a pig. Rejoin: still tamed.

## 5. The Animal Handler

### 5.1 Profession, skill, column

The work column already exists: `Work::Ranch`. It is **renamed "Handling"** (owner decision; lang only; enum variant, save column and XP
array unchanged). No second column: two columns for animal work would split one skill and shift every save's grid. The
profession shown for a hired handler is "Animal Handler"; the skill is that column's XP and levels like every other.
XP **[F]**: tame or train attempt 6, slaughter 4, gather, feed, rope, rescue 2.

### 5.2 Huts: the MineColonies herder huts, not one new hut

Chosen: **several herder huts sharing the Handling skill** (`cowboy`, `shepherd`, `swineherder`, `chickenherder`,
`rabbithutch`, `stable`; `beekeeper` unchanged). Reason: their MineColonies models in every style, hut blocks, recipes
and saves already exist (the copy rule), and one new hut would have no MineColonies model.

A hut's worker handles gathering, feeding, roping and slaughter for kinds whose `herd` is that building, and takes
those jobs first. Kinds with no `herd`, and Tame, Train and Rescue jobs, go to any colonist with Handling priority, hut or
not (colony-sim-style). Hut level raises the herd cap of its pen: 4 x level **[F]**.

### 5.3 Jobs

New `JobKey`s (target = the creature handle, as `Shear` has today). All `Work::Ranch` except `Butcher`.

| Job | Planned when | Stages |
|---|---|---|
| `Tame` | marked Tame, cooldown over, `s >= min_handling`, food in stock | take food, `Interact` (section 4 roll) |
| `Train` | a training step wanted and `next_train` due | take food, `Train` |
| `FeedAnimal` | tamed and hurt, downed, or starving where it cannot reach food (5A) | take food, `Feed` (+4 health, adds the food's nutrition) |
| `FillTrough`, `DropFeed` | a trough or feeding spot is low (5A) | take food, `Put` |
| `Breed`, `Shear` | existing | existing |
| `Gather { product }` | product clock due (`interact`), or `timed` item lying | take the `use` item, `Interact`, deposit |
| (collect) | `lays` items lie in a pen | existing `Collect` |
| `Rope { pen }` | a `pen` animal is outside its pen | leash to the colonist, walk, unleash |
| `Slaughter` | marked | walk, `Slaughter` (forced death, so a corpse) |
| `RescueAnimal { bed }` | a downed tamed animal, a free animal bed | carry, lay down |
| `Butcher { table }` | a corpse in the camp radius, not dessicated, a table | carry, `Butcher` (section 3.3) |

Research: hut jobs follow today's hut and `Breed` gates (Husbandry); `Tame`, `Butcher`, feeding and rescue need no
research.

A job with nothing to work with states why through the existing reason system ("No animal bed", "No butcher table",
"Waiting for wheat"). Gather waste **[F]**: with chance `max(0, 0.3 - 0.015 x s)` the product is lost.

Tamed animals have hunger (5A).

### 5.4 Carrying an animal (colonists)

One primitive: while carried, `set_no_gravity(true)`, AI paused, `teleport_to` the carrier plus 1.2 up each tick;
set down restores gravity. Runtime only (`rt.carried_animal`, like `rt.carried_corpse`); `entity_join_level` clears
`no_gravity` on tagged animals, so a save mid-carry leaves nothing floating. A carrier who drops the job sets it down.

### 5.5 Animal bed

Block `foundry_settlements:animal_bed` (1x1; 3 wool + 3 planks **[F]**), found in the camp radius like graves
(`rt.graves` pattern), one animal each. The cushion and collision shape have a 3/16-block center and a 5/16-block rim. A downed animal on it heals 2x and wakes in half the time; it stays Free after.

### 5.6 Pens and areas **[CS]**

Pens are the existing pasture zones. Per zone, new `Camp.pens: BTreeMap<u32, Pen { kinds: Vec<String>, max_adults:
u16 }>` (`serde(default)`; empty `kinds` = any penned kind).

- `pen` kinds live in pens: `restrict_to` the pen's centre and radius, roped back when outside.
- Other tamed kinds follow, stay, or are given a pasture or restricted-free zone as an **area** (`restrict_to`).
- Auto-slaughter: when adults of a pen exceed `max_adults` (0 = off), mark the oldest herd rows; never babies, bonded
  or already-marked ones.
- Not copied: roaming off the map.

### 5.7 Slaughter and hunting

Slaughter forces death (static "forced" set read by the knock-out hook), so it always leaves a corpse when corpses are
on. A bonded animal is slaughtered only after a second confirming click.

Hunting is the existing `Work::Hunt`: it skips tamed and penned animals, its kills force death, and the corpse then gets
the `Butcher` job. With `animal_corpses` off, **or no butcher table in the camp** [F], hunting is unchanged (the kill
drops as vanilla), so a colony without a table does not lose its meat.

**Removal without death** (`/carryon clear`, `discard`, a portal elsewhere): `entity_leave_level` gives no reason, so
it cannot be told from an unload. The row shows "Away" with a **Forget** button; Carry On's
`EntityReleasedEvent` with `Discarded` drops the row at once; an animal that turns up again re-adds itself on join.

### 5.8 Training **[CS]**

Chance per attempt: `p = (0.10 + 0.05 x s) x (1.5 - wildness)`, x5 when bonded to the trainer, clamped. One attempt per
animal per 6000 ticks **[F]**, one food each. A success adds a step.

| Trainable (UI) | needs trainability | body_size | steps **[F]** | requires | Effect |
|---|---|---|---|---|---|
| Obedience (Guard) | intermediate | any | 3 | | stays by its master; attacks what attacks the master |
| Release (Attack) | intermediate | any | 5 | Obedience | a player master's melee target, or a guard master's `Defend` target, is attacked too |
| Rescue | advanced | >= 0.6 **[F]** | 5 | Obedience | carries downed colonists and animals to a bed (5.4 with the animal as carrier) |
| Haul | advanced | >= 0.4 **[F]** | 7 | Obedience | brings loose items to the stockpile, one stack in its main hand |

`simple` learns none of these; it only keeps tameness.

**Decay [CS]:** every `288000 - 144000 x wildness` ticks (12 to 6 days) one step is lost, highest trainable first.
With no steps left the next decay removes tameness, only for `wildness > 0.101`; `pen` kinds never decay. A successful
training step restarts the clock.

### Tests (section 5)

Unit `animals_tests::{jobs, train, decay, pens}`: job planning per row and its refusal reason; hut kinds priority;
chances and bonded x5; gates by trainability and size; decay order, pen and low-wildness exemptions; auto-slaughter
picks the oldest and skips bonded and babies; saves round-trip and old saves load with an empty herd.
PC: build a cowboy hut, a pasture zone, hire; `/foundry animal tame` two cows outside the pen: the handler leads them in
and milks them (bucket in stock, milk bucket after). `mark slaughter`: the handler kills, a cook butchers at a placed
table, beef in the stockpile. Wolf (test-pack row until MOBS.md): `train obedience` until 3 steps, then `release`; attack a zombie: the wolf joins.
Down a tamed cow with an animal bed present: it is carried there.

## 5A. Hunger **[CS]**

Rule `animal_hunger` (on by default) and `animal_hunger_percent` (0..500, 100, scales the rate). Hunger applies to
**tamed** animals, colony or player owned. Wild animals never starve **[F]** (the world's herds would die out).

**Need.** `food` in nutrition, maximum = `body_size` (x0.6 for a baby). It falls by `hunger` per day (24000 ticks).
Pass every 200 ticks per loaded animal (`entity_tick_post`, staggered). After an unload, food catches up to no lower
than 0 and malnutrition does not accrue for the missed time **[F]**.

| Stage | food / max | Products, gathering | Baby growth |
|---|---|---|---|
| Fed | above 25% | x1 | x1 |
| Hungry | 12.5..25% | x0.5 | x0.5 |
| Urgently hungry | above 0 | x0.25 | x0.25 |
| Starving | 0 | none | stops |

Only a Fed animal breeds **[F]** (`entity_interact` keeps the food click for taming and feeding). Growth is slowed by
giving back the unearned part of the vanilla `Age`.

**Malnutrition.** At food 0 severity rises 0.45 per day (wiki: 0.36..0.54); with food above 0 it falls as fast. While
it is above 0 the hunger rate is x1.5, x2, x2.5, x3 from severity 0, 0.2, 0.4, 0.6. Movement speed is
x(1 - severity / 2) **[F]** (an attribute modifier). At 0.8 the animal is **downed** (section 2) until severity drops
below 0.8; handlers carry it to a bed or hand-feed it. At 1.0 it dies (forced, so a corpse; a creeper explodes).

**Eating.** Below 30% an animal looks for food within 16 blocks of itself inside its pen or area, and eats until full:

| Source | Nutrition | Rules |
|---|---|---|
| Grass (`grazes`) | 0.5 per bite **[CS]** | `short_grass`, `tall_grass`, `fern` are removed; a `grass_block` underfoot becomes dirt and regrows by vanilla spread. With `mobGriefing` false the block stays and the animal is still fed, as vanilla sheep |
| Feed trough `foundry_settlements:feed_trough` (new; the prisoners' `food_trough` is left alone) | per item | holds up to 64 items of feed, counted in `Camp.troughs` (the `Heating` fuel-ledger pattern); works inside a colony; breaking it drops them |
| Feeding spot `foundry_settlements:feeding_spot` (new flat marker) | per item | handlers drop feed there (`Age -32768`, so it does not despawn); any animal eats the items lying on it |
| Dropped item of its `foods` | per item | players outside a colony feed animals this way, or by hand: a plain right-click with food on a hungry animal |

Item nutrition is the data map `foundry_settlements:animal_food` (item): `hay_block` 2.25, `wheat`, `carrot`,
`potato`, `beetroot`, `apple` 0.25, seeds 0.05, any other listed food 0.25 **[F]** (the colony sim hay is 0.05 a unit; one
Minecraft wheat stands for five so a farm can keep up). Hay is `hay_block` and wheat: no new hay item.

**Handler.** `FillTrough` / `DropFeed` are planned while a trough is under half or a spot is empty and animals that eat
that feed live in its pen or area, with stock of the feed. Reason when none: "Waiting for wheat". The Pens page shows
mouths, hungry count and grass cells; the Herd page shows the stage. Carnivores and other diets are MOBS.md data.

### Tests (section 5A)

Unit `animals_tests::hunger`: stage thresholds; rate with baby and percent; malnutrition up and down, downed at 0.8,
death at 1.0; unload catch-up; trough ledger fill, eat and break; feed job planning; rule off freezes both values.
PC: `/foundry animal food 0` on a tamed cow on stone: Jade "Starving"; fill a trough: it walks there and recovers.
Cow on grass at `food 100` permille: grass disappears. `/foundry config animal_hunger_percent 500`: handler refills
the trough.

## 6. Bonding and nuzzling **[CS]**

Bond chance: on taming 1%, per successful training step 0.7%, per tend 0.4%, and every 1000 ticks within 12 blocks of
the master with line of sight 0.1%. One bond per animal; a colonist or player. A bonded animal gets a name (the vanilla
custom name) and its bonded person becomes master by default.

| Thought (`ThoughtDef`) | Mood | Duration | Stack | Nulled by |
|---|---|---|---|---|
| `bonded_master` | +5 | while true (renewed on the social pass) | 1 | Psychopath |
| `bonded_not_master` | -3 (the wiki also says -5; -3 chosen) | while true | 1 | Psychopath |
| `bonded_animal_died` | -8 | 20 days | 10 | Psychopath |
| `bonded_animal_lost` (released, taken, gone wild) | -8 | 20 days | 10 | Psychopath |
| `nuzzled` | +4 | 1 day | 10, x0.5 | Psychopath |

Nuzzle: a tamed animal with `nuzzle_hours > 0` nuzzles a colonist within 4 blocks with mean time `nuzzle_hours x 1000`
ticks (heart particles, chat only for players). Players get messages, never thoughts.

### Tests (section 6)

Unit `animals_tests::bond`: chances; one bond; master and not-master flips; death and loss; Psychopath; nuzzle stacking.
PC: `/foundry animal bond` (binds the nearest to the nearest colonist), open the colonist's sheet: "+5"; kill the
animal: "Bonded animal died -8".

## 7. UI (drawn windows, MineColonies style, never a chest grid)

Uses `core/screens.rs` pages and `engine/window.rs`; new variants in a `// ANIMALS` block.

1. **Town hall > Animals tab**, three pages:
   - *Herd*: row per animal: name, kind, state (Fine, Hurt, Downed), pen or order, training pips, buttons Train,
     Slaughter, Release. Unloaded animals show "Away".
   - *Wild*: tameable wild animals in the claim: wildness, needed skill, revenge chance, Tame toggle.
   - *Pens*: zone list, kind toggles, max adults -/+.
2. **Herder hut window**: the standard hut window plus an *Animals* page: that hut's kinds only, same row buttons.
3. **Animal window**: name, owner, Follow / Stay / Free, master picker, training checkboxes with steps, Slaughter,
   Release (confirm), Give to colony (4.3). Opened by:
   - a plain (not sneaking) right-click with an empty hand on your animal, if it cannot be ridden. A full product (the
     creeper's sac) is taken first;
   - a right-click with a **stick** on any animal of yours, rideable ones included;
   - the **Open** button of its Herd row.
   Sneaking is left alone: it is Carry On's carry key.

Tests: unit page-model tests as `hut_ui_tests` (rows, button enable rules, permission-refused clicks, long lists scroll).
PC: `/foundry debug` window open path as other screens; screenshot each page at GUI scale 2 and 3; click Slaughter and
check `/foundry animals`. With Carry On installed: the plain click opens the window and does not pick the animal up.

## 8. Public API and Carry On

### 8.1 API

New `src/api.rs`, `pub mod api;` in `lib.rs`. Server side; on a client every answer is `false`.

```rust
use mod_api::{EntityRef, Host};
/// Tamed through Foundry (tag `foundry.tamed`) or by vanilla (`LivingRef::is_tamed`). False for a corpse.
pub fn is_tamed(host: &dyn Host, entity: EntityRef) -> bool;
/// Knocked out, alive (tag `foundry.downed`). False for colonists.
pub fn is_downed_animal(host: &dyn Host, entity: EntityRef) -> bool;
/// A dead animal kept as a body (tag `foundry.corpse`).
pub fn is_animal_corpse(host: &dyn Host, entity: EntityRef) -> bool;
```

Safety: they read only the entity (scoreboard tags, vanilla owner). **No `with_state`, no `try_with_state`, no mutex**,
so they are safe from any hook, including one fired synchronously by a Foundry host call under the lock, and they need
no "busy" answer. A dependent declares `foundry_settlements = { version = "^0.1", optional = true }` and calls
`foundry_settlements::api::is_tamed` (the Cargo alias is the mod id; `use foundry_settlements as foundry;` gives the
`foundry::api` spelling), guarded by `if_installed!`.

### 8.2 Carry On: the dependency runs one way

`foundry/carryon` makes **Foundry** depend (optionally) on `carryon` and listen to its events. Carry On therefore
**cannot** also depend on Foundry: Sunrise refuses a dispatch cycle. So Carry On gets its answers through Foundry's
existing `EntityPickupEvent` listener (`engine/carryon.rs`), extended for non-colonists. The API above is for other mods
(owner decision: keep the events and publish the API).

**Owner requirement: an animal is carried only when downed, dead or tamed.** Carry On's own default picks animals up,
so the listener must refuse, not stay silent:

| Entity (colonists keep their own branch) | Pickup (listener) |
|---|---|
| kind in the data map, wild and standing | **cancel**, "It will not let you carry it." |
| kind outside the data map, in an animal category (creature, ambient, the water categories) | cancel, same message |
| kind outside the data map, monster or other | untouched: Carry On's own rules |
| downed or corpse, wild | `allow = true` |
| tamed (any state), player may manage it | `allow = true` |
| tamed, someone else's | cancel, "That is not your animal." |

Creative players are refused like anyone; Foundry's existing `op_bypass` lets ops through, as for colonists. With the
`animals` rule off the listener leaves animals to Carry On. It reads the flag table and the relation snapshot (members
and ranks), never the state lock; before R1 lands, "may manage" is the camp's `ManageHuts` through `try_with_state`,
refusing when busy.

Capture: nothing to save (tags, attachment and AI pause are in the NBT). Release: `entity_join_level` re-applies the
pose; a release onto an animal bed lays it there. Carry On's size limit (1.5 x 2.5) still applies: camels do not fit.

### Tests (section 8)

Unit: the three functions over a fake tag set; every pickup row, creative and op included.
PC with the local Carry On build (`the PC test script` mode `carryon`): **a wild standing cow and chicken are refused**;
carry a downed cow and a sheep corpse, set down: same colour, still lying, tags intact; a LAN guest is refused for a
tamed one; `/carryon clear` drops the herd row. Carry On needs its held mod key, which agent input may not reach
(`specs/integrations/carryon.md` section 6): C1's author tries it, and if it fails the owner drives these steps.

## 9. Allegiance: tamed animals take their owner's side

### 9.1 One lookup

```rust
// core/animals/allegiance.rs (pure)
pub enum Stance { Ally, Neutral, Hostile }
pub enum Side { Colony(u32), Player(u128), Faction(u8), Monster, Other }
pub fn relation(table: &Relations, owner: Side, other: Side) -> Stance;
```

`owner` is a `Colony` or `Player` side. **No rule says "players are friends".**

| `other` | Stance |
|---|---|
| same colony or player; that colony's colonists, prisoners excluded, and tamed animals | Ally |
| a player ranked in the colony (owner, officer, friend) | Ally |
| a player ranked **Hostile** in the colony's permissions | Hostile |
| any other player | Neutral |
| another player colony's people and animals | the colony-to-colony entry of `Relations` (today: none, so Neutral; a colony that ranks the other's owner Hostile is Hostile) |
| faction people (traders, colonists, raiders) | from that camp's `FactionBook` goodwill tier: hostile / neutral / ally; raiders of a running raid: Hostile |
| untamed `MobCategory::Monster` whose behaviour (9A) is vanilla | Hostile |
| untamed neutral or harmless mob | Neutral; Hostile only to whom it is provoked at |
| everything else | Neutral |

`Relations` is a snapshot (members and ranks, uuid -> side, faction stances) rebuilt on the level tick when something
changes and published as `RwLock<Arc<Relations>>`. Hooks read the snapshot; they never take the state lock.

A `Player` side has no `FactionBook`: if that player owns a colony, use its book for faction people; otherwise faction
people are Neutral and raiders of a running raid Hostile.

**FACTIONS-EVO tie:** faction stances come from the same goodwill and `diplomacy::relation` data that picks raids. A
later PvP raid only has to write a Hostile colony-to-colony entry (or rank the attacker Hostile): colonists, animals
and guards all read it. No animal code changes.

### 9.2 Behaviour

| Case | Rule |
|---|---|
| a tamed mob picks a target | Ally: cleared. Neutral: kept only if it hurt the animal or its master in the last 200 ticks. Hostile: kept |
| an ally hurts the animal (hit, sweep, blast) | normal damage; never a target |
| the animal's contact, blast or area damage on an ally | cancelled |
| guarding | animals with Obedience, or `guards`, attack the nearest Hostile within 16 of master or stay point |
| Foundry guards, fleeing colonists, turrets of ours | allied tamed mobs are removed from `rt.threats` |
| iron golems and other defenders | their target is cleared when it is a colony's tamed animal inside that colony |
| monsters attacking your animals | vanilla (downed and corpses excepted) |

### 9.3 Hooks (checked in the SDK; none missing)

- `living_change_target` is the guarantee: it hears goal and brain mobs (`is_brain`) and may replace or clear the target.
- **Guarding and active targeting use a 10-tick driver, not `register_goals`.** `register_goals` is an `EntityPart`
  method attached per entity type id at registration, so it cannot cover datapack-added mobs; `MobRef::add_target_goal`
  takes the closed `GoalSpec` enum. Instead, the 10-tick driver (4.2, in `e/goals.rs`) reads the flag table and relation
  snapshot and assigns targets with `set_target(..) || set_brain_target(..)` (as Foundry already does in
  `src/engine/world.rs`: `set_target` refuses brain species such as hoglins and piglins, which need `set_brain_target`).
- **No vanilla goal is removed.** A removed goal cannot be put back, and a released spider would stay harmless. When a
  vanilla goal picks an ally, `living_change_target` clears it; when a guarded target is in range, the 10-tick driver
  sets it. Release therefore needs no rebuild. (`remove_target_goal` stays unused.)
- Passive kinds with no melee goal use the revenge driver of 4.2.
- `living_incoming_damage` cancels ally damage dealt by a tamed animal (flag table and relation snapshot).
- `mob_despawn` keeps tamed, downed and corpse mobs (Peaceful would delete a tamed zombie).
- Tamed undead do not burn in daylight (owner decision; rule `tamed_undead_burn`, default false, restores burning): clear
  fire ticks unless in fire or lava.

### 9.4 Data

Hostile kinds are ordinary data-map rows: `tame_only_when_downed`, `foods`, `wildness`, `guards` (1.3).

### Tests (section 9)

Unit `animals_tests::allegiance`: every table row; a Hostile rank flips a player with no other change; faction tiers;
neutral retaliation window; prisoner is not an ally.
PC (Easy, not the usual peaceful preamble: the player gets `resistance 5` and healing): `/summon minecraft:spider`,
`/foundry animal down`, `/foundry animal tame`; wake it and stand beside it 60 s: no attack. `/summon minecraft:zombie` near it: it
attacks the zombie. Hit it as owner: no retaliation. LAN guest: untouched while neutral; set the guest's rank to Hostile:
the spider attacks them. `/difficulty peaceful`: the spider stays. Release it on Easy: it hunts the player again.

## 9A. Mob rules (any mob, vanilla or modded)

Two layers. Defaults are the data map `foundry_settlements:mob_rules` (entity type, `#tag` keys), shipped with
`{"minecraft:creeper": {"behaviour": "neutral"}}`; unlisted mobs are `vanilla` with every spawn on. Live overrides are
saved in `Rules.mobs` and beat the data:

```json
{ "values": { "minecraft:phantom": { "behaviour": "harmless", "spawn": { "natural": false } } } }
```

Commands (op 2, every argument required): `/foundry config mob <id> behaviour <vanilla|neutral|harmless|default>`,
`/foundry config mob <id> spawn <natural|spawner|event|all> <on|off|default>`, and `/foundry config mob <id>` prints the
resolved values. Players, colonists and Foundry raiders are refused. Hooks read an `Arc` snapshot, never the state lock.

**Spawn switch**, by `SpawnReason` group:

| Group | Reasons |
|---|---|
| `natural` | `Natural`, `ChunkGeneration` |
| `spawner` | `Spawner`, `TrialSpawner` |
| `event` | `Reinforcement`, `Patrol`, `Event`, `Structure`, `MobSummoned` and the other game-made reasons |
| never blocked | `Command`, `SpawnItemUse` (the player asked) |

Hooks, checked on `origin/main`: `potential_spawns` drops the kind from natural spawn lists (so others take the slot);
`mob_spawn_placement_check` answers `Fail` (natural, chunk generation, reinforcements, spawners);
`finalize_spawn` sets `spawn_cancelled` (patrols, raids, events and the rest). Biome modifiers
(`declare_biome_modifier`, `RemoveSpawns`) exist but are fixed at registration, so they cannot follow a live command;
packs may still use them. Mobs already in the world stay. Mobs made without `finalize_spawn` (bred, hatched, built
golems) are not blocked.

**Behaviour:**

| Value | Rule |
|---|---|
| `vanilla` | untouched |
| `neutral` | targets only a living entity that attacked **this** mob. `living_change_target` clears every other target (goal and brain mobs) |
| `harmless` | `living_change_target` clears every target; `living_incoming_damage` cancels damage whose attacking mob is harmless |

**Provoked record** (neutral): a runtime map `mob uuid -> up to 4 (attacker uuid, until)`, written by
`living_incoming_damage` for a living attacker that is not the same kind. `until` = 600 ticks **[F]** after that
attacker's last hit. An entry also ends when the attacker dies or is over 32 blocks away, or the mob is tamed or
downed. Not saved: a reload calms everyone. When it expires the current target is cleared. Allegiance (section 9) wins
for tamed mobs.

### Tests (section 9A)

Unit `animals_tests::mobrules`: data then override then `default`; reason groups; `Command` never blocked; provoked add,
expiry, cap of 4, same-kind ignored; harmless damage.
PC: `/foundry config mob minecraft:zombie spawn natural off` at night with `advance_time` on: no new zombies,
`/summon` still works. `behaviour neutral`: stand beside a zombie 30 s untouched, hit it: it attacks, and 30 s after
the last hit while out of reach it stops. `harmless`: no damage.

## 9B. Creeper as livestock **[CS]**

A creeper is an animal in Foundry: in `#foundry:tameable`, behaviour `neutral` by default (9A). It never targets,
approaches or swells at a player or colonist who has not hit it. Setting its behaviour to `vanilla` restores hunting.

| Case | Result |
|---|---|
| Wild, attacked | targets the attacker, swells, explodes: **vanilla's creeper blast** (radius 3, doubled when charged, `mobGriefing`, effect cloud), and leaves a creeper corpse |
| Dies by any damage | the **death blast**, and the body stays as its corpse |
| `generic_kill`, `out_of_world` | no blast, no corpse (admin cleanup stays safe) |
| Downed (section 2) | lies there, no blast |
| Tamed | never targets or swells, whoever hits it; flint and steel by anyone but its owner is refused; **keeps the death blast**: a hazard near the base |
| Corpse butchered or rotted away | no blast; vanilla drops (gunpowder) |

**Death blast.** Wiki: adult radius 4.9, 10 flame damage, flame sets things alight, no puddles. In `living_death`,
after the corpse state is set (or, with corpses off, before vanilla's death): `level_explode(source = the creeper,
power 2.5 (reach 5), fire = true, ExplosionInteraction::Mob)` with a registered fire damage type
`foundry_settlements:creeper_burst`. `living_incoming_damage` sets that type's amount to 6 **[F]** and ignites for 60
ticks. `entity_mob_griefing` answers false for a creeper corpse unless `creeper_death_block_damage`, so blocks stay and
fire is still placed (vanilla's keep-blocks blast; Foundry's fire system takes the flames over). Charged: power x2.
Deaths in a chain are expected; corpses are immune.

**Swell blast.** It discards the creeper without a death event, so `explosion_start` (source is a live creeper) records
position, custom name and `powered` (`entity_nbt`); the next tick `level_spawn_mob` makes the body there and applies the
corpse state. The blast itself is not cancelled. `creeper_swell_block_damage` false answers `entity_mob_griefing` false
for a live creeper.

Rules: `creeper_death_explosion` (true), `creeper_death_fire` (true), `creeper_death_block_damage` (false),
`creeper_swell_block_damage` (true).

**Tamed produce.** Wiki: wildness 0.6, handling 6, no training, body 2, 11 fuel a day, 10% revenge. The sac fills
over 24000 ticks and holds one day: **11 Volatile Oil + 2 gunpowder [F]**, scaled by the hunger stage, taken by a handler's
`Gather` or a player's empty-hand right-click. All numbers are in its data-map row.

### Tests (section 9B)

Unit `animals_tests::creeper`: case table; sac fill and hunger scaling; rule gates.
PC (superflat, away from builds): `/summon minecraft:creeper`, stand beside it 30 s: nothing. Hit it: it explodes, a
corpse remains. Kill one with percent 0 and a sword: fire around, no blocks broken, corpse lying. Rule block damage on:
a crater. Tame one, `/foundry animal product`: right-click gives Volatile Oil and gunpowder. `/kill`: no blast. Probe: a
creeper downed mid-swell (if it still blows, accept and record it).

## 9C. Volatile Oil

Item `foundry_settlements:volatile_oil` (stack 64). **Original icon**, hand-drawn 16x16 in the ART lane style
(`tools/make_volatile_oil_icon.py`, role-letter grid, 1 px darker outline, top-left light, contact sheet in `art/`): a
dented olive-green fuel can with a short spout and one amber drop. The colony sim's `fuel.png` is a look reference only
and is never copied or traced.

**Fuel.** `modify_default_components` gives it `minecraft:cooking_fuel { burn_time: 3200, speed_multiplier: 1.0 }`
(twice coal **[F]**), so furnaces, smokers, blast furnaces and any modded generator that reads furnace fuel take it.
Foundry's own consumers, from the code:

| Place | Change |
|---|---|
| `core::FUELS` (cook jobs' furnace fuel, `camp.rs`) | append, last choice |
| `heating::fuel_ticks`, `heating::REFILL_FUELS` (fireplace) | 24000 ticks, last choice |
| generators | Foundry has none; the blueprint mapping to `enderio:stirling_generator` gets it through the component |

Later rows may add uses (the wiki lists a fuel generator, shells, incendiaries and launch fuel).

**Burning and blasts** (rule `volatile_oil_explodes`, true). Wiki: flammability 200%, explodes after fire or heavy damage,
a hissing fuse of 70..150 ticks, radius 1.1 for one unit to 3.45 for a stack, leaving burning puddles.

- `fire_materials`: flammability 2.0.
- A dropped stack in fire or lava (checked every tick for tracked Volatile Oil item entities) or in an
  `explosion_detonate` entity list is taken away and starts a fuse of 28..60 ticks (x0.4) with a hiss.
- A stack burnt in a container (`fire_aftermath`'s `burn_stack`) starts the same fuse.
- Blast radius `r = 1.1 + 2.35 x sqrt((n - 1) / 63)` blocks **[F fit]**, power `r / 2`, fire, blocks only with
  `mobGriefing`; it leaves `filth` kind `fuel` puddles in the radius that catch fire.
- Items inside a furnace, chest or inventory are not set off by a nearby blast.

### Tests (section 9C)

Unit `animals_tests::volatile_oil`: radius at 1 and 64; fuel ticks; rule off. `fire_materials_tests` for flammability.
PC: smelt with it in furnace and smoker (16 items per piece); feed a fireplace; drop 64 on a fire: hiss, blast, burning
puddles.

## 10. Jade, config, commands, lang

**Jade** (after `foundry/jade-plugin` merges): one server entity provider for tameable kinds, toggle
`plugin_foundry_settlements.animal`. Lines: "Downed, wakes in N s" / "Corpse (fresh | rotting | bones)" / "Tamed: <owner>"
/ hunger stage and malnutrition / "Provoked" / order / "Trained: Obedience 3/3" / "Bonded to <name>" / wild: "Wildness N%, handling M".

**Rules** (`core/rules.rs`, `KEYS` grows by 20; per-mob rules are 9A's), changed with `/foundry config <key> [value]` (op 2):

| Key | Type, default |
|---|---|
| `animals` | bool, true (master switch: off leaves vanilla behaviour; existing states stay until they end) |
| `animal_downed` | bool, true |
| `animal_downed_seconds` | 10..3600, 120 |
| `animal_death_down_percent` | 0..100, 33 |
| `animal_low_health_down_percent` | 0..100, 15 |
| `animal_corpses` | bool, true |
| `animal_corpse_cap` | 0..1024, 128 |
| `taming` | bool, true |
| `tame_revenge_percent` | 0..500, 100 |
| `player_tame_skill` | 0..20, 8 |
| `animal_training` | bool, true |
| `animal_bonding` | bool, true |
| `tamed_undead_burn` | bool, false |
| `animal_hunger` | bool, true |
| `animal_hunger_percent` | 0..500, 100 |
| `creeper_death_explosion` | bool, true |
| `creeper_death_fire` | bool, true |
| `creeper_death_block_damage` | bool, false |
| `creeper_swell_block_damage` | bool, true |
| `volatile_oil_explodes` | bool, true |

**Commands** (all op 2, act on the nearest tameable within 8 blocks; no usage has more than one optional argument):
`/foundry animals`, `/foundry animal info|down|wake|tame|release|bond`, `/foundry animal rot <permille>`,
`/foundry animal train <trainable>`,
`/foundry animal food <permille>`, `/foundry animal product`, `/foundry config mob ...` (9A), `/foundry animal mark <tame|slaughter|none>`. Handlers run under the lock: their
hooks follow 2.2.

**Lang** (en_us and de_de; every `line!` carries its English fallback). Prefixes:
`message.foundry_settlements.animal_*`, `screen.foundry_settlements.animals_*`, `thought.foundry_settlements.*`,
`block.foundry_settlements.{butcher_table,animal_bed,feed_trough,feeding_spot}`, `item.foundry_settlements.volatile_oil`,
`death.attack.foundry_settlements.creeper_burst`, `config.jade.plugin_foundry_settlements.animal`.

| Key tail | en_us | de_de |
|---|---|---|
| work ranch | Handling | Tierpflege |
| profession | Animal Handler | Tierpfleger |
| animal_downed | Downed | Bewusstlos |
| animal_corpse | %s corpse | Kadaver: %s |
| animal_tamed | You tamed %s. | Du hast %s gezähmt. |
| animal_tame_failed | %s was not won over. | %s ließ sich nicht zähmen. |
| animal_revenge | %s turns on you! | %s geht auf dich los! |
| animal_not_yours | That is not your animal. | Das ist nicht dein Tier. |
| animal_no_carry | It will not let you carry it. | Es lässt sich nicht tragen. |
| animal_window_buttons | Open, Forget, Give to colony | Öffnen, Vergessen, Der Kolonie geben |
| animals tab / pages | Animals / Herd, Wild, Pens | Tiere / Herde, Wildtiere, Gehege |
| buttons | Tame, Train, Slaughter, Release | Zähmen, Abrichten, Schlachten, Freilassen |
| orders | Follow, Stay, Free | Folgen, Bleiben, Frei |
| trainables | Obedience, Release, Rescue, Haul | Gehorsam, Angriff, Rettung, Tragen |
| reasons | No animal bed / No butcher table | Kein Tierbett / Kein Schlachttisch |
| blocks | Butcher table / Animal bed / Feed trough / Feeding spot | Schlachttisch / Tierbett / Futtertrog / Futterplatz |
| item | Volatile Oil | Flüchtiges Öl |
| death creeper_burst | %1$s was caught in a creeper's fiery burst | %1$s geriet in den Feuerschwall eines Creepers |
| hunger stages | Fed, Hungry, Urgently hungry, Starving | Satt, Hungrig, Sehr hungrig, Am Verhungern |
| thoughts | Bonded animal's master / Not bonded animal's master / Bonded animal died / Bonded animal lost / Nuzzled | Herr des vertrauten Tiers / Nicht Herr des vertrauten Tiers / Vertrautes Tier gestorben / Vertrautes Tier verloren / Angeschmiegt |

Tests: `lang_tests` parity; `rules_tests` for each new key's range; command registration parses.

## 11. Sunrise API gaps

**None confirmed.** Checked against SDK `846e8b1944` (`surface.json`) and `origin/main`; no gap is claimed, so there is
nothing to route and no PR search was needed.

| Need | Answered by |
|---|---|
| stop AI, keep physics | `MobRef::set_ai_paused` |
| lie down (server) | `EntityRef::set_pose(Sleeping)`, `entity_size` |
| lie down (client look) | `render_living_pre`, `living_model_posed` (`FrameModelPoseEdit` on the root), `entity_type_dimensions` |
| block death, keep the mob | `living_death` cancel + `set_health` |
| real drops | `kill` + `living_drops` (`roll_death_loot` exists, unused) |
| per-type data, tags | data maps with `#tag` keys |
| filter and set targets | `living_change_target`, 10-tick driver calling `MobRef::set_target` / `set_brain_target` (no `register_goals`, which is per entity type) |
| offspring, conversion, removal | `baby_entity_spawn`, `living_conversion_pre`, `entity_leave_level` |
| keep tamed hostiles | `mob_despawn` |
| taming events | `entity_tame`, `animal_tame` |
| spawn switches | `potential_spawns`, `mob_spawn_placement_check`, `finalize_spawn` |
| creeper blasts | `explosion_start`, `entity_mob_griefing`, `LevelRef::explode`, `entity_nbt`, `level_spawn_mob` |
| fuel | `modify_default_components` (`minecraft:cooking_fuel`), `item_burn_time` |

To prove on the PC before building on it (slices A1, R2, K1, F1; if one fails, file it then, after searching sibling
hooks and open PRs): (a) the root-pose rotation of 2.3 on its probe mobs; (b) `entity_size` for the Sleeping pose widens
the click box on both sides; (c) the 10-tick `set_target` / `set_brain_target` driver holds a tamed hostile's target
against vanilla goals; (d) `mob_despawn` holds a
mob on Peaceful; (e) a keep-blocks blast with `fire` still places fire; (f) `modify_default_components` makes the
furnace take Volatile Oil. The SDK has no entity-type tag query; the design does not need one.

## 12. Proposed FEATURES rows

Format `| # | Area | Feature | Status | Evidence |`, all `Todo`. This spec owns 116-139 (137-139 free); INFESTATION owns
140-149, MOBS 150 and up.

| # | Area | Feature | Status | Evidence |
|---|---|---|---|---|
| 116 | Animals | Any mob can be made tameable by datapack: `#foundry:tameable` + `foundry_settlements:animal` data map; vanilla defaults; `/foundry config` switches | Todo | ANIMALS S0 |
| 117 | Animals | Knocked-out animals: downed roll and blunt weapons, lie on their side, recover | Todo | ANIMALS A1 |
| 118 | Animals | Dead animals stay as carryable corpses that rot (toggle) | Todo | ANIMALS A2 |
| 119 | Animals | Butchering: butcher table, cook's job, player axe; the mob's own drops | Todo | ANIMALS A3 |
| 120 | Animals | Taming by players: food, wildness, skill, revenge; Follow, Stay, Free, Release | Todo | ANIMALS T1 |
| 121 | Animals | Animal Handler: Handling column, herder huts, tame job | Todo | ANIMALS H1 |
| 122 | Animals | Handlers feed, milk, shear and collect eggs and products | Todo | ANIMALS H2 |
| 123 | Animals | Pens and areas: roping, per-pen kinds, auto-slaughter | Todo | ANIMALS H3 |
| 124 | Animals | Slaughter marks; hunters leave corpses to be butchered | Todo | ANIMALS H3 |
| 125 | Animals | Animal bed and rescue of downed animals | Todo | ANIMALS H4 |
| 126 | Animals | Training: Obedience, Release, Rescue, Haul, with decay | Todo | ANIMALS H5, H6 |
| 127 | Animals | Bonding and nuzzling thoughts | Todo | ANIMALS B1 |
| 128 | UI | Animals tab, herder hut Animals page, animal window | Todo | ANIMALS U1, U2 |
| 129 | Animals | Allegiance: tamed animals, hostile kinds included, side with their owner by the relation table | Todo | ANIMALS R1, R2 |
| 130 | Integration | Jade: downed, corpse, tamed, training and bond lines | Todo | ANIMALS J1 |
| 131 | Integration | Carry On carries downed, dead and tamed animals; public `foundry_settlements::api` | Todo | ANIMALS C1 |
| 132 | Animals | Creeper livestock: neutral until hit, death blast with fire, a body to butcher, tamed sac of Volatile Oil and gunpowder | Todo | ANIMALS K1 |
| 133 | Items | Volatile Oil: original icon, furnace and fireplace fuel, explodes when burned or blown up | Todo | ANIMALS F1, ART1 |
| 134 | Config | Mob rules: per-mob spawn switches by reason and vanilla, neutral or harmless behaviour, live | Todo | ANIMALS M1 |
| 135 | Animals | Hunger: grazing, feed troughs and feeding spots, handler feeding, starvation stages (switch, on) | Todo | ANIMALS N1 |
| 136 | Guide | `/foundry guide` pages for animals, taming, handling, feeding, mob rules and modded animals (en_us, de_de) | Todo | ANIMALS G1, G2 |

## 13. Implementation slices

**Land S0 first.** It takes every shared edit, with stubs that delegate into per-slice files, so later lanes own disjoint
files:

| Shared file | S0 puts in it |
|---|---|
| `core/jobs.rs` | every `JobKey`, `Action` and `Detail` variant |
| `core/camp.rs` | `herd`, `pens`, `troughs`; the 0.3 filter in `watch`; planning, stage execution, `permitted`, tool and job lines calling `core/animals/*`; forced-kill marking |
| `core/work.rs`, `core/events.rs` | `plan_ranching` delegating to `core/animals/ranch.rs`; `is_threat()` |
| `core/mod.rs`, `engine/world.rs` | `Creature` fields; `World` methods with defaults, each overridden in `engine/world.rs` by one call into `engine/animals/<slice>.rs` |
| `core/rules.rs` | every rule of section 10 |
| `engine/commands.rs`, `core/screens.rs`, `engine/screens.rs` | one `animal` command branch and page branch, dispatching to `engine/animals/commands.rs` stubs and `core/animals/ui_*.rs` |
| `engine/mod.rs`, `engine/state.rs`, `engine/prone.rs`, `lib.rs` | hook entry points calling `engine/animals/*`; `Deferred::Animal`; the animal box |
| lang (all keys but `guide.*`), data map, tags, `src/api.rs` | all |
| the four blocks (butcher table, animal bed, trough, spot) | registration, blockstates, placeholder models and textures, loot, recipes |

S0 also owns `engine/animals/table.rs`, `engine/animals/mod.rs`, `core/animals/mod.rs` and `animals_tests::camp`. Each
command belongs to the slice of its subject: its function body sits in that slice's engine file.

**After S0 a shared file is changed only by the slice named here**, and these merge in the order listed (each rebases
on the one before): `core/camp.rs` H1, A3, N1, H3; `core/corpses.rs` A2; `core/chores.rs` H3; `engine/carryon.rs` C1;
`engine/jade.rs`, `core/jade_view.rs` J1; `engine/guide_pages.rs` and `guide.*` lang G1, G2; block models and textures
ART1. A slice that finds another shared edit is needed adds it as its own small commit and reports it.

**Wave 1 is the core** (data, mob rules, downed, corpses and butchering, taming, handler, hunger) and builds once its
part passes review. Paths: `c/` = `core/animals/`, `e/` = `engine/animals/`. Each slice also owns its unit tests,
`core/animals/tests/<name>.rs`.

| Slice | Wave | Owns | Tests | Needs | Hours |
|---|---|---|---|---|---|
| S0 seam, flag table, camp filter | **1** | the table above | `camp`, `data` | | 16 |
| A1 PC probe, knock-outs, lying look | **1** | `c/knock.rs`, `e/downed.rs`, `e/lying_client.rs` | `knock` | S0 | 12 |
| T1 player taming, revenge, orders, offspring, conversion | **1** | `c/tame.rs`, `e/{tame,revenge}.rs` | `tame` | S0 | 9 |
| M1 mob rules | **1** | `c/mobrules.rs`, `e/mobrules.rs` | `mobrules` | S0 | 6 |
| A2 corpses, rot | **1** | `c/corpse.rs`, `e/corpse.rs`, `corpses::advance` | `corpse` | A1 | 7 |
| H1 herd, Handling, huts, Tame job | **1** | `c/{herd,jobs,ranch}.rs`, `e/herd.rs` | `jobs` | T1 | 8 |
| A3 NPC carry, butcher job | **1** | `c/butcher.rs`, `e/{carry,butcher}.rs` | `butcher` | A2, H1 | 9 |
| N1 hunger, grazing, trough, spot, feed jobs | **1** | `c/hunger.rs`, `e/hunger.rs` | `hunger` | H1, A1 | 10 |
| G1 guide pages for wave 1 | 2, first | `engine/guide_pages.rs`, `guide.*` lang | `lang_tests` | wave 1 | 3 |
| ART1 Volatile Oil icon, four blocks' models and textures | 2 | `tools/make_volatile_oil_icon.py`, `tools/make_animal_blocks.py`, assets | contact sheet | S0 | 5 |
| R1 relation table, target filter, damage | 2 | `c/allegiance.rs`, `e/allegiance.rs` | `allegiance` | T1, M1 | 8 |
| J1 Jade | 2 | `engine/jade.rs`, `core/jade_view.rs` | `jade_view` | S0, jade merge | 4 |
| H2 gather, hand-feed | 2 | `c/gather.rs`, `e/gather.rs` | `gather` | H1, N1 | 6 |
| H3 pens, rope, slaughter, hunting, forget | 2 | `c/pens.rs`, `e/pens.rs`, `chores.rs` hunt lines | `pens` | H1, A2 | 9 |
| H5 training, decay | 2 | `c/train.rs`, `e/train.rs` | `train`, `decay` | H1 | 5 |
| B1 bonding, nuzzling | 2 | `c/bond.rs`, `e/bond.rs` | `bond` | H1 | 4 |
| C1 Carry On | 2 | `engine/carryon.rs`, `c/carried.rs` | `carried` | A2, T1, carryon merge | 5 |
| U1 Animals tab | 2 | `c/ui_tab.rs` | `ui_tab` | H1 | 9 |
| F1 Volatile Oil item, fuel, blasts | 2 | `c/volatile_oil.rs`, `e/volatile_oil.rs` | `volatile_oil` | S0 | 5 |
| R2 hostile taming, 10-tick target driver (`set_target`/`set_brain_target`), despawn, guarding | 3 | `e/goals.rs` | PC section 9 | R1, A1 | 6 |
| H4 animal bed, rescue | 3 | `c/rescue.rs`, `e/rescue.rs` | `rescue` | A3 | 4 |
| U2 hut page, animal window and its gestures | 3 | `c/ui_animal.rs`, `e/window.rs` | `ui_animal` | U1, T1 | 7 |
| K1 creeper livestock | 3 | `c/creeper.rs`, `e/creeper.rs` | `creeper` | A2, M1, H2, F1 | 7 |
| H6 trained behaviours | 4 | `e/trained.rs` | `trained` | H5, R2, A3 | 8 |
| G2 guide pages for waves 2-4 | 4, last | `engine/guide_pages.rs`, `guide.*` lang | `lang_tests` | all | 2 |

Order inside wave 1: S0; then A1, T1, M1; then A2, H1; then A3, N1. Until ART1 the blocks use S0's placeholders.
Wave 1 is not handed to players without G1. Owner requirement 1 (carrying) is met when C1 lands; until then the Carry
On branch must not be released with animals on.

**Guide pages** (`/foundry guide`, five short lines at most each, en_us and de_de). G1: `animals` (knock-outs,
corpses), `taming`, `butchering`, `handler`, `feeding`, `mobrules`, `modded` (the three steps of 1.4 in short). G2:
`pens`, `training`, `allies`, `volatile_oil`.

**Estimate:** slices 174 worker-hours (wave 1: 77); with review rounds and merge fixes (+25%) **about 218
worker-hours** (wave 1: about 96).
**PC: about 27 PC-hours** (wave 1: about 11; A1 probe 3, slice runs of about 1 h, one full integration pass 1.5; the LAN
and Carry On runs are inside their slices).

## 14. Owner decisions (2026-12-07; no open decisions)

1. Carry On: Foundry keeps answering through its own pickup listener; the public API is still published (8).
2. Animal hunger: the colony sim hunger, switch on by default (5A).
3. The Ranch column is renamed Handling (5.1).
4. Shipped hostile tameables: spiders and zombies, only when downed; the list may change (1.3).
5. Tamed undead do not burn; a rule restores burning (9.3).
6. The creeper is a neutral animal and the colony's fuel animal; its fuel, named Volatile Oil; live mob rules (9A-9C).
7. No borrowed name anywhere a player sees it (Naming).

## 15. Extension: further mob groups

The mob groups the owner adopted are specified in `specs/MOBS.md` (rows 150 and up) and `specs/INFESTATION.md` (rows
140-149). Each group becomes new rows and slices after this spec's last wave, built on these systems: a data-map row,
a tag entry, a mob rule, and code only for behaviour data cannot express.

## 16. Review response

Answers to the spec review (`182af988`). It read `e2601f56`; later amendments had added mob rules, hunger,
the creeper and Volatile Oil.

| # | Level | Answer |
|---|---|---|
| 1 | blocker | Fixed. Client root-pose rotation (2.3), camel sits, A1 PC probe, A1 7 -> 12 h. No SDK gap |
| 2 | blocker | Fixed. The listener refuses wild standing animals, in and outside the data map; creative and op stated (8.2); PC case |
| 3 | blocker | Fixed. Flag table (0.2), `Creature` fields and per-list filter, water categories, data-driven `woolly` and `breed_food` (0.3); S0 with tests |
| 4 | major | Fixed (revised in round 2, C). 10-tick `set_target` / `set_brain_target` driver + `living_change_target`, no `register_goals` and no goal removal, so datapack mobs are covered and release needs no rebuild (9.3, 11, R2) |
| 5 | major | Fixed. Hit hooks only read the table or queue an id (2.2) |
| 6 | major | Fixed. Blunt is a player's or colonist's direct melee hit (2.1) |
| 7 | major | Fixed. `min_handling` gates colonists only; default skill stays 8. Section 9 test tames by command, section 4 revenge by a test pack |
| 8 | major | Fixed. State lives in `AnimalData`, `HerdAnimal` caches it; player animals: orders and bonding, no training; player-side faction stance (0.2, 4.3, 9.1) |
| 9 | major | Fixed. No owner UUID is written; vanilla pets stay the player's until given to the colony; `merge_nbt` check in the A1 probe (4.3) |
| 10 | major | Fixed. Plain empty-hand click, a stick for rideable ones, the Herd row's Open button (7) |
| 11 | major | Fixed. (a) conversion veto; (b) born tame; (c) pasture animals stay wild and served; (d) "Away" with Forget, Carry On discard (0.3, 4.1, 5.7) |
| 12 | major | Fixed. S0 takes every shared file as stubs; per-slice files with tests; later shared edits have a named owner and merge order; ART1 covers the blocks (13) |
| 13 | major | Fixed. Slices G1 and G2, row 136 (13) |
| 14 | minor | Fixed. `&dyn Host`, `^0.1`, `is_tamed` false for a corpse (8.1). The dependency-cycle note stands |
| 15 | minor | Fixed. The tag entry is `{}`, defaults apply at read time (1.1). The food names it quoted are already real ids or tags in 1.3: moot |
| 16 | minor | Fixed. Player butchering gives experience and player-only drops, colonists neither; Cook only; no burning when downed or dead; lava destroys a corpse; in-tick death in the A1 probe; research gates stated |
| 17 | minor | Fixed. Sheep test sets both percents to 0; section 9 runs on Easy with the player protected; who drives Carry On is named; PC cases for 2, 3 (`animals_tests::camp`) and 11 |

The review's estimate (170-185 h) was for the smaller draft; section 13 now says about 218 h with the amendments.
