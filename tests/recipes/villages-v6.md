# VILLAGES V6: settlement structure set

PC check of the `foundry_settlements:settlement` structure set (spacing 50, separation 20, salt 1229911377, 6-chunk `sunrise:exclusion_zone` against `empty_colony` and the camp sets), its `#foundry_settlements:settlement` structure tag, and `sites::SETS[5]` discovery/ownership.
One game, 10 minutes at most. Fresh profile with Foundry installed; Default world (NOT superflat), seed `1234`, Generate Structures ON, creative, cheats on.

## PAD: run this at the start of EVERY game, after the usual day/peaceful/advance_time/heal setup

The test world is not flat. Pale moss carpets keep colonists busy ("Pick up pale_moss_carpet"), and lava in a cave
lights world fires ("vine at -49 43 46, cause Lava"). Clear a 65x65 pad around 0 100 0:

    /tp @s 0 100 0
    /fill -32 100 -32 32 106 32 minecraft:air
    /fill -32 107 -32 32 113 32 minecraft:air
    /fill -32 114 -32 32 120 32 minecraft:air
    /fill -32 98 -32 32 99 32 minecraft:stone
    /kill @e[type=minecraft:item]
    /gamerule minecraft:spawn_mobs false
    /weather clear

Any fill that fails (for example "too many blocks") is a setup FAIL: stop and report it.

## 1. `/locate structure` checks

    /locate structure #minecraft:village
    /locate structure #foundry_settlements:empty_colony
    /locate structure #foundry_settlements:settlement

Expected:
- `#minecraft:village` FAILS (not found; confirms V1 override is intact).
- `#foundry_settlements:empty_colony` answers with coordinates. Quote raw.
- `#foundry_settlements:settlement` answers with coordinates. Quote raw.
- No `structure_set` or `sunrise:exclusion_zone` parse error in the game log.

## 2. `/foundry debug sites` and inhabited settlement probe

    /foundry debug sites

Expected:
- Six lines are printed, including a `settlement:` line (`settlement: <faction> at <x> ~ <z> (<d> blocks)` or `settlement: no held site within ... blocks`). Quote all lines raw.
- If `settlement:` already shows a faction, teleport to `<x> 140 <z>` (adjust y to the surface) and take a screenshot (`villages-v6-settlement`).
- If `settlement:` reports no held site within range, teleport to the coordinates returned by `/locate structure #foundry_settlements:settlement` (or move 1500 blocks along +X) and run `/foundry debug sites` again until a `settlement:` line shows a faction name. Teleport to that settlement and take a screenshot (`villages-v6-settlement-inhabited`).
- PASS: `#foundry_settlements:settlement` locates a colony structure, `/foundry debug sites` prints a `settlement` line with a faction name (proving the `#foundry_settlements:settlement` tag probe and `owner()` roll), and the colony stands at those coordinates without overlapping an `empty_colony` or camp within 6 chunks.
