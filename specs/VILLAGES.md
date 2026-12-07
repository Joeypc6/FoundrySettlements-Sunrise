# VILLAGES: no vanilla villages, Foundry's people instead

Owner decision: **no vanilla villages**. Villagers, wandering traders and villages are removed and replaced with
Foundry's colonists (Sims) and settlements. Public default: removed.

Marks: **[F]** = Foundry choice made in this spec. SDK facts read at Sunrise `846e8b1944` (the pin).

## 0. Target design

### 0.1 What already exists and is reused

| Need | Existing piece |
|---|---|
| Colonist entity | `foundry_settlements:colonist` (`engine/mod.rs:66`), a data entity on the **villager template**, given the nitwit profession and persistence in `colonist_joined` (`engine/mod.rs:134`) |
| People who are not colonists yet | `core/events.rs` `Guest` / `Role`, `join_guest`, `/foundry hire` |
| Traders | `core/traders.rs` `Caravan`, `begin_caravan` (RC2), the trade window `core/ui/trade.rs` |
| Settlements | abandoned colonies (W1, `engine/townhall.rs:435` claim) and faction colonies and camps (`core/sites.rs`, FACTIONS-EVO 5) |
| Raids | RAIDS.md: colonies are the targets already |
| Config | `core/rules.rs` `KEYS`, `/foundry config <key:word> [value:word]` (op 2) |

### 0.2 Three rules that the whole spec follows

1. **Match entity ids, never templates.** Every hook below matches the exact ids `minecraft:villager`,
   `minecraft:wandering_trader`, `minecraft:zombie_villager`. The colonist is a villager underneath and must never be
   blocked or converted.
2. **One place decides.** `core/village_rules.rs` holds the pure decisions; hooks only ask it:
   `spawn(kind, reason, mode) -> Allow | Block` for `finalize_spawn`, and
   `drain(mode, convert, kind, from_disk, from_cure, baby_now) -> Hold | Keep | Discard | Convert` for the queue of 2.2.
3. **Nothing is decided before the world's rules are read.** Rules are saved state, read in the first overworld
   `level_tick` (`engine/mod.rs:214`, `state::load`, which may retry on later ticks), and entities can join before that.
   - `engine/villages.rs` keeps `MODE` = `Unknown | Removed | Vanilla` and `CONVERT` in atomics (`finalize_spawn` is
     read-only, runs on replayed ticks and cannot read state).
   - `server_stopped` calls `villages::reset()`: `Unknown`, queue and cure notes empty. A world never inherits the
     previous world's rules.
   - Each overworld tick with `state.loaded`, `villages::sync` sets the atomics from `state.rules`. It runs **before**
     the no-camp early return and save block. A `/foundry config` change is picked up on the next tick, so no command
     code changes.
   - While `Unknown`: `finalize_spawn` allows everything, joins are queued, the queue holds. Nothing is blocked,
     discarded or converted.

### 0.3 Config

| Key | Default | Meaning |
|---|---|---|
| `villages.vanilla` | `false` | `true` gives vanilla back: no blocking, no conversion, the two gamerules restored, the world datapack of 1.4 written |
| `villages.convert` | `true` | Turn existing and commanded villagers and traders into Sims. `false` leaves the ones already there alone; new spawns stay blocked |

Both go through the existing `/foundry config` (op 2). No new usage string, so no command gains a second optional
argument. Colonist protections (3.4 lightning, 5 infection and recorded cures) apply whatever the keys say.

## 1. Worldgen

### 1.1 Override (SDK checked: works, no gap)

**Corrected by V1:** the paragraph below is wrong about packaging. The packager refuses the file: "data/minecraft/worldgen/structure_set/villages.json: a mod adds files in its own namespaces (data/foundry_settlements/ and those listed in namespaces), to vanilla and convention (c, neoforge) tags, to vanilla's atlases, or to declared shared resource paths", and `minecraft` cannot be listed in `namespaces`. So the same JSON ships in `data/foundry_settlements/datapacks/no_villages/`, a required, hidden, bottom-position data pack added by `add_pack_finders`. It also applies to worlds made before Foundry was added (a required pack joins every selection; new chunks only), and world data packs stay above it.

A mod file under `data/<ns>/worldgen/structure_set/` is written into the base bundle with `doc.set(id, text)`
(`sunrise-sim/src/mod_content/load_conditions.rs:551-558`); only **biomes** refuse the `minecraft` namespace
(`mod_content.rs` `worldgen_entry`). So `data/minecraft/worldgen/structure_set/villages.json` replaces vanilla's:

```json
{
  "structures": [],
  "placement": { "type": "minecraft:random_spread", "salt": 10387312, "spacing": 34, "separation": 8 }
}
```

- The placement block is vanilla's, unchanged: `pillager_outposts` has an `exclusion_zone` on `minecraft:villages`, so
  outposts stay where a seed puts them today. **[F]**
- The loader accepts an empty list (`sunrise-world/src/worldgen/structure/start.rs`, the `structures` loop). Whether
  generation and `/locate` are happy with it is the first PC check. If it is not, that is a Missing APIs report, not a
  reason to add a stand-in structure.
- Village variants include the zombie villages, so those go too. Igloo basements keep their villager and zombie
  villager; section 3 handles the villager when it joins.

### 1.2 Existing village buildings

Already generated villages stay as ruins: blocks, beds, bells and job sites are untouched. **No ruin marker is
built [F]**: placing a town hall already claims such a place, and the people there are adopted (4.2).

