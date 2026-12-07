# FILTH FL3: effects (build the commit under test)

One run, cap 10 minutes (about 6 expected). Evidence under evidence/filth-fl3-*.
Probes: the transient speed modifier on players and colonists; rooms reacting to filth.

## Setup (2 min)
Flat test world, cheats. `/time set day`, `/gamerule minecraft:advance_time false`, `/difficulty peaceful`,
`/gamerule minecraft:spawn_mobs false`, `/weather clear`, heal. Ground top at y=99 (adjust all y if not).

    /gamemode creative
    /tp @s 0 100 0
    /foundry found filthfx
    /foundry config filth_tracking_percent 0
    /foundry build cook_hut 8 100 8 0
    /foundry debug complete
    /foundry rooms

PASS to go on: `/foundry rooms` lists a kitchen. Stand inside it for part a.

## a. kitchen: labels and poisoning
    /foundry filth kitchen             -> cleanliness 0.00 or higher (Clean), 0.0% of batches
    /foundry filth add blood 1
    /foundry filth kitchen             -> (Dirty or, in the 3x3 hut, Very dirty at about -1.11), **0.0%**
    /foundry filth clear
    /foundry filth fill vomit
    /foundry filth kitchen             -> about -15 (Very dirty), **5.0%**        shot filth-fl3-01-kitchen
    /foundry rooms open                -> the window shows "Very dirty"           shot filth-fl3-02-window
    /foundry filth clear
    /foundry filth kitchen             -> Clean, 0.0% again

PASS: every reply as marked. Also check one reply in de_de (`Sehr schmutzig`) if the language is easy to switch.

## b. rubble slows the player
    /fill -20 99 20 20 99 24 minecraft:oak_planks
    /tp @s -18 100 22
    /gamemode survival
    /foundry filth add rubble 1
    /attribute @s minecraft:movement_speed modifier value get foundry_settlements:rubble   -> -0.15
    /foundry filth add rubble 5        (the same cell thickens to 5)
    /attribute @s minecraft:movement_speed modifier value get foundry_settlements:rubble   -> -0.3
    /tp @s ~3 ~ ~
    /attribute @s minecraft:movement_speed modifier value get foundry_settlements:rubble   -> no such modifier

Walk test (optional, if input is scripted): hold forward for 2 s from the same spot with and without a
3-cell rubble strip; with rubble the distance is clearly shorter.

## c. the rule spares players, not colonists
    /tp @s -18 100 22                  (back on the rubble)
    /foundry config rubble_slows_players false
    /attribute @s minecraft:movement_speed modifier value get foundry_settlements:rubble   -> no such modifier
    /foundry recruit                   (or the usual test recruit; then stand it on the rubble:)
    /tp @e[type=foundry_settlements:colonist,limit=1] -18 100 22
    /attribute @e[type=foundry_settlements:colonist,limit=1] minecraft:movement_speed modifier value get foundry_settlements:rubble   -> -0.3

Read within a second of the teleport (the colonist walks off).

    /foundry config rubble_slows_players true
    /attribute @s minecraft:movement_speed modifier value get foundry_settlements:rubble   -> -0.3

## d. relog
Quit to title on the rubble, reopen: the same `/attribute` reads -0.3 again within a second (the modifier is
transient and set anew). Step off: gone.

Report a-d as PASS/FAIL with the replies. No error in the log naming `movement_speed` or `filth`.
