<img src="icon.png" width="96" align="right" alt="Foundry Settlements icon">

# Foundry Settlements

A colony simulator mod for [Sunrise](https://github.com/sunrise-org/sunrise). Found a colony whose people learn
trades, haul real materials and place real blocks. Buildings, citizen models and menus come from
[MineColonies](https://github.com/ldtteam/minecolonies) (GPL-3.0, see [NOTICE](NOTICE)); the people simulation is
inspired by colony-sim games.

**Status: in development.** There is no release yet.

![A finished residence](docs/finished-residence-wide.png)

| | |
|---|---|
| ![Builder at work](docs/builder-scaffold.png) | ![Work orders](docs/work-orders.png) |
| ![Prison window](docs/prison-window.png) | ![Trade window](docs/trade-window.png) |
| ![Room window](docs/room-window-residence.png) | |

## Features

The full checklist with evidence is [FEATURES.md](FEATURES.md). A row is Done only with a unit test (pure logic) or an
in-game run.

**Done**
- Camps: founding, recruiting, priority grid, zones, direct orders, hunger and sleep, saves, LAN play
- Blueprint building from real materials, hut tiers 1-5
- Professions: builder, hauler, farmer, cook, lumberjack, miner, smith, guard, researcher, rancher, doctor, machine operator
- Profession levels and perks, mood, traits, relationships, colonist memories
- Smart movement and work priorities; armour, weapons and tools from stock
- Colony and colonist screens, in-game guide, English and German
- Temperature, heating and exposure; optional Jade, Iron Furnaces, Iron Chests and Storage Drawers support
- 48 colonists at 20 TPS

**In progress** (code partly merged; see the [issues](https://github.com/Joeypc6/FoundrySettlements-Sunrise/issues))
- More huts and hut modules, apparel and tailoring, body parts, surgery and bionics
- Mental breaks, rooms, beauty and sculptures, rot and freezers, filth and cleaning
- Corpses and graveyards, fire, raids, kidnapping, factions and trade, repair
- No vanilla villages; animals, mobs and infestations (specs written)
- Optional integrations: Frontier minimap, Carry On, Traveler's Titles, Jade hut cards

## Building

See [CONTRIBUTING.md](CONTRIBUTING.md). The mod pins an unreleased Sunrise commit, so you need a local Sunrise
developer build.

## Licence

GPL-3.0-only ([LICENSE.txt](LICENSE.txt)). Files copied from MineColonies keep their credit in [NOTICE](NOTICE).
