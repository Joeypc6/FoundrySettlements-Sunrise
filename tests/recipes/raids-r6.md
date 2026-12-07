# RAIDS R6: kidnapping, one-day ransom, kidnapped thoughts and raid thoughts

Not yet run on the PC. One game, 10 minutes at most. Evidence (raw chat lines, shots) as `evidence/raids-r6-*`.
Note: raider walking (`raider_goals::walk`) arrives in R3 and `/foundry ransom pay <name>` arrives in R7; until R3 is merged, raiders are teleported to the downed colonist and the way out, and part C's ransom command requires R7.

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

Any fill that fails (for example "too many blocks") is a setup FAIL: stop and report it. Found the camp only AFTER
the pad is done, on it, near 0 100 0. Everything below takes place on the pad. Where a recipe says "y=100", the
ground top is 99.

## Setup (2 min)
Usual day/advance_time/heal setup, `/difficulty normal` (NOT peaceful), `/gamemode creative`, and PAD above, then:

    /foundry found Kidnap
    /foundry recruit            (four times: A, B, C, D)
    /setblock 8 100 6 minecraft:chest
    /item replace block 8 100 6 container.0 with minecraft:emerald 64
    /item replace block 8 100 6 container.1 with minecraft:emerald 64
    /foundry zone stockpile 8 100 6 8 100 6

## A. Held-off raid thought (1 min)
    /foundry debug raid now 4
    /kill @e[tag=foundry_raid]
    /foundry menu A mood

PASS: A's mood tab lists `We held off the raid` (+6). Shot `raids-r6-held-off`.

## B. Carry and free on carrier death (2 min)
Move A, C, D to `0 100 -20` (`/foundry move A 0 100 -20`, same for C and D) so no standing defender is within 6 blocks of B.
Move B to `20 100 0` and down B:

    /foundry move B 20 100 0
    /foundry body down B
    /foundry debug raid now 12
    /foundry debug raid state            (note exit X Y Z)
    /tp @e[tag=foundry_raid] 20 100 0

Within 2 seconds, one kidnapper raider (25% of the group) picks B up (B rides the raider). Shot `raids-r6-carry`.
Kill the carrier raider (`/kill @e[tag=foundry_raid,limit=1,sort=nearest]`):

PASS: chat shows `B was freed.`, B stays in `/foundry roster`, and no kidnapped thought appears on A's mood tab.

## C. Taken on exit, kidnapped thoughts and one-day ransom (3 min)
Keep B downed at `20 100 0` with standing colonists > 6 blocks away. Once another kidnapper picks B up, teleport that carrier to the raid exit `X Y Z` (from `raid state`):

    /tp @e[tag=foundry_raid,limit=1,sort=nearest] X Y Z

PASS:
1. Chat shows `B was carried off by raiders!` and B leaves `/foundry roster`.
2. `/foundry menu A mood` shows `Colonist kidnapped` (-6) (or `My friend was kidnapped` -16 if friendly). Shot `raids-r6-taken`.
3. End the raid (`/kill @e[tag=foundry_raid]`), then advance time by 1 day (`/time add 24000`): chat shows the ransom demand for B (`60 + 10 x level` emeralds, open for one day).
4. (Once R7 is merged) `/foundry ransom pay B`: deducts the emeralds from the chest at `8 100 6`, returns B to `/foundry roster`, B's mood tab shows `Rescued` (+36), and A's mood tab removes `Colonist kidnapped` and shows `Kidnapped colonist came home` (+8). Shot `raids-r6-home`.

## D. Kidnapping off (1 min)
    /foundry config raid_kidnapping false
    /foundry body down C
    /foundry debug raid now 12
    /tp @e[tag=foundry_raid] <C's x y z>

Wait 3 seconds. PASS: no raider picks C up. Clean up with `/kill @e[tag=foundry_raid]` and `/foundry config raid_kidnapping true`.

Report A, B, C, D PASS/FAIL and any `foundry:` warning lines from the log.
