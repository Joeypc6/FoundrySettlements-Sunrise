<img src="icon.png" width="96" align="right" alt="Foundry Settlements icon">

# Foundry Settlements

**[See the full gallery and mod page: joeypc6.github.io/FoundrySettlements-Sunrise](https://joeypc6.github.io/FoundrySettlements-Sunrise/)**

A colony simulator mod for [Sunrise](https://github.com/sunrise-org/sunrise). Found a colony whose people learn
trades, haul real materials and place real blocks. They eat, sleep, fall out, get hurt, heal and remember it.
Buildings, citizen models and menus come from [MineColonies](https://github.com/ldtteam/minecolonies) (GPL-3.0, see
[NOTICE](NOTICE)); the people simulation is inspired by colony-sim games.

**Status: in development.** There is no release yet. 93 of 266 tracked features are done, 163 partly work and 10 are
not started (2026-12-20).

![A raider outpost seen from above: red tents, a campfire, two guards and a caged colonist by a lake](docs/gallery/raider-outpost.jpg)

*A raider outpost. Two guards, a campfire, and the colonist they kidnapped in a cage.*

## Showcase gallery

All pictures were taken in game on Sunrise during testing.

### Colony and building

| | |
|---|---|
| ![A finished timber and stone residence](docs/gallery/finished-residence-wide.jpg)<br>A residence the builder finished on its own: 508 blocks, about 13 minutes. | ![A timber-framed house with a stone archway at dusk](docs/gallery/residence-dusk.jpg)<br>A timber-framed house and stone archway at dusk. |
| ![Build palette with about forty hut types](docs/gallery/palette-huts.jpg)<br>The build palette. Locked huts open up through research. | ![Material list for the Builder's Hut](docs/gallery/palette-materials.jpg)<br>Point at a hut to see every block it needs. |

### Paper colony windows

| | |
|---|---|
| ![Trade window with a caravan's goods](docs/gallery/trade-window-close.jpg)<br>Trading with a visiting caravan. | ![Body sheet listing fingers and toes](docs/gallery/body-sheet-close.jpg)<br>The body sheet goes down to each finger and toe. |
| ![Permissions window with ranks](docs/gallery/permissions-window.jpg)<br>Ranks from owner to hostile, and what each may do. | ![Fabrication bench window](docs/gallery/fabrication-bench.jpg)<br>The fabrication bench makes a peg leg or a wooden hand to order. |

### Kidnapping, raids and weapons

| | |
|---|---|
| ![Mood page: my lover was kidnapped, minus 28](docs/gallery/kidnapped-mood.jpg)<br>Finn is taken, and Ada feels it: −28 mood. | ![Rumour letter about the captive](docs/gallery/rumour-letter.jpg)<br>A rumour letter says who holds Finn, where, and for how long. |
| ![Mood page: rescued from captivity, plus 36](docs/gallery/rescued-mood.jpg)<br>Home again: "Rescued from captivity", +36. | ![Barbarians around two campfires](docs/gallery/raid-camp.jpg)<br>Barbarians gather at their campfires before a raid. |
| ![Short bow, recurve bow and greatbow, each drawn](docs/gallery/bows-drawn.jpg)<br>Short bow, recurve bow and greatbow, each drawn. | ![An armoured colonist who has lost both legs](docs/gallery/lost-legs.jpg)<br>Wounds last. This colonist lost both legs, and the armour follows the body. |

### Electricity, fire and filth

| | |
|---|---|
| ![Production tab with generators and electric machines](docs/gallery/palette-power.jpg)<br>Solar panels, steam and combustion generators, transformers and electric machines. | ![Town hall window with a red brownout line](docs/gallery/power-brownout.jpg)<br>A brownout: no power coming in, and about 17 seconds left in the batteries. |
| ![Fire catching a wooden block next to a chest](docs/gallery/fire-spreading.jpg)<br>Fire catches by fuel and flammability, and spreads. | ![A row of filth types on a wooden floor](docs/gallery/filth-types.jpg)<br>Filth, from tracked-in dirt to blood and rubble. |

## Features and status

| Done | Partly working | Not started | Tracked | Automated tests |
|---|---|---|---|---|
| 93 | 163 | 10 | 266 | 4,111 |

The full checklist with evidence is [FEATURES.md](FEATURES.md). A row is Done only with a unit test (pure logic) or an
in-game run. One more entry, buildings for seven other mods, is on hold and not counted.

### Done

**Colony and work**
- Camps: founding, recruiting, priority grid, zones, direct orders, hunger and sleep, saves, LAN play
- Blueprint building from real materials, hut tiers 1-5; a builder queues up to eight blocks ahead
- Professions: builder, hauler, farmer, cook, lumberjack, miner, smith, guard, researcher, rancher, doctor, machine operator
- Levels and perks, smart movement and work priorities; armour, weapons and tools from stock
- 48 colonists at 20 TPS
- Colony and colonist screens, in-game guide, English and German

**People and bodies**
- Mood, traits, relationships, memories and mental breaks
- Bodies down to fingers and toes: lost limbs, surgery, transplants, prosthetics and bionics, all shown on the model
- Crawling: a colonist who can't walk goes down, but still crawls to a bed
- Corpses that rot, burial and graves
- Rooms, sculptures, temperature, heating and exposure, food rot and freezers

**Danger**
- Night raids by five raider cultures, scaled to your colony
- Kidnapping: raiders carry colonists off; pay the ransom, or follow a rumour to the outpost and free them
- Prisons, with a warden, cells and recruiting
- Colony bows: short bow, recurve bow and greatbow, each with its own damage, range and timing
- Fire that spreads by fuel, wind and weather, with config for spread and arson
- Filth from mud to blood, what it does to rooms, food and wounds, and cleaning by room priority
- Damage repair: lost blocks are remembered and shown as ghosts for you or a builder to fill

**Power**
- Batteries in three rechargeable voltage tiers plus a single-use one, and buffers with 1 to 16 slots

### Partly working

Merged, but a part is missing or not yet proven in game. See the
[issues](https://github.com/Joeypc6/FoundrySettlements-Sunrise/issues).

- The electricity grid around the batteries: cables, transformers, generators, electric machines and the Electrician
- World factions, trade, random events, families, rescue quests and the Social tab
- Animals and the Animal Handler, mobs with a role in the colony, infestations and the undead
- Colonists' requests for food, beds and buildings
- Medicine tiers, burns, new crops, apparel policies and revival
- Build menu extras, carried light and coloured lamps, ores and melee weapons
- Foundry's colonists in place of vanilla villagers

### Not started

- Clearing hives as a colony job, golem defenders and Allay haulers, stampedes and migrations, and illager raiders

## Mod support and integrations

Foundry Settlements runs on its own. Every mod below is optional, isn't bundled with Foundry and belongs to its
authors. Support for each one is Foundry's own work and isn't endorsed by the original authors.

### Working in game

Implemented and proven in test runs on Sunrise.

| Mod | What Foundry does with it | Credits and licence |
|---|---|---|
| **Jade** | Look at a colonist for job, level, mood, food and rest, or at an animal for its owner, training and hunger. Newer hut cards, room details and mob lines aren't proven in game yet. | By [Snownee](https://github.com/Snownee/Jade). Sunrise port: [Joeypc6](https://github.com/Joeypc6/Jade-Sunrise), after arismoko. CC BY-NC-SA 4.0 |
| **Frontier** | Your colony's land on the minimap and world map, plus markers for raids, fires and the camp where a captive is held. Needs a Frontier version that isn't public yet ([proposed change](https://github.com/Zekrenlight/frontier/pull/2)). | By [Zekrenlight](https://github.com/Zekrenlight/frontier), made for Sunrise. MIT |
| **Carry On** | Carry downed colonists and prisoners to a bed or cell, and downed, dead or tamed animals. Colony permissions apply. | By [Tschipp, Purplicious_Cow and cy4n](https://github.com/Tschipp/CarryOn). 26.3 port by lavoide; Sunrise port by arismoko, maintained by [Joeypc6](https://github.com/Joeypc6/CarryOn-Sunrise). LGPL-3.0 |
| **Iron Furnaces** | Smiths' huts use iron, gold and diamond furnaces from level 3 up, and the smith smelts in them. | By [Qelifern (pizzaatime), XenoMustache and Astryxion](https://github.com/Qelifern/IronFurnaces). Sunrise port: [Joeypc6](https://github.com/Joeypc6/IronFurnaces-Sunrise), after arismoko. GPL-3.0 |
| **Iron Chests** | Huts use iron, gold and diamond chests from level 3 up. | By [cpw](https://github.com/progwml6/ironchest), from an original idea by Lishid; [1.7.10 version](https://github.com/GTNewHorizons/ironchest) by Alkalus and GT: New Horizons. Sunrise port: [Joeypc6](https://github.com/Joeypc6/IronChests-Sunrise). GPL-3.0 |

### In the code, not yet proven in game

Covered by automated tests. In-game checks are still to come.

| Mod | What Foundry does with it | Credits and licence |
|---|---|---|
| **Storage Drawers** | Haulers' huts use oak drawers in place of barrels from level 2 up. | By [Justin Aquadro (jaquadro)](https://github.com/jaquadro/StorageDrawers), MIT; [1.7.10 fork](https://github.com/GTNewHorizons/StorageDrawers) by the GTNH Team, LGPL-3.0. Sunrise port: [Joeypc6](https://github.com/Joeypc6/StorageDrawers-Sunrise). LGPL-3.0 |
| **Traveler's Titles** | An "Entering &lt;colony&gt;" title when you walk into a colony you know. Its biome titles are off while Foundry is installed. | By [YUNG (YUNGNICKYOUNG)](https://github.com/YUNG-GANG/Travelers-Titles). Sunrise port by arismoko, maintained by [Joeypc6](https://github.com/Joeypc6/TravelersTitles-Sunrise). LGPL-3.0 |
| **Sunrise Creatures** | Thirteen creatures get a place in colony life: some can be tamed, some hunted, and jellyfish count as a threat. | By [EAnathos](https://github.com/EAnathos/sunrise-creatures); see the notice below |
| **Power from other mods** | A one-way converter turns RF from any mod that uses Sunrise's energy system into Foundry's electricity, at a 25% loss. | Needs no particular mod |

**Sunrise Creatures notice.** EAnathos gave written permission for this integration. It is unofficial: not made or
endorsed by EAnathos. Sunrise Creatures' code is under PolyForm Noncommercial 1.0.0; its artwork is all rights reserved
by EAnathos.

> Required Notice: Copyright (c) 2026 EAnathos (https://github.com/EAnathos/sunrise-creatures)

### Planned

The main work is still ahead. For the first seven, Foundry can already use one of the mod's blocks in a hut, but only
automated tests cover that and the game tests are on hold.

| Mod | Plan | Credits and licence |
|---|---|---|
| **Applied Energistics 2** and **AdvancedAE** | A networked colony with terminals and cells ([#233](https://github.com/Joeypc6/FoundrySettlements-Sunrise/issues/233)) | By [TeamAppliedEnergistics](https://github.com/AppliedEnergistics/Applied-Energistics-2) (AlgorithmX2 et al.; textures and models with Ridanisaurus Rid). Sunrise port: [Joeypc6](https://github.com/Joeypc6/AE2-Sunrise); parity by nugwa628. Code LGPL-3.0, art CC BY-NC-SA 3.0. AdvancedAE by [pedroksl](https://github.com/pedroksl/AdvancedAE), base models and textures by Jm3. LGPL-3.0 |
| **Powah** | Power stations run by machine operators | By [owmii](https://github.com/owmii/Powah). Sunrise port: [Joeypc6](https://github.com/Joeypc6/Powah-Sunrise). LGPL-3.0 |
| **GregTech 5 Unofficial** | A steam-age workshop | By [GT: New Horizons and contributors](https://github.com/GTNewHorizons/GT5-Unofficial), from GregTech by GregoriusT. Sunrise port: [Joeypc6](https://github.com/Joeypc6/GregTech5Unofficial-Sunrise). LGPL-3.0 |
| **Tinkers' Construct** | A smeltery run by smiths | By [SlimeKnights](https://github.com/SlimeKnights/TinkersConstruct) (mDiyo, boni, KnightMiner and contributors). Sunrise port: [Joeypc6](https://github.com/Joeypc6/TinkersConstruct-Sunrise). MIT |
| **Blood Magic** | An altar room | By [WayofTime](https://github.com/WayofTime/BloodMagic) and contributors (MystChonky, StellaNera, VT-14, Wrincewind). Sunrise port: [Joeypc6](https://github.com/Joeypc6/BloodMagic-Sunrise). CC BY 4.0 |
| **Ender IO** | A machine facility | By [the Ender IO team](https://github.com/SleepyTrousers/EnderIO-1.5-1.12) (CrazyPants, tterrag, HenryLoenwind, MatthiasM, CyanideX, EpicSquid and contributors). Sunrise port: [Joeypc6](https://github.com/Joeypc6/EnderIO-Sunrise). Code CC0 1.0; some sounds CC BY 3.0 or CC BY-NC 3.0 |
| **Sunny Evolution** | A late-game facility | By [Joeypc6](https://github.com/Joeypc6/SunnyEvolution-Sunrise), PolyForm Shield 1.0.0 with the Sunrise Additional Terms. Art and sounds from [Draconic Evolution](https://github.com/Draconic-Inc/Draconic-Evolution) by brandon3055 and contributors, CC BY-NC-SA 4.0 |
| **Just Enough Items (JEI)** | Colonists craft any item by working down its recipe tree ([#706](https://github.com/Joeypc6/FoundrySettlements-Sunrise/issues/706)). The recipe reader and planner are written. | By [mezz](https://github.com/mezz/JustEnoughItems). Sunrise port: [Joeypc6](https://github.com/Joeypc6/JEI-Sunrise). MIT |
| **GuideME** | Foundry's in-game guide as GuideME pages. Nothing is built yet. | From [GuideME](https://github.com/AppliedEnergistics/GuideME) and the AE2 guidebook by the Applied Energistics 2 team. Sunrise port: [Joeypc6](https://github.com/Joeypc6/GuideME-Sunrise). LGPL-3.0 |

A tutorial for playing with Carry On, Traveler's Titles, Jade and Frontier is planned too
([#667](https://github.com/Joeypc6/FoundrySettlements-Sunrise/issues/667)).

## Built with

- [MineColonies](https://github.com/ldtteam/minecolonies) by ldtteam and the MineColonies contributors, GPL-3.0:
  buildings, citizen models and window art
- [Tinkers' Construct](https://github.com/SlimeKnights/TinkersConstruct), Copyright (c) 2022 SlimeKnights, MIT
  ([licence](LICENSE-TinkersConstruct.txt)): base textures for the melee weapons, recoloured
- [GregTech 5 Unofficial](https://github.com/GTNewHorizons/GT5-Unofficial): reference figures for power and batteries

## Building

See [CONTRIBUTING.md](CONTRIBUTING.md). The mod pins an unreleased Sunrise commit, so you need a local Sunrise
developer build.

## Licence

GPL-3.0-only ([LICENSE.txt](LICENSE.txt)). Files copied from MineColonies keep their credit in [NOTICE](NOTICE).
