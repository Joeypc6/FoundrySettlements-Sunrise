# FILTH FL1: the filth block's extra states (build caf162b11416ab2e3090d2a171d5f3659814d2e7, branch t3/foundry-fl1-filth-model)

One run, cap 10 minutes (about 6 expected). No colonists. Evidence under evidence/filth-fl1-*.
Probe: the snow template accepts `kind` and `level` (13 x 5 x 8 = 520 states), they show, and they survive a reload.

## Setup (1 min)
Flat test world, cheats. `/time set day`, `/gamerule minecraft:advance_time false`, `/difficulty peaceful`,
`/gamerule minecraft:spawn_mobs false`, `/weather clear`, heal. Ground top at y=99 (adjust all y if not).

    /gamemode creative
    /fill -4 99 -4 28 99 14 minecraft:oak_planks
    /fill -4 100 -4 28 108 14 minecraft:air
    /tp @s 12 100 5
    /foundry found filthtest

Before anything else check the log: no error naming `foundry_settlements:filth` (block declaration, state
properties, blockstate, missing model or texture). `/foundry config` lists `filth = true`,
`filth_tracking_percent = 100`, `filth_weathering = true`, `rubble_slows_players = true`.

## a. each kind at levels 1 and 5
Kinds in order, i = 0..12: dirt sand blood insect_blood vomit ash rubble rock_rubble slime animal_filth bile fuel trash.
For each kind (x = 2*i):

    /tp @s <x>.5 100 3.5
    /foundry filth add <kind> 1
    /tp @s <x>.5 100 6.5
    /foundry filth add <kind> 5

PASS: each reply is `Filth added. Underfoot: <name>, thickness <1|5>`; **fuel** says thickness 1 both times.
Then `/foundry filth` says `Filth on this land: 26 cells` with one row per kind.

States really set (each must pass):

    /execute if block 20 100 6 foundry_settlements:filth[kind=bile,level=5]
    /execute if block 24 100 3 foundry_settlements:filth[kind=trash,level=1]
    /execute if block 22 100 6 foundry_settlements:filth[kind=fuel,level=1]

Shots (spectator, then wait 11 s for chat to fade):

    /gamemode spectator
    /tp @s 6.5 104 9.5 180 55          shot filth-fl1-01-left   (dirt .. ash; level 5 near, level 1 far)
    /tp @s 18.5 104 9.5 180 55         shot filth-fl1-02-right  (rubble .. trash)
    /tp @s 12.5 112 5 180 90           shot filth-fl1-03-top

PASS: 13 distinct colours, level 5 clearly covers more than level 1, rubble/rock rubble/trash look chunky, no
purple-black missing texture, no snow-white block. Look straight at one cell in the F3 screen if a shot is unclear.

## b. light does not melt it (the template's random tick is taken)
    /gamemode creative
    /setblock 0 100 4 minecraft:glowstone
    /gamerule minecraft:random_tick_speed 1000
    (wait 20 s)
    /gamerule minecraft:random_tick_speed 3
    /execute if block 0 100 3 foundry_settlements:filth[kind=dirt,level=1]
    /setblock 0 100 4 minecraft:air

PASS: the execute passes.

## c. old decals convert
    /setblock 4 100 10 foundry_settlements:blood
    /setblock 6 100 10 foundry_settlements:vomit
    (wait 15 s)
    /execute if block 4 100 10 foundry_settlements:filth[kind=blood,level=1]
    /execute if block 6 100 10 foundry_settlements:filth[kind=vomit,level=1]

PASS: both pass.

## d. reload keeps kind and level
Save and quit to title, reopen the world.

    /execute if block 20 100 6 foundry_settlements:filth[kind=bile,level=5]
    /execute if block 4 100 6 foundry_settlements:filth[kind=blood,level=5]
    /execute if block 14 100 3 foundry_settlements:filth[kind=rock_rubble,level=1]
    /foundry filth
    /gamemode spectator
    /tp @s 12.5 112 5 180 90           (wait 11 s) shot filth-fl1-04-reload

PASS: all three pass; `/foundry filth` says 28 cells; the shot matches 03 (plus the two converted decals).

## e. clear
    /gamemode creative
    /tp @s 12.5 100 5
    /foundry filth clear

PASS: `Cleared N filth cells` (N >= 14; outdoors it reaches 8 blocks each way) and no error in the log.

Report a-e as PASS/FAIL with the replies. If a fails on the states, stop and report the log lines.
