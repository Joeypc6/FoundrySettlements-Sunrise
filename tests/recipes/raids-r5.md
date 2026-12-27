# RAIDS R5: guards and shelter

One game, 10 minutes at most. Evidence (raw `/foundry roster` lines, shots) as evidence/raids-r5-*.
Not testable here: alerts (R3 calls them) and `/foundry rally` (R7). Raiders do not march yet (R3), so they are teleported in.

## Setup (3 min)
Usual day/advance_time/heal setup, but `/difficulty normal` (NOT peaceful), `/gamemode creative`. Then the PAD of
tests/recipes/batch3-steps.md, then:

    /gamerule minecraft:max_block_modifications 1000000
    /fill -80 100 -80 80 106 80 minecraft:air
    /fill -80 98 -80 80 99 80 minecraft:stone
    /foundry found Guard
    /foundry build guard_hut 8 100 8 0
    /foundry debug complete
    /foundry build guard_hut -10 100 8 0
    /foundry debug complete
    /setblock -4 100 -8 minecraft:red_bed[part=foot,facing=south]
    /setblock -4 100 -7 minecraft:red_bed[part=head,facing=south]
    /foundry recruit            (three times: A, B, C from /foundry roster)
    /foundry hire A guard
    /foundry hire B guard

A fill or a hire that fails is a setup FAIL: stop and report the line. C stays a civilian.

## A. Civilians shelter, guards stay up (3 min)
    /foundry debug raid now 1          -> "The raid started with 2 raiders."
    (wait 5 s)
    /foundry roster

C: "Sheltering at home", standing by the bed. Shot raids-r5-shelter.

    /time set 14000
    (wait 20 s)

A and B are not asleep and not "Going to bed"; C is in the bed. Then `/time set 1000`: C stands by the bed again.

## B. Roster threats and doubling up (2 min)
    /tp @e[tag=foundry_raid,limit=1] 60 100 0
    (wait 5 s)
    /foundry roster

Both A and B: "Fighting the ..." although the raider is 60 blocks out (the old scan stops at 32). Both run to it.
Shot raids-r5-double. `/execute if entity @e[tag=foundry_raid]` shows how many are left.

## C. Hold stance (2 min)
    /kill @e[tag=foundry_raid]
    /foundry debug raid now 1

Open A's guard tower, set "Guard stance" to "Hold position". Within 5 s `/foundry roster`: A "Holding the post" at its
hut, B not. Shot raids-r5-hold.

## D. The end (1 min)
    /kill @e[tag=foundry_raid]
    (wait 5 s)
    /foundry roster

Nobody is "Sheltering at home" or "Holding the post"; work and sleep go on as before. `/difficulty peaceful`.

Report A to D PASS/FAIL and any `foundry:` warning lines from the log.
