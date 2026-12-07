# FILTH FL2 sources + FL4 cleaning (build the commit under test)

One run, cap 10 minutes. Evidence under evidence/filth-fl2-fl4-*. Heal and `/time set day`,
`/gamerule minecraft:advance_time false`, `/difficulty peaceful` first.

## PAD (run after the day/peaceful/advance_time/heal setup)

    /tp @s 0 100 0
    /fill -32 100 -32 32 106 32 minecraft:air
    /fill -32 107 -32 32 113 32 minecraft:air
    /fill -32 114 -32 32 120 32 minecraft:air
    /fill -32 98 -32 32 99 32 minecraft:stone
    /kill @e[type=minecraft:item]
    /gamerule minecraft:spawn_mobs false
    /weather clear

A failed fill is a setup FAIL: stop and report.

## a. a bleeding colonist leaves a thick pool (FL2)
    /gamemode creative
    /foundry found Filth
    /foundry recruit                       (call the colonist A, from /foundry roster)
    /foundry config filth_tracking_percent 0
    /fill -6 99 -6 6 99 6 minecraft:oak_planks
    /foundry priority A clean 0
    /foundry move A 3 100 3                (wait until A stands there)
    /foundry body hit A cut 12 torso
    (wait 30 s)
    /tp @s 3 100 3
    /foundry filth                         -> Blood counted                     shot filth-fl2-01-pool

PASS: blood under A, thickness 3 or more (Jade). Then `/foundry body heal A`, `/foundry release A`.

## b. a mined block leaves rock rubble; deaths and blasts dirty the claim (FL2)
    /foundry filth clear
    /fill 10 100 10 14 101 14 minecraft:stone
    /setblock 6 100 6 minecraft:chest
    /item replace block 6 100 6 container.0 with minecraft:iron_pickaxe
    /foundry zone stockpile 6 100 6 6 100 6
    /foundry zone mine 10 100 10 14 101 14
    /foundry priority A mine 1
    (wait until A has dug at least 25 blocks, about 90 s)
    /foundry filth                         -> Rock rubble, 1 cell or more       shot filth-fl2-02-rubble
    /foundry priority A mine 0
    /summon minecraft:cow -4 100 -4
    /kill @e[type=minecraft:cow]
    /foundry filth                         -> Blood at -4 100 -4
    /summon minecraft:tnt -4 100 4
    (wait 6 s)
    /foundry filth                         -> Building rubble
Note: if the blast makes none, report whether the TNT broke any block (the pad's planks should break).

## c. hospital, kitchen, outside, cleaned in that order (FL4)
Run in a fresh PAD world part (or after `/foundry filth clear` outdoors and removing the mine zone's stone).

    /foundry priority A clean 0
    /foundry config filth_tracking_percent 0
    /foundry grant stamina
    /foundry build doctor_hut -20 100 -4 0
    /foundry debug complete
    /foundry build cook_hut -20 100 10 0
    /foundry debug complete
    /foundry rooms                         -> a workshop (or hospital with a hospital bed) and a kitchen (else setup FAIL; quote the reply)

Stand inside the hospital, then inside the kitchen, then on the open pad 12 blocks from the hall:

    /foundry filth add blood 5             (once at each of the three places)
    /foundry priority A clean 1

Read `/foundry roster` (or Jade on A) every few seconds and `/foundry filth` while A works.

PASS: A cleans the hospital first (the pool thins 5 -> 1, then goes), the kitchen second, the outdoor pool
last. Shots filth-fl4-01-hospital (thinned pool), filth-fl4-02-done (`/foundry filth` reads 0 cells).
A 5-level blood pool takes about 7 s of scrubbing at base speed.

## Log
No error or panic naming `filth`, `explosion_detonate` or `living_death`.
