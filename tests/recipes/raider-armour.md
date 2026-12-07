# Raider armour base

Cap 5 minutes. Flat test world, cheats, creative, `/difficulty normal`,
`/gamerule minecraft:spawn_mobs false`, `/gamerule minecraft:advance_time false`, `/time set noon`.

The command spawns at colony level 200 and difficulty modifier 1.0. The roles are `melee`, `archer`,
`chief` (there is no `fighter`).

## Zombie template
    /foundry debug raider pirate melee 3
    /attribute @e[type=foundry_settlements:pirate,limit=1,sort=nearest] minecraft:armor base get

PASS: 1.0.

## Skeleton template
    /foundry debug raider amazon chief 3
    /attribute @e[type=foundry_settlements:amazonchief,limit=1,sort=nearest] minecraft:armor base get

PASS: 4.0.

## Chief's marker range (same cause)
    /attribute @e[type=foundry_settlements:amazonchief,limit=1,sort=nearest] minecraft:waypoint_transmit_range base get

PASS: 512.0.

## Reload
Save and quit to title, reopen, run both `minecraft:armor base get` lines again.
PASS: still 1.0 and 4.0.

## Log
PASS: no `foundry: ... has no minecraft:` line, and no `mod entity attributes` warning.
