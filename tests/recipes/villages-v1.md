# VILLAGES V1: no new villages or villagers

FIRST PC check of the village structure_set override (a required hidden data pack inside the mod, `add_pack_finders`).
Two games, 10 minutes at most each.
Sunrise 846e8b1944, fresh profile with Foundry only (no config left over from an earlier run).

## 0. Control: the seed has a village (without Foundry, 2 min)
New world: world type Default (NOT superflat), seed `1234`, Generate Structures ON, creative, cheats on.

    /locate structure #minecraft:village

Expected: an answer. Quote it. (Sunrise's own benchmark flies over this village near x=-960 z=176; vanilla's
placement for the seed puts a candidate at x=-920 z=184, and one at x=56 z=120 that may fail on its biome.)
No answer here: stop, the seed is no use and section 1 proves nothing.

## 1. THE override check (Foundry, a NEW world, same settings, seed `1234`)
Do not reuse the control world: its chunks and its data are already made.

    /locate structure minecraft:village_plains
    /locate structure #minecraft:village
    /locate structure minecraft:pillager_outpost
    /tp @s -920 150 184

Expected: both village lines FAIL (not found); the outpost line answers; at -920/184 no village stands (shot
villages-v1-no-village, after the chunks have drawn). A village line that answers, a world that fails to load or a
log error naming `structure_set` is the SDK finding: save the log, report, stop (no workaround).

`/datapack list enabled` names `mod/foundry_settlements:data/foundry_settlements/datapacks/no_villages`.

## 1b. A world made before Foundry
Open the control world of section 0 with Foundry installed:

    /datapack list enabled                    -> names the no_villages pack
    /locate structure #minecraft:village      -> FAILS (a village already generated keeps its blocks as ruins; new
                                                 chunks get none). Any answer: record it and report.

## 2. Game rules (the section 1 world)

    /gamerule minecraft:spawn_wandering_traders     -> ... currently set to: false
    /gamerule minecraft:raids                       -> ... currently set to: false
    /gamerule minecraft:spawn_wandering_traders true
    /gamerule minecraft:spawn_wandering_traders     -> false again (the mod turns it off on the next tick)
    /foundry config villages.vanilla                -> villages.vanilla = false
    /foundry config villages.convert                -> villages.convert = true

## 3. Spawns blocked
On flat open ground (`/difficulty peaceful`, day, `advance_time false`):

    /give @s minecraft:villager_spawn_egg 4
    (use one egg on the ground)
    /execute if entity @e[type=minecraft:villager]                -> Test failed
    /give @s minecraft:wandering_trader_spawn_egg
    (use it on the ground)
    /execute if entity @e[type=minecraft:wandering_trader]        -> Test failed
    /setblock ~3 ~ ~ minecraft:spawner{SpawnData:{entity:{id:"minecraft:villager"}}}
    (stand within 8 blocks, wait 60 s)
    /execute if entity @e[type=minecraft:villager]                -> Test failed

Record whether each egg was used up. Then remove the spawner.

    /summon minecraft:villager ~2 ~ ~
    /execute if entity @e[type=minecraft:villager]                -> Test passed (conversion is slice V3, not built)
    /kill @e[type=minecraft:villager]

## 4. Colonists: not blocked, and no births

    /foundry found Villages
    /foundry recruit
    /foundry recruit

Both colonists appear. Put FOUR beds under cover beside them, drop 64 bread at them, then `/tick sprint 24000` up to
three times. PASS needs a birth attempt (hearts, or `/foundry debug` shows "villages: newborn removed") followed by
`/execute if entity @e[type=minecraft:villager]` -> Test failed and still two colonists. No attempt seen: write "not
proven in game" (the unit test covers the rule).
Over the three nights record: does a cat appear at the colonist beds (for MOBS), and does an iron golem appear.
A golem is EXPECTED to be possible: Sunrise 846e8b1944 spawns villager golems without `finalize_spawn`, so the mod's
cancel never runs. Record it, not a FAIL.

## 5. `villages.vanilla true` gives spawns back

    /foundry config villages.vanilla true           -> villages.vanilla = true
    /gamerule minecraft:raids                       -> true
    /gamerule minecraft:spawn_wandering_traders     -> true

Save and quit, reopen the world, then use a villager egg on the ground:

    /execute if entity @e[type=minecraft:villager]  -> Test passed, and it is still there after 30 s
    /gamerule minecraft:raids                       -> true
    /locate structure #minecraft:village            -> still FAILS (the world data pack is slice V7, not built)

Then `/foundry config villages.vanilla false`: both game rules read false; save, quit, reopen: still false.

Not testable by hand: the zombie siege block (needs a night roll in a village); unit test only.
