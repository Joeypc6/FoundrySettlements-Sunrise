# KIDNAP K7b: rumours, "?" carrier, messenger, letter window, spy and betrayed sleeper

One game, 10 minutes at most, op player. Evidence (raw chat lines and screenshots) as `evidence/kidnap-k7b-*`.

## PAD: run this at the start of EVERY game, after the usual day/advance_time/heal setup

The test world is not flat. Clear a 65x65 pad around 0 100 0:

    /tp @s 0 100 0
    /fill -32 100 -32 32 106 32 minecraft:air
    /fill -32 107 -32 32 113 32 minecraft:air
    /fill -32 114 -32 32 120 32 minecraft:air
    /fill -32 98 -32 32 99 32 minecraft:stone
    /kill @e[type=minecraft:item]
    /gamerule minecraft:spawn_mobs false
    /weather clear

## Setup (1 min)
Usual day/advance_time/heal setup, `/difficulty easy`, `/gamemode creative`, and PAD above, then:

    /foundry found KidnapK7b
    /foundry recruit            (five times: A, B, C, D, E)
    /foundry build warden_hut 8 100 8 0
    /foundry debug complete
    /foundry build medievaloak.prison1 20 100 -18 0
    /foundry debug complete
    /foundry priority A warden 1
    /setblock 0 100 6 minecraft:chest
    /foundry zone stockpile 0 100 6 0 100 6
    /item replace block 0 100 6 container.0 with minecraft:emerald 64

## A. Rumour, messenger "?" carrier and letter window (2 min)
1. `/foundry captive take B 6` and `/foundry captive rumour B`.
2. `/foundry captive age B 24` (past `captive_rumour_wait_hours`) and wait 12 s for the social pass so a `Messenger` arrives when no caravan or traveller is present.
3. Verify the `Messenger` entity's nameplate starts with `"? "` (`? Messenger`). Shot: `kidnap-k7b-01-messenger-qmark.png`.
4. Right-click the `"? Messenger"` (`interact-entity`). Verify the rumour letter is delivered in chat and `Screen::Letter` opens showing B's outpost coordinates, distance/direction, guard count, days left, and spy buttons. Shot: `kidnap-k7b-02-letter.png`.
5. Also verify a caravan carrier gets the `"?"` mark: `/foundry captive take C 6`, `/foundry captive rumour C`, `/foundry caravan`, wait 12 s, and confirm the lead trader's nameplate starts with `"? "`.

PASS: messenger spawns after the wait with `"? "` nameplate, right-click delivers the letter and opens the parchment letter window, and a caravan carrier also receives `"? "`.

## B. Spy offer and verdict on the Social tab (2 min)
1. Run `/foundry captive sleeper B 1` on B's open outpost.
2. Open B's letter (`/foundry captive letter B`) and click `"Pay 20 emeralds"`.
3. Wait 2 s: verify stockpile emeralds decreased by 20 (`64 -> 44`) and the letter shows `"B has been turned"`.
4. Open A's Social tab (`/foundry menu A social`): verify the `"Taken"` section shows B's spy verdict (`"B has been turned"`). Shot: `kidnap-k7b-03-social-spy.png`.

PASS: spy charges once (20 emeralds), letter shows the exact verdict, and the Social tab shows the spy verdict under Taken.

## C. Betrayed sleeper: turned raider downed & captured, and killed as corpse (4 min)
1. Take `D` and `E` (`/foundry captive take D 6`, `/foundry captive take E 6`), reveal both (`/foundry captive reveal D`, `/foundry captive reveal E`), and mark both as unspied sleepers (`/foundry captive sleeper D 1`, `/foundry captive sleeper E 1`).
2. Rescue `D` and `E` from their outposts (read coordinates from `/foundry captives`, teleport near the outpost, wait for it to build, clear guards, right-click the caged captive to escort, return to `0 100 0` until both are back on `/foundry roster`).
3. Ensure `/difficulty easy`, then betray `D`: `/foundry captive fate D betray`. Verify chat `"D has turned on you!"`, `D` leaves `/foundry roster`, and a `foundry_settlements:turned_raider` with tag `foundry_sleeper_betrayal` spawns.
4. Down `D` (deal non-lethal `player_attack` damage down to `< 1` HP so `NoAI: 1b` downed state triggers). Shot: `kidnap-k7b-04-betrayed-downed.png`.
5. Wait for a colonist/warden to carry downed `D` to the prison cot. Verify `/foundry prisoners` lists `D` (`was_colonist`, free cells decreased by 1). Shot: `kidnap-k7b-05-betrayed-captured.png`.
6. Betray `E`: `/foundry captive fate E betray`, then kill the spawned `turned_raider`. Verify `/foundry corpses` lists `E` (`Fresh`) and the corpse is visible in the world. Shot: `kidnap-k7b-06-betrayed-corpse.png`.

PASS: betrayed sleeper `D` turns into a `turned_raider`, can be downed and captured into prison; betrayed sleeper `E` leaves a named corpse when killed.

## Report
Report A-C PASS/FAIL with raw chat lines, screenshots, and any `foundry:` warning lines from the log.
