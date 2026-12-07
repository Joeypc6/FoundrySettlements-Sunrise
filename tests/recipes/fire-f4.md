# FIRE F4: firefighting (build the commit under test)

One run, cap 10 minutes (about 8 expected). Evidence under evidence/fire-f4-*.
Probes: colonists beating a fire at a hut, a put-out fire staying out, buckets, a burning colonist, the
player's punch and water bucket, the bell and the chat alarm.

## Setup (1.5 min)
Flat test world, cheats. `/time set day`, `/gamerule minecraft:advance_time false`, `/difficulty peaceful`,
`/gamerule minecraft:spawn_mobs false`, `/weather clear`, heal. Ground top at y=99 (adjust all y if not).

    /gamemode creative
    /tp @s 0 100 0
    /foundry found hearth
    /fill -14 99 -6 16 99 14 minecraft:stone
    /foundry config fire_spread false          (lit blocks still burn; nothing spreads)
    /foundry build farm_hut 8 99 4 0
    /foundry debug complete                    -> "Completed order #1 ..."
    /foundry recruit                           three times; note the names

The hut covers x 6..10, z 2..6, floor y=99; its south-west corner post (oak log) is at 6 100 6.

## a. beating at the hut, and it stays out (2 min)
    /tp @s 3 100 9 facing 6 100.5 6
    /foundry blaze ignite 0.9                  -> "Fire lit at ..."
    /foundry fires                             -> 1 record

PASS:
- chat "Fire at <the hut>, <direction>!" once;
- a colonist runs to the post; status (Jade) "Put out a fire at ..."          shot fire-f4-01-beating
- within 30 s `/foundry fires` -> "Fires: 0.", and no flame block is left beside the post;
- 30 s later still "Fires: 0." and no new flame (before F4 the flame came back).
- the post is still there: `/execute if block 6 100 6 minecraft:oak_log` -> passed.

## b. a big fire and the bucket (2 min)
    /setblock -4 100 0 minecraft:chest{Items:[{Slot:0b,id:"minecraft:water_bucket",count:1}]}
    /foundry zone stockpile -5 100 -1 -3 100 1
    /setblock -9 99 0 minecraft:water
    /setblock 0 100 10 minecraft:bookshelf
    /tp @s 0 100 7 facing 0 100.5 10
    /foundry blaze ignite 1.75

PASS:
- one colonist takes the bucket and throws it (splash sound, size drops by about 1: `/foundry fires`);
- the fire is out within 60 s                                                 shot fire-f4-02-bucket
- the bucket is still in the colony (cargo or chest), empty or filled again at -9 99 0.

## c. a burning colonist (1 min)
    /foundry blaze burn <name>
    (wait 15 s)
    /foundry blaze out                         -> "Put out 0 fires and 0 burning colonists."

PASS: another colonist ran to them (status "Beat the flames off <name>"), and the count is 0.

## d. the player: punch and water (1.5 min)
Stop the colonists first: `/foundry priority <name> firefight 0` for all three.

    /setblock 0 100 10 minecraft:bookshelf
    /tp @s 0 100 8 facing 0 101 10
    /foundry blaze ignite 0.9

Punch the flame once (left click on the fire block, not on the shelf):
- the flame stays and `/foundry fires` shows the size about 0.32 lower;
- two or three more punches -> "Fires: 0.", the flame is gone and stays gone.

Light it again, then `/give @s minecraft:water_bucket` and pour it on the flame:
- `/foundry fires` -> "Fires: 0." at once, also if the water is scooped straight back up.

Agent clicks may not reach mod hooks. If a punch removes the flame and the record stays at full size,
report this step as "not provable by script" and say what `/foundry fires` showed; don't call it FAIL.

## e. bell and chat (1 min)
    /setblock 2 100 0 minecraft:bell
    /setblock 0 100 10 minecraft:bookshelf
    /tp @s 0 100 7 facing 0 100.5 10
    /foundry blaze ignite 1                    (colonists are still off firefighting)

PASS:
- the bell rings about every 5 s while the fire is up                          shot fire-f4-03-bell
- one "Fire at ..." line at the start and the next one no sooner than 30 s later;
- after `/foundry blaze out` the bell is silent.

Report a to e as PASS/FAIL with the replies. No error in the log naming `fire`, `bell` or `left_click`.
