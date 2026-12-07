# INFESTATION I0: the seam (FEATURES row 148 and the hive block / jelly item registration)

One game, 10 minutes at most, op player. The `.smod` is named in the lane's report. I0 is a seam: the hive block entity, jelly item, config keys and commands exist, but the event, spreading, insects and clearing are later slices (I1-I7) and are NOT tested here.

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

Any fill that fails is a setup FAIL: stop and report it.

## 1. Items and block exist (hive, hive jelly)
1. `/give @s foundry_settlements:hive` and `/give @s foundry_settlements:hive_jelly 4`.
   Expected: both are given; the creative tab "Foundry Settlements" lists the hive and the jelly. Names: "Insect hive" and "Hive jelly".
2. Switch to German (Options, Language, Deutsch). Expected: the jelly reads "Stockgelee". Switch back to English.
3. Place the hive at `2 100 2` (it is a block with a block entity, honey sound, a small light of 4).
   `/data get block 2 100 2` shows the block entity data (the hive's NBT, ticks and insect count).

## 2. Break drops
1. In survival, break the hive. Expected: the loot table drops 30 hive jelly (not the hive block); no crash, no log error.
2. `/foundry infest` with no sites lists "No hive sites."

## 3. Rules and commands
1. `/foundry config` lists the 11 keys: `infestations`, `infestation_first_day`, `infestation_days`, `infestation_max_hives`, `infestation_insect_cap`, `infestation_roof_depth`, `infestation_max_light`, `infestation_spread`, `infestation_mining_permille`, `infestation_sites`, `infestation_auto_clear`.
2. `/foundry config infestation_max_hives 5` then `/foundry config infestation_max_hives` reads 5. `/foundry config infestation_max_hives 999` is refused (range 0-128). Reset it to 30.
3. `/foundry config infestation_auto_clear` reads true (default).
4. `/foundry infest age 100` prints "Aged hives by 100 ticks." (the stub; no change expected).
5. `/foundry found Inf`, then `/foundry event infestation`. Expected: "No eligible cell for an infestation." (stub until I1/I2).

## 4. Persistence
1. Place a hive at `2 100 2`, save and quit to the title, re-open the world. Expected: the hive is still there; `/data get block 2 100 2` still returns data.
2. `latest.log` has no `foundry_settlements` ERROR or WARN lines about the hive or INFESTATION.

## Report
For each numbered section: PASS or FAIL with the quoted chat or `/data get` output. Do not report a step you did not run.
