# RAIDS R3: raider movement

One game, 10 minutes at most. Evidence (chat lines quoted raw, shots) as evidence/raids-r3-*.
Unit tests cover the logic; this run proves the goals, ladder climbing, door breaking and block writes in the game.

## Setup (2 min)
Usual day/advance_time/heal setup, but `/difficulty normal` (NOT peaceful), `/gamemode creative`.

## PAD (from tests/recipes/batch3-steps.md)
    /tp @s 0 100 0
    /fill -32 100 -32 32 106 32 minecraft:air
    /fill -32 107 -32 32 113 32 minecraft:air
    /fill -32 114 -32 32 120 32 minecraft:air
    /fill -32 98 -32 32 99 32 minecraft:stone
    /kill @e[type=minecraft:item]
    /gamerule minecraft:spawn_mobs false
    /weather clear

Then widen the floor so the raiders have somewhere to start (render distance at least 12), and found:

    /gamerule minecraft:max_block_modifications 1000000
    /fill -160 100 -160 160 103 160 minecraft:air
    /fill -160 98 -160 160 99 160 minecraft:stone
    /foundry found March
    /foundry build cook_hut 8 100 8 0
    /foundry debug complete
    /kill @e[type=!minecraft:player]

A fill that fails is a setup FAIL: stop and report it.

## A. Camp fires and march (3 min)
    /foundry debug raid now 10           -> "The raid started with 10 raiders."
    /foundry debug raid state            -> "... at the camp fires ... started from X Y Z."
`/tp @s X 108 Z`, look down. Over 20 s the raiders walk about near the fires, not standing still. Shot raids-r3-stroll.
    /damage @e[tag=foundry_raid,limit=1,sort=nearest] 1 minecraft:player_attack by @s
Within 30 s they leave the fires toward the camp at 0 100 0. `/tp @s 0 110 0`; they arrive and walk around the
buildings. Shot raids-r3-arrive. Then `/kill @e[tag=foundry_raid]`.

## B. Wall: ladders and climbing (3 min)
Close the colony in (two high would already stop them; four is the test):

    /fill -20 100 -20 20 103 -20 minecraft:cobblestone
    /fill -20 100 20 20 103 20 minecraft:cobblestone
    /fill -20 100 -20 -20 103 20 minecraft:cobblestone
    /fill 20 100 -20 20 103 20 minecraft:cobblestone
    /foundry debug raid now 10
    /damage @e[tag=foundry_raid,limit=1] 1 minecraft:player_attack by @s

Expected within 3 minutes of reaching the wall: ladders (or oak leaves) appear against it and at least one raider
climbs over, or a hole is broken. Shot raids-r3-wall. Note which happened first.
    /kill @e[tag=foundry_raid]
-> the raid ends and every placed ladder and leaf is gone (holes stay: that is the REPAIR record). Shot raids-r3-restore.

## C. Door (2 min)
Refill the walls with the four fills of B, then one door in the side nearest the next raid's start
(`/foundry debug raid state` names it), for the east side:

    /setblock 20 100 0 minecraft:oak_door[half=lower,facing=west]
    /setblock 20 101 0 minecraft:oak_door[half=upper,facing=west]
    /foundry config raid_break_blocks false

A raider at the door breaks it within about 90 s (normal difficulty). Shot raids-r3-door.
Then `/difficulty peaceful` and `/foundry config raid_break_blocks true`.

Report A, B, C PASS/FAIL, any raider seen stuck in a ladder column or hanging at a wall's top, and any `foundry:`
warning lines from the log.
