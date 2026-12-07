# RAIDS R4: raider fate

Not yet run on the PC. One game, 10 minutes at most. Evidence (raw chat lines, shots) as evidence/raids-r4-*.
Fleeing raiders do not walk until R3's `raider_goals::walk` is merged: here they are teleported to the way out.

## Setup (3 min)
Usual day/advance_time/heal setup, but `/difficulty normal` (NOT peaceful), `/gamemode creative`. Then the PAD of
tests/recipes/batch3-steps.md, then:

    /gamerule minecraft:max_block_modifications 1000000
    /fill -80 100 -80 80 106 80 minecraft:air
    /fill -80 98 -80 80 99 80 minecraft:stone
    /foundry found Fate
    /foundry build medievaloak.prison1 8 100 8 0
    /foundry debug complete
    /foundry recruit            (twice)

A fill or build that fails is a setup FAIL: stop and report the line.

## A. A body, and the loot table's drops (2 min)
    /foundry debug raid now 10
    /foundry debug raid state            note X Y Z (the way out)
    /tp @e[tag=foundry_raid] 20 100 0
    /kill @e[type=minecraft:item]
    /kill @e[tag=foundry_raid,limit=1]
    /foundry corpses                     -> one entry named Barbarian / Pirate / Mummy / Norse raider / Amazon
    /execute if entity @e[type=minecraft:item,nbt={Item:{id:"minecraft:rotten_flesh"}}]   -> Test failed
    /execute if entity @e[type=minecraft:item,nbt={Item:{id:"minecraft:bone"}}]           -> Test failed

Shot raids-r4-corpse (the corpse marker).

## B. Downed, then captured (3 min)
Empty hand. Pick one raider, read its health, then take about 80% of it:

    /data get entity @e[tag=foundry_raid,limit=1,sort=nearest] Health
    /damage @e[tag=foundry_raid,limit=1,sort=nearest] <0.8 x Health> minecraft:player_attack by @s

Within a second it lies flat on its back, does not move or attack; Jade says "Downed". Shot raids-r4-downed.
(About 1 in 10 dies of the roll instead: do it again with the next one.)
Then a colonist takes it: `/foundry roster` shows "Taking a downed ... to the prison", and it ends up in a cell
as a prisoner. Shot raids-r4-capture. `/foundry corpses` has no new entry for it.

## C. Flight and loot (2 min)
    /setblock 20 100 4 minecraft:chest
    /item replace block 20 100 4 container.0 with minecraft:bread 64
    /foundry zone stockpile 20 100 4 20 100 4
    /kill @e[tag=foundry_raid,limit=6]       (7 or more of 10 gone in all)
    (wait 3 s)
    /data get block 20 100 4 Items           -> empty: a raider within 20 blocks took the stack
    /tp @e[tag=foundry_raid] X Y Z           (the way out)

-> within a second they are gone without bodies, chat "Fleeing raiders made off with supplies from your stockpile.",
and the raid ends once no standing raider is left.

## D. Only if time remains: environment floor
    /foundry debug raid now 5            then at once, before the march:
    /damage @e[tag=foundry_raid,limit=1] 3 minecraft:cactus      -> "Target is invulnerable..." / health unchanged

Report A, B, C PASS/FAIL, whether the downed raider is DRAWN lying, and any `foundry:` warning lines from the log.
