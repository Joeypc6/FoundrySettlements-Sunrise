# VILLAGES V3: conversion, strays, and lightning protection

PC check of villager and wandering trader conversion into persistent Foundry colonists (`Stray`), stray right-click message, `villages.convert` / `villages.vanilla` reload safety, Nether conversion, newborn discard, trader llama leash check, and colonist lightning protection.
One game, 15 minutes at most. Fresh profile with Foundry installed; Default world, creative, cheats on, op.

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

## 1. Commanded villager converts into a named stray colonist (row 192)

No camp founded yet. Summon a named librarian with an inventory item:

    /summon minecraft:villager ~3 ~ ~ {CustomName:"Bob",VillagerData:{profession:"minecraft:librarian",level:3,type:"minecraft:plains"},Inventory:[{id:"minecraft:bread",count:4}]}

Wait 2 seconds, then check:

    /execute if entity @e[type=minecraft:villager]

Expected:
- Test failed (no vanilla villager remains).
- A persistent `foundry_settlements:colonist` named `Bob` stands there (screenshot `villages-v3-bob`).
- 4 bread dropped on the ground where the villager stood.
- Op chat shows once: `Vanilla villagers become Foundry people; their trades are gone and they stay converted. To stop converting more: /foundry config villages.vanilla true`.
- Right-click `Bob`: chat shows `Bob has no home. Found a colony here and they will join it.` (once per click, no trade screen).

## 2. Wandering trader converts; check trader llamas

    /summon minecraft:wandering_trader ~3 ~ ~

Wait 2 seconds, then check:

    /execute if entity @e[type=minecraft:wandering_trader]

Expected:
- Test failed (no wandering trader remains); a persistent named `foundry_settlements:colonist` stands there.
- Op chat does NOT repeat the `villagers_converted` notice.
- If trader llamas spawned with the trader, record whether their leash dropped on its own; if a leash stays attached, report it (spec 3.1).

## 3. `villages.convert false` and from-disk conversion on reload

    /foundry config villages.convert false
    /summon minecraft:villager ~3 ~ ~ {CustomName:"Legacy"}
    /execute if entity @e[type=minecraft:villager]

Expected:
- Test passed (`Legacy` stays a vanilla villager).

Now re-enable conversion and reload:

    /foundry config villages.convert true

Save and quit, reopen the world, wait 2 seconds:

    /execute if entity @e[type=minecraft:villager]

Expected:
- Test failed (`Legacy` converted on disk load into a colonist named `Legacy`).

## 4. Newborn baby villager is discarded

    /summon minecraft:villager ~3 ~ ~ {Age:-24000}

Wait 2 seconds:

    /execute if entity @e[type=minecraft:villager]

Expected:
- Test failed, and no new colonist appeared (discarded as newborn).

## 5. Colonist lightning protection (row 199)

    /summon minecraft:lightning_bolt ~3 ~ ~

(Aim at `Bob` or a freshly recruited colonist, or use `/execute at @e[type=foundry_settlements:colonist,limit=1] run summon minecraft:lightning_bolt ~ ~ ~`.)

    /execute if entity @e[type=minecraft:witch]

Expected:
- Test failed (no witch). The colonist is still a `foundry_settlements:colonist` (screenshot `villages-v3-lightning`).

## 6. `villages.vanilla true` survives reload without converting

    /foundry config villages.vanilla true
    /summon minecraft:villager ~3 ~ ~ {CustomName:"VanillaStay"}

Save and quit, reopen the world, wait 2 seconds:

    /execute if entity @e[type=minecraft:villager,name=VanillaStay]

Expected:
- Test passed (`VanillaStay` is still a vanilla villager; rules were read before drain decided).

Set back:

    /foundry config villages.vanilla false

## 7. Nether conversion (per-dimension drain)

    /execute in minecraft:the_nether run tp @s 0 100 0
    /fill -4 99 -4 4 99 4 minecraft:stone
    /fill -4 100 -4 4 104 4 minecraft:air
    /summon minecraft:villager ~2 ~ ~ {CustomName:"NetherSim"}

Wait 2 seconds:

    /execute if entity @e[type=minecraft:villager]

Expected:
- Test failed; a `foundry_settlements:colonist` named `NetherSim` stands on the Nether pad, and right-clicking shows `NetherSim has no home. Found a colony here and they will join it.`.