### 1.3 Foundry settlements take the village spots

A new seed set `foundry_settlements:settlement` **[F]**: `random_spread`, spacing 50, separation 20, new salt
`1_229_911_377`, structures = the `empty_colony` set's colony structures (their biome tags still decide), with
`"sunrise:exclusion_zone"` against `foundry_settlements:empty_colony` and the camp sets (6 chunks).

- `core/sites.rs`: append `SeedSet { name: "settlement", .. }` as **index 5**. Indexes 0..4 never move, so saved
  `SiteKey::Seed` values stay valid. `owner()` treats `settlement` exactly like `empty_colony` (inhabited roll, same
  faction weights). `map::probe` already confirms what really stands there.
- **Structure tag** `data/foundry_settlements/tags/worldgen/structure/settlement.json`, listing the same structures as
  the `empty_colony` tag. `map::probe` (`engine/map.rs:52`) asks for `#foundry_settlements:<set.name>`; without the file
  no settlement is ever inhabited or mapped.
- The existing sets keep their numbers: changing them would move faction colonies in existing worlds.
- New chunks only.

### 1.4 `villages.vanilla = true`

A mod datapack file cannot follow a runtime rule, and no structure-start veto hook exists. A **world** datapack sits
over mod data, so turning the rule on writes `<world>/datapacks/foundry_vanilla_villages/` (`pack.mcmeta` plus the
vanilla `villages.json`) through `world_dir`; turning it off removes that folder. `engine/village_extras.rs` does this when the mode changes (the tick, like
2.3), not the command. The reply says it applies after the
world is reopened, and only to new chunks. The guide page adds: chunks made when the world was created, the spawn area
included, stay without villages. A write error puts the rule
back and tells ops `villages_pack_failed`.

### Tests (section 1)

Unit (`tests/villages_data.rs`, new):
- the override has `structures == []` and the exact vanilla placement;
- the datapack's `villages.json` lists the five vanilla villages with the same placement;
- `sites::SETS[0..5]` are byte-for-byte what they were; index 5 matches `settlement`'s JSON;
- `owner` gives the same answer for `settlement` and `empty_colony` inputs with the same roll;
- every name in `sites::SETS` has a structure tag, and the tag lists every structure of that set.

PC (fresh profile and world, default config, creative, op):
1. `/locate structure minecraft:village_plains` and `/locate structure #minecraft:village` both fail. **First check of
   V1: it proves the mod file wins over vanilla.**
2. `/locate structure minecraft:pillager_outpost` still answers.
3. `/locate structure #foundry_settlements:empty_colony`, then `/foundry debug sites`: a `settlement` line; teleport
   and screenshot it. Repeat until one settlement is inhabited: it shows its faction (this proves the tag probe).
4. `/foundry config villages.vanilla true`, reopen the world, `/locate structure #minecraft:village` answers (proves
   Sunrise enables the new world pack). Set `false`, reopen: fails again.

## 2. Spawns

### 2.1 By source (`finalize_spawn`, mode `Removed`)

For `minecraft:villager` and `minecraft:wandering_trader`:

| `SpawnReason` | Answer | Why |
|---|---|---|
| Natural, ChunkGeneration, Spawner, TrialSpawner, Event, MobSummoned, Triggered, Structure, Reinforcement, Jockey, Patrol, Breeding | `spawn_cancelled` | the game making a villager. Villager births do **not** come this way (2.2) |
| SpawnItemUse, Dispenser (egg) | `spawn_cancelled` | the egg only exists to make a vanilla villager; Sims come from `/foundry recruit` |
| Command | allow, then convert on join (section 3) | an op asked for a person: they get one, as a Sim. It also lets tests make a legacy villager |
| Conversion (a cure) | allow, note the position, then convert on join | the cure must produce someone (section 5); the note keeps a cured **baby** from being discarded as a newborn |
| Load, DimensionTravel, Bucket | allow | not a new villager; the join rules of section 3 apply |

`mob_spawn_checks` is not needed: neither type is in a biome's spawn list.

### 2.2 The join queue, and births

`entity_join_level` is the catch-all: `/summon` with NBT, structure mobs, saves and **births**. In every mode but
`Vanilla`, for `minecraft:villager` and `minecraft:wandering_trader` the hook **only queues**
`{ uuid, dimension, kind, from_disk: loaded_from_disk }`. It reads no age, spawns nothing and never sets `canceled`.

- The queue is a map by UUID with **no cap** (`state::defer` drops entries after 256, so it is not used).
- `villages::drain(host, level)` runs from `engine::level_tick` for **every** level, before the overworld-only return,
  and takes that level's entries. It holds no state lock while it acts.
- An entry whose entity `entity_by_uuid` cannot find yet stays queued.
- V1 acts on `Hold`, `Keep` and `Discard`; `Convert` calls an empty function until V3 (section 3).

**Births.** Colonists run the villager brain, and vanilla's `villager_birth` (Sunrise
`game/mobs/villagers.rs`) calls `spawn_mob_raw("minecraft:villager")`, which skips `finalize_spawn`, and sets
`age = -24000` only **after** the spawn returns. At join the newborn reads as an adult. So the age is read at the drain
(`living_baby`):

| At the drain, mode `Removed` | Answer |
|---|---|
| baby, `from_disk == false`, no cure note | `Discard` (also with `villages.convert = false`), trace "villages: newborn removed" |
| baby from disk, or with a cure note | as an adult |
| adult, `convert = true` | `Convert` |
| adult, `convert = false` | `Keep` |

Without this rule colonists would breed free recruits.

### 2.3 Wandering traders and raids: the two gamerules

`villages::sync` (0.2 rule 3) owns `minecraft:spawn_wandering_traders` and `minecraft:raids` (section 4). Nothing is
set at `level_load`.

- New field `state.villages: VillageRules { traders_before: Option<bool>, raids_before: Option<bool> }`
  (`core/village_rules.rs`), saved under its own key in `engine/state.rs`. Every change sets `state.dirty`, or a world
  with no camp never saves it.
- Mode `Removed`: if a backup is `None`, store `host.game_rule(id)`; then set the rule `false`
  (`host.commands().run_command("gamerule ..")`).
- Mode `Vanilla`: if a backup is `Some`, restore it and clear it. With no backup the rule is left alone.
- Decide under the state lock, run the commands after releasing it.

No spawner editing. Foundry's caravans (RC2) are the only traders.

### 2.4 Zombie villagers, golems, cats

- Natural zombie villagers keep spawning: they are what a cured stranger comes from (section 5). Their look and name
  are MOBS.md / INFESTATION.md's.
- **Iron golems.** MOBS 9.1 decides that colonists never summon golems. V1 added a `finalize_spawn` cancel for
  `minecraft:iron_golem` of reason `MobSummoned` in mode `Removed`, **but** a villager-summoned iron golem fires neither
  `finalize_spawn` nor `mob_spawn_placement_check` (Sunrise #8301, filed 2026-12-07); only `entity_join_level` fires,
  without a spawn reason.
  - **Stopgap** (mode `Removed`; off with `villages.vanilla true`): at `entity_join_level`, cancel only
    `minecraft:iron_golem` entities that are **not** player-created (vanilla's `PlayerCreated` flag is false) **and**
    inside a colony claim with a colonist within 16 blocks. Spawn-egg and `/summon` golems inside a claim near a
    colonist have `PlayerCreated:0b` and are caught by this stopgap too.
  - **Full fix** waits on Sunrise #8301 (firing `finalize_spawn` with `MobSummoned`, after which `finalize_spawn` handles
    it without touching spawn eggs or `/summon`).
  - The MOBS golem slice (G1) relies on this and adds no second cancel. With `villages.vanilla true` the cancel is
    **off** [F]: vanilla villagers keep their golems.
- **Cats.** MOBS section 2 wants colonies to attract stray cats under the cat's mob rules. Whether vanilla's cat spawner
  counts colonist beds is checked in PC testing; if it does not, MOBS slice P2 spawns them. This spec builds nothing for
  cats.

### Tests (section 2)

Unit `village_rules`:
- `spawn`: every `SpawnReason` x three villager ids x three modes; `foundry_settlements:colonist` is always Allow;
  `Vanilla` and `Unknown` are always Allow;
- `drain`: **not a baby at join, baby at drain** is `Discard`; a baby from disk or with a cure note is not; every input
  is `Hold` while `Unknown` and `Keep` in `Vanilla`;
- golem: join stopgap cancels only non-player-created golems inside a claim with a colonist within 16 blocks in `Removed`
  (player-created, outside a claim, no colonist within 16, or `Vanilla` allowed); `finalize_spawn` `MobSummoned` cancel
  stays in place for Sunrise #8301;
- gamerules: backup taken once; a player's own `false` stays `false` after switching to vanilla; save round trip of
  `state.villages` with no camp;
- `reset()` returns to `Unknown` with an empty queue.

PC:
1. `/gamerule spawn_wandering_traders` and `/gamerule raids` answer `false`.
2. Use a villager spawn egg on the ground, then `/execute if entity @e[type=minecraft:villager]` fails. Record whether
   the egg is consumed.
3. `/setblock ~2 ~ ~ minecraft:spawner{SpawnData:{entity:{id:"minecraft:villager"}}}`, wait 60 s: no villager.
4. Two colonists, **four** beds under cover, drop 64 bread at them, `/tick sprint` through up to three days. Pass
   needs an **actual birth attempt** (hearts, or `/foundry debug` shows "villages: newborn removed") and then no
   `minecraft:villager` and no extra colonist. No attempt seen: record "not proven in game" and rely on the unit test.
5. `/foundry recruit` still works (the colonist is not blocked).
6. `/foundry config villages.vanilla true`, save, quit, reopen: the egg of step 2 makes a villager, which stays, and
   `/gamerule raids` is back to `true`.
7. Record whether a cat appears at the colonist beds over three nights (hand the result to MOBS).

## 3. Existing worlds: conversion

The queue of 2.2 gives V3 its `Convert` answers: every villager or wandering trader that joined any level, from disk or
fresh, while mode is `Removed` and `convert = true`. V3 converts at most **4 per tick**; the rest stay queued. Nothing
is spawned inside the join hook (that re-enters, as `raid_world::joined` notes).

### 3.1 The swap

1. Read position and name; profession, level, `Age` and `Inventory` from `ServerHost::entity_nbt`; babyhood from
   `living_baby`.
2. Spawn the colonist at the same spot (`SpawnReason::Event`), `colonist_joined`, set the name.
3. Only after the spawn succeeded, drop the inventory and discard the old entity. A failed spawn leaves the old one
   and retries on its next join.
4. Record a **stray**.

Name: the custom name if there is one, else a Foundry name picked from the old UUID (same name on a re-run).

```rust
// core/strays.rs, saved in Foundry state (engine/state.rs); every change sets `state.dirty`
struct Stray { uuid: u128, name: String, what: StrayKind, dimension: String }
enum StrayKind { Settler { skill: Work, level: u32 }, Trader }
```

Profession to skill **[F]**: farmer Farm; fisherman Fish; shepherd Ranch; fletcher Hunt; librarian and cartographer
Research; cleric Doctor; armorer, toolsmith, weaponsmith Smith; butcher Cook; leatherworker Tailor; mason Art; none and
nitwit: from the UUID. Skill level = twice the villager level (2..10).

Trades, gossip and reputation are lost, and a converted villager stays converted: the old NBT is not kept [F] (no
restore is planned). The first conversion in a world tells ops both (`villagers_converted`).

**Trader llamas** of a converted trader are not converted. Vanilla drops a leash whose holder is gone, and they despawn
on vanilla's own timer unless a player leashes them. No new ones spawn (2.3). V3's PC run checks the leash; if it stays,
V3 runs `data remove entity <llama> leash`.

### 3.2 Strays

A stray is an ordinary persistent colonist entity in no camp. It wanders. Right-click: "%s has no home. Found a colony
here and they will join it." A stray that dies is removed from the list.

### 3.3 Adoption

`core::strays::adopt(strays, camps, world, now)` runs from the engine's overworld tick every `traders::SCAN` ticks. It
is **not** inside `Camp::trade_tick`, which returns early when `colonists.iter().all(..)` is true, as it is for a camp
with nobody in it: a newly founded or claimed hall must adopt. Loaded overworld strays are offered to camps; each moves
exactly once:

- **Settler** inside a camp's claim: becomes `Guest` with the new `Role::Settler { skill, level }`: counts against
  nothing until hired, hire is free.
- **Trader** within 128 blocks of a camp **that has a colonist** (the caravan only steps then): with no caravan there,
  becomes the lead of a new `Bulk` caravan (that entity, that name; normal offers, escorts and one-day stay); with a
  caravan there, joins it as `Role::Escort`.

Founding or claiming a town hall among strays adopts them on the next scan.

**Guests that never leave** (`Role::Settler`, and `Role::Cured` of section 5): `guest_step` exempts both from the
`g.missing >= 60` drop and from `leaves`, or a settler would vanish after a minute out of loaded range.

**Hiring.** New `Role::hire_fee() -> Option<u32>` (`Hireable` its fee, `Settler` and `Cured` 0), used at every site
that today names `Role::Hireable`; all belong to V4: `/foundry trade`'s gate (`engine/commands.rs:2048`),
`/foundry hire` (`commands.rs:2063-2069`), `Act::Hire` (`core/traders.rs:702`), the trade window's visitor rows
(`core/ui/trade.rs:103`) and the stock read (`core/traders.rs:454`).

### 3.4 Colonist protection

`living_conversion_pre` for the colonist id with outcome `minecraft:witch` (lightning) is cancelled, always.

### 3.5 Guests list size

A converted trading hall can produce hundreds of settlers. The visitor rows of the trade window must page or scroll; no
cap, because deleting people is worse than a long list.

### Tests (section 3)

Unit: profession map covers all 15 professions; name is stable per UUID; adoption inside, outside and between two
claims (nearest wins); a settler never expires; a trader becomes lead or escort; save round trip; `convert = false`
queues nothing; **a settler unloaded for 600 scans is still listed**; **a camp with no colonist adopts a settler and
can hire them**; strays and their removal survive a save round trip in a world with no camp.

PC (flat world, a camp founded):
1. `/summon minecraft:villager ~3 ~ ~ {CustomName:"Bob",VillagerData:{profession:"minecraft:librarian",level:3,type:"minecraft:plains"}}`
   then `/execute if entity @e[type=minecraft:villager]` fails; screenshot the Sim named Bob; `/foundry guests` lists
   Bob; `/foundry hire` hires Bob.
2. `/summon minecraft:wandering_trader ~3 ~ ~`: "A caravan came", `/foundry trade` opens the trade window (screenshot).
3. `/foundry config villages.convert false`, summon a villager: it stays. Set `true`, save, quit, reopen: converted
   (the from-disk path).
4. Same summon 500 blocks from any camp: a stray; right-click shows the line; found a camp there, with **nobody in
   it**: adopted. Walk 500 blocks away for two minutes, come back: `/foundry guests` still lists them; `/foundry hire`.
5. `/summon minecraft:villager ~3 ~ ~ {Age:-24000}`: nothing appears.
6. `/summon minecraft:lightning_bolt` on a colonist: still a colonist.
7. `/foundry config villages.vanilla true`, summon a villager, save, quit, reopen: **still a villager** (the rules are
   read before anything is decided).
8. In the Nether, `/summon minecraft:villager ~3 ~ ~`: converted there (a Sim, listed as a stray).

## 4. Vanilla systems that depend on villagers

| System | Decision (`vanilla = false`) |
|---|---|
| Trading screen | Gone with villagers (colonists are nitwits, no offers). Foundry's drawn trade window (`/foundry trade`) replaces it |
| Pillager raids (Bad Omen, Raid Omen) | Gamerule `raids` set `false`, saved and restored like 2.3. Bad Omen still turns into Trial Omen. RAIDS targets colonies |
| Zombie sieges | `village_siege` hook: `canceled = true`. Needed because colonist beds can read as a village |
| Hero of the Village (effect) | Unobtainable without raids; left in the game for commands. A colony that wins a Foundry raid already has its goodwill rows (RAIDS) |
| Advancement "Hero of the Village" | Granted to the colony's online members on a Foundry raid victory **[F]** (`advancement grant <player> only minecraft:adventure/hero_of_the_village`) |
| Advancement "What a Deal!" | Granted on a player's first Foundry trade **[F]** (`.. only minecraft:adventure/trade`) |
| Advancement "Star Trader" | Unobtainable. Documented |
| Advancement "Surge Protector" | Needs a `minecraft:villager`. Unobtainable. Documented |
| Globe banner pattern (cartographer only) | The exotic caravan sells it, 16 emeralds [F] |
| Wandering trader llamas | 3.1 |
| Other villager-only items | The 26.3 trade tables were checked by hand for items with no loot, drop or recipe source: bell, globe banner pattern and explorer maps are the ones found (chainmail still drops from mobs) |
| Advancement "Zombie Doctor" | Unchanged: vanilla triggers it before the conversion |
| Pillager patrols, outposts, captains | Unchanged (not villager systems) |
| Bells | Vanilla has **no bell recipe**, and village chests and villager trades were the main sources. Foundry blueprints place bells (`townhall4/5`, `school3-5`, `university5`), so Foundry adds one [F]: `data/foundry_settlements/recipe/bell.json`, shaped ` S ` / `GGG` / `G G` (stick, gold ingots). Ring and reveal raiders unchanged |
| Job-site blocks | Unchanged as blocks and workstations; they give no job. Table below |
| Beds, doors | Unchanged |
| Villager breeding | Gone (2.2) |
| Gossip, reputation, discounts | Gone. Foundry goodwill is the equivalent |
| Villager farming, food sharing | Gone. The Farm job replaces it |
| Iron golem summoning | 2.4 (join stopgap; full fix waits on Sunrise #8301) and MOBS 9.1 |
| Village cats, cat spawner | 2.4 and MOBS 2 |
| Cure and infection | Section 5 |
| Village loot chests | No new ones |
| Enchanted books (Mending), explorer maps sold by villagers | Books: the exotic caravan sells one random level-I..max enchanted book **[F]**, Mending included, 32 emeralds. Stockpile moves are by item id only (`rt.trade.moves`), so V4 delivers this stack with its enchantment through `engine/world.rs`. Explorer maps (ocean, woodland, trial): **left out for now** (owner) |
| Emeralds | Still from ore and loot; caravans buy colony goods for them |

Job sites to huts (for the guide page; no block behaves differently):

| Block | Hut | Block | Hut |
|---|---|---|---|
| composter | Composter | grindstone | Blacksmith |
| barrel | Warehouse / Fisher | smithing table | Blacksmith |
| smoker | Cookery | blast furnace | Smeltery |
| lectern | Library | stonecutter | Stonemason |
| cartography table | University | loom | Tailor / Dyer |
| brewing stand | Alchemist | cauldron | Tailor |
| fletching table | Fletcher | | |

### Tests (section 4)

Unit: `village_siege` decision (gamerule tests are in section 2); the bell recipe loads; an `Act::Hire` is not a "first
trade".

PC:
1. `/gamerule raids` answers `false`; `/effect give @p minecraft:bad_omen 60` inside a camp with beds: no raid bar.
2. `/foundry caravan exotic`, `/foundry trade`: an enchanted book row; buy it; "What a Deal!" toast. The book is enchanted.
3. `/foundry raid`, win it: "Hero of the Village" toast.
4. Craft a bell.

## 5. Infection and cure

Contract with MOBS.md (doctor cures) and INFESTATION.md (zombies): **the entity is `minecraft:zombie_villager`**, so the
golden apple cure and its timers work unchanged. Foundry owns the person inside it. **[F]**

### 5.1 Infection is Foundry's own

Vanilla can never do it: a colonist's lethal hits are clamped to 1 health (`colonist_damage`) and its `living_death` is
cancelled while the body lives (`colonist_death_vetoed`), so `zombie_killed` never sees a colonist. Only the body ends
a colonist, through `entity.kill()`.

- **The bite.** New `Colonist.bitten: Option<u64>` (`serde(default)`), set and cleared **only in `Camp::attacked`**
  (`core/camp.rs`), the hurt-event path that knows the attacker: `living_damage_post` -> `note_hurt` -> the
  `state.hurts` loop in `engine::level_tick` -> `attacked`. It gains the loop's `amount`; `by` is the attacker's entity
  type, or the damage type id when there is none. Amount above 0 and `by` one of `minecraft:zombie`, `minecraft:husk`,
  `minecraft:drowned`, `minecraft:zombie_villager`: `bitten = now`. Amount above 0 and anything else: **cleared**.
  Amount 0 (a dodge): unchanged. The loop runs before `camp.tick`, so the bite is there when the same blow kills.
  `apply_hits` does not touch it: in game its input is a health poll with `generic` damage and no attacker
  (`engine/world.rs:974`).
- **Which death counts.** Every death through `Camp::kill_with` (destroyed vital part, blood loss, wound infection, the
  downed roll) of a non-prisoner bitten within 24 000 ticks. Cold and heat deaths (the other `w.kill` site) do not.
- **The roll** in `kill_with`, from `body_rng`: `difficulty_id()` hard always, normal 50%, easy and peaceful never. A
  win puts the id in `rt.turning` before `w.kill`.
- **At `apply_death`** (`engine/mod.rs`), a turning colonist gets no corpse, memorial, body parts or mourning.
  `core::infected::turn` takes the whole `Colonist` off the roster (with `raid_lost`) into `Camp.infected`
  (`Vec<Infected { colonist, stage, dimension, pos, gear_key }>`, saved with the camp; `stage` is `Turning`,
  `Zombie(uuid)` or `Cured(guest_uuid)`, and a new record is `Turning`). Worn and held gear
  is stored as a corpse's gear is (`engine/graves.rs`); carried cargo drops as at any death. The camp hears
  "%s was infected."
- **The zombie.** `village_infect::tick` spawns one for each `Turning` record, and for no other stage, outside the
  state lock (`SpawnReason::Event`), names it, sets persistence and moves the record to `Zombie(uuid)`. A failed spawn
  is retried, also after a reload.
  While the zombie is loaded the record's `pos` follows it.
- No win means the ordinary corpse. Unprotected people (guests, strays) are left to vanilla: a zombie villager with no
  record. Raiders' kills still raise nothing (`raiders::risen`, unchanged).

### 5.2 The zombie dies

`living_death` of a recorded zombie or of a `Cured` guest (not mere removal): put the stored colonist back on the
roster and run the ordinary `apply_death` at that spot with the stored gear. The cause is `colonist_zombie_died` for a
zombie and the death's own for a guest, whose guest entry is removed here (no second guest message). So corpse, memorial
and mourning are the existing ones. While the difficulty is peaceful (which removes the zombie without a death), every
`Turning` and `Zombie` record is closed the same way; `Cured` records are left alone. A deleted camp takes its records
with it; the zombie stays an ordinary zombie villager.

### 5.3 Cure

Two ways: vanilla (weakness + golden apple), and the doctor of MOBS 6.2, which makes no villager and calls
`cured(zombie_uuid)`. For a recorded colonist, VILLAGES discards the zombie itself only after the `Role::Cured` guest
has spawned (below); MOBS D2 discards the mob only when `cured` finds no record (a wild zombie villager).

- Vanilla cure: `village_infect` notes the `Conversion` villager in `finalize_spawn` and takes its join in **every
  mode** and acts in its tick; a `Zombie` record matches when its zombie is gone and its `pos` is within 2 blocks. It
  then discards the villager, removes it from V1's queue (`villages::forget(uuid)`) and runs the same restore as `cured`.
- **Tick order**: `village_infect::tick` runs from `engine::level_tick` for every level, ahead of the overworld-only
  return and **before** `villages::drain`, or the drain converts the vanilla-cured villager into a settler first.
- **Restore**: spawn the colonist entity there as a `Role::Cured` guest of its camp. It never leaves, walks to the town
  hall if outside the claim, and is hired free with the same `ColonistId`, name, skills, traits, bonds and gear. The
  body loses all injuries, blood loss and wound infection and gets destroyed vital parts back; missing limbs and
  bionics stay.
- **Record after the cure**: the guest spawns first; then the record moves to `Cured(guest_uuid)`, still holding the
  `Colonist` and `gear_key`, and only then is the villager or zombie discarded (a failed spawn keeps both and is
  retried). `cured` accepts only a `Zombie` record. Hiring consumes the record: `join_guest` restores the stored
  colonist under the guest's UUID and builds no new one; at the camp cap the record and guest stay.

| Cured one | Cure | Inside a claim | Outside any claim |
|---|---|---|---|
| recorded | either, any config | `Role::Cured` guest of **its own** camp | the same; walks home |
| wild | doctor | `Role::Wanderer` (MOBS 6.2: joins when a bed is free, else up to 3 days) | the doctor only works in a claim |
| wild | vanilla, `vanilla = false`, `convert = true` | converted (section 3), adopted as a settler (3.3) | stray settler (3.2) |
| wild | vanilla, `convert = false` or `vanilla = true` | stays a vanilla villager | stays a vanilla villager |

MOBS 6.2 matches this table (`Role::Wanderer` for a wild one). MOBS/INFESTATION
may add other ways to infect; they call `core::infected::turn` and add nothing else.

### Tests (section 5)

Unit (`core/tests/infected_tests.rs`), **starting from a zombie's hit on a protected colonist**. As in game, each blow
is `attacked(.., "minecraft:zombie", ..)` plus its damage as a `generic` `Hit` with no attacker:
- zombie hits until the body dies on hard: no corpse, one record; the entity was killed once;
- a downed colonist finished by a zombie counts; a later skeleton `attacked` clears the bite, amount 0 does not, and a `generic` Hit alone neither
  sets nor clears it; a bite older than a day does not
  count; easy never, normal by the roll, prisoner never;
- zombie death yields one corpse with the gear; cure restores id, name, xp, traits and bonds with a living body; a second
  cure cannot consume the record; save round trip of all three stages; a `Cured` record after a reload and tick raises no zombie and survives peaceful;
  a dead `Cured` guest leaves one corpse with the gear; hiring consumes the record.

PC (`/difficulty hard`, camp, one colonist with a hired job and armour):
1. `/foundry body down <name>`, then `/summon minecraft:zombie ~2 ~ ~` beside them and let it hit: "was infected", a named
   zombie villager, no corpse (screenshot). This is the natural path; no kill command and no `/foundry` debug hit,
   so the bite comes from the hurt event alone.
2. `/effect give @e[type=minecraft:zombie_villager,limit=1] minecraft:weakness 600`, use a golden apple on it, wait up
   to 5 minutes (`/tick sprint 6000`): the same name is back, `/foundry guests` lists them, then `/difficulty peaceful`, wait, `/difficulty hard`: still listed, no
   zombie villager. Hire, check skill and armour.
3. Repeat step 1 and kill the zombie: one corpse, the gear on it.

## 6. Lang keys (en_us / de_de)

| Key (prefix `message.foundry_settlements.`) | en_us | de_de |
|---|---|---|
| `stray_homeless` | %s has no home. Found a colony here and they will join it. | %s hat kein Zuhause. Gründe hier eine Kolonie, dann schließt sich die Person an. |
| `settler_arrived` | %s has settled at %s and would join you: /foundry hire. | %s hat sich in %s niedergelassen und würde mitmachen: /foundry hire. |
| `villagers_converted` | Vanilla villagers become Foundry people; their trades are gone and they stay converted. To stop converting more: /foundry config villages.vanilla true | Dorfbewohner werden zu Foundry-Leuten, ihre Angebote entfallen und sie bleiben es. Weitere Umwandlungen stoppen: /foundry config villages.vanilla true |
| `villages_vanilla_on` | Vanilla villages are on. Reopen the world; only new chunks get villages. | Vanilla-Dörfer sind an. Öffne die Welt neu; nur neue Chunks bekommen Dörfer. |
| `villages_vanilla_off` | Vanilla villages are off. Reopen the world to apply it to new chunks. | Vanilla-Dörfer sind aus. Öffne die Welt neu, damit es für neue Chunks gilt. |
| `villages_pack_failed` | Could not write the world data pack: %s | Das Welt-Datenpaket konnte nicht geschrieben werden: %s |
| `colonist_infected` | %s was infected. | %s wurde infiziert. |
| `colonist_zombie_died` | The zombie that was %s was destroyed. | Der Zombie, der einmal %s war, wurde vernichtet. |
| `colonist_cured` | %s was cured and is back. | %s wurde geheilt und ist zurück. |
| `trader_stayed` | %s the trader has come to %s. | %s kommt als Händler nach %s. |

UI: no new screen and no chest grid. Settlers are rows in the existing drawn trade window; one new row label
`gui.foundry_settlements.trade.settler` = "Settler: %s %s" / "Siedler: %s %s", and
`gui.foundry_settlements.trade.cured` = "Cured: %s" / "Geheilt: %s". The guide gets one page: no villages, strays,
settlers, infection and cure, the two config keys, and that `villages.vanilla true` leaves chunks made at world creation
without villages.

## 7. Sunrise API gaps

**None.** Used: mod `data/minecraft` structure set override, `world_dir`, `finalize_spawn`, `entity_join_level`,
`village_siege`, `living_conversion_pre`, `living_death`, `ServerHost::entity_nbt` (`Inventory`, `Age`,
`VillagerData`), `living_baby`, `level_difficulty`, `game_rule`, `run_command`, `find_nearest_structure`.

Limits noted, not filed: `living_conversion_pre` does not tell infection or cure (section 5 works without it); there
is no structure-start veto (1.4 uses a world datapack). `modify_custom_spawners` exists but is not needed.
Filed: Sunrise #8301 (villager-summoned iron golems fire neither `finalize_spawn` nor `mob_spawn_placement_check`; 2.4
uses the join stopgap until it lands).

Verify early on PC, file only if they fail: empty `structures` list; auto-enabling the written world pack.

## 8. FEATURES rows

| # | Area | Feature | Status | Evidence |
|---|------|---------|--------|----------|
| **VILLAGES** |||||
| 190 | Worldgen | No vanilla villages: `minecraft:villages` emptied from Foundry's data, outposts unmoved | Todo | |
| 191 | Spawns | No villager from nature, spawners, eggs, dispensers or breeding; no wandering trader spawning | Todo | |
| 192 | Worlds | Saved and commanded villagers become Sims with name and trade skill; settlers are adopted by a colony | Todo | |
| 193 | Trade | Wandering traders become caravan members; exotic caravans sell enchanted books | Todo | |
| 194 | Events | No vanilla raids or zombie sieges; "What a Deal!" and "Hero of the Village" earned through Foundry | Todo | |
| 195 | Health | A colonist who dies of a zombie's wounds can rise as a zombie colonist, no corpse | Todo | |
| 196 | Health | Cured zombie villagers become Sims; an infected colonist returns as themselves | Todo | |
| 197 | Worldgen | Foundry settlements take village spots (new `settlement` seed set) | Todo | |
| 198 | Config | `villages.vanilla` (off) and `villages.convert` (on); vanilla villages restorable by world datapack | Todo | |
| 199 | Safety | Lightning never turns a colonist into a witch | Todo | |

## 9. Waves and slices

**V1 lands early, on its own** (no dependency on farm or pets): override, spawn block, join queue with the newborn
rule, golem cancel, gamerules, siege. Until V3 lands, adult villagers from disk and commands stay vanilla villagers;
until V7, `villages.vanilla true` restores spawns but not village generation. Everything else is **after the farm/pets
wave**.

| Slice | Owns | Needs | Hours |
|---|---|---|---|
| V1 early: no new villagers | `data/minecraft/worldgen/structure_set/villages.json`, `core/village_rules.rs` (decisions, `VillageRules`), `engine/villages.rs` (mode, queue, drain, spawn block, golem cancel, gamerules, siege), `engine/state.rs` (`villages` field), `engine/mod.rs` (module line, `drain` and `sync` calls), `core/mod.rs` (module line), `core/rules.rs` (two keys), `lib.rs` (`finalize_spawn`, `entity_join_level`, `village_siege`, `server_stopped`), lang (config keys), `tests/villages_data.rs` | | 9 |
| V2 seam | types and state only: `core/strays.rs`, `core/infected.rs` (`Infected` and its `stage` enum, signatures of `turn`, `restore`, `cured`, `hire`, `guest_died`), `engine/state.rs` (strays), `core/camp.rs` (`Camp.infected`, `Colonist.bitten`, `rt.turning`, `rt` advancement notes), `core/events.rs` (`Role::Settler`, `Role::Cured`, every exhaustive arm, `join_guest` calls `infected::hire` for `Cured`), `core/mod.rs` and `engine/mod.rs` (module lines, calls of empty `adopt`, tick functions; `village_infect::tick` before `villages::drain`), the `infected_tests` module line with an empty `core/tests/infected_tests.rs`, `lib.rs` (hook routing, `living_death` to `village_infect` before the ordinary guest death), `engine/villages.rs` (`forget`, `Convert` call), empty `engine/village_{convert,infect,extras}.rs`, all remaining lang keys | V1 | 6 |
| V3 conversion | `engine/village_convert.rs`, `core/village_convert.rs`, tests (rows 192, 199) | V2 | 8 |
| V4 adoption, hiring, caravans | `core/strays.rs`, `core/events.rs`, `core/traders.rs`, `core/ui/trade.rs`, `engine/commands.rs`, `engine/world.rs` (book delivery), `core/trade_tests.rs` | V2 | 11 |
| V5 infection and cure | `core/infected.rs`, `engine/village_infect.rs`, `core/camp.rs` (bite in `attacked`, roll), `core/body.rs` (revive), `engine/mod.rs` (`apply_death`, `amount` passed to `attacked`), `core/tests.rs` (its one `attacked` call), `engine/graves.rs`, `core/tests/infected_tests.rs` | V2 | 11 |
| V6 settlement set | `data/foundry_settlements/worldgen/structure_set/settlement.json`, `data/foundry_settlements/tags/worldgen/structure/settlement.json`, `core/sites.rs`, `tests/villages_data.rs` | V1 | 4 |
| V7 extras | `engine/village_extras.rs` (world datapack, advancement grants), `core/raid_run.rs` (note at the win, near line 239), `core/screens.rs` (note at a trade near line 335, never for `Act::Hire`), `data/foundry_settlements/recipe/bell.json`, `engine/guide_pages.rs` | V2 | 7 |
| V8 PC acceptance | scripts and evidence for all PC lists, `FEATURES.md` | all | 6 |

V3 to V7 run in parallel: after V2 no file has two owners among them. V1 and V2 alone edit the lang files,
`core/rules.rs` and `lib.rs`. V4 and V5 call each other only through V2's signatures. MOBS D2 needs V5.

**Estimate: 62 worker-hours, 5.5 PC-hours** (V1 alone: 9 h + 0.5 PC-h).

## 10. Owner decisions

1. Settlement set: **spacing 50 / separation 20**.
2. Explorer maps: **none for now**.
3. Villager spawn eggs: **blocked**.

## 11. Review response (VILLAGES-REVIEW.md, round 1)

| # | Answer |
|---|---|
| 1 | Fixed: 5.1, Foundry's own bite, roll and turning in `kill_with` / `apply_death`; tests start from a zombie hit; V5 owns the files |
| 2 | Fixed: 2.2, the join only queues, babyhood is read at the drain; PC 2.4 needs a real birth attempt |
| 3 | Fixed: 0.2 rule 3, `Unknown / Removed / Vanilla`, reset on server stop, gamerules after `state.loaded`; PC 3.7 |
| 4 | Fixed: 3.3, never-leaving guests, adoption outside `trade_tick`, five hire sites in V4, two tests |
| 5 | Fixed: section 9 |
| 6 | Fixed: 1.3 tag file, test, PC 1.3 |
| 7 | Fixed: bell recipe (section 4, V7) |
| 8 | Fixed: section 4 rows (Surge Protector documented, globe pattern sold), 3.1 llamas |
| 9 | Fixed: 2.2, per-dimension drain, uncapped queue; PC 3.8 |
| 10 | Fixed: PC 3.7, 3.4, 5.1, 1.3 and their unit tests |
| 11 | Fixed: 2.4; the golem cancel is off with `villages.vanilla true` |
| 12 | Fixed: the table in 5.3. MOBS's PC step needs `Role::Wanderer` there (MOBS.md is not edited here) |
| 13 | Message fixed. Old NBT **not** kept: no restore is planned |
| 14 | Fixed: `state.dirty` in 2.3 and 3.1, with save tests. Infection records are saved with their camp |
| 15 | Fixed: 3.1 and section 7 |
| 16 | Fixed: 1.4 and the guide page |

Reviewer's estimate was about 58 worker-h and 5 to 6 PC-h; the slices add up to 62 and 5.5.

Round 2:

| # | Answer |
|---|---|
| R1 | Fixed: 5.1 bite in `Camp::attacked`, not `apply_hits`; section 5 unit tests and PC 5.1 |
| R2 | Fixed: `stage: Turning / Zombie / Cured` in 5.1 to 5.3; only `Turning` spawns; PC 5.2 checks peaceful |
| R3 | Fixed: 5.3 tick order; V2 places the call and the `infected_tests` module line |
