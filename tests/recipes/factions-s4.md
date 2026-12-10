# FACTIONS S4: founding faction colonies in the world (growth and resettlement)

One game, 10 minutes at most, op player. Evidence (raw chat lines and screenshots) as `evidence/factions-s4-*`.

## PAD: run this at the start of EVERY game, after the usual day/peaceful/advance_time/heal setup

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
Usual day/peaceful/advance_time/heal setup, `/gamemode creative`, and PAD above, then:

    /foundry found S4Test
    /foundry config debug_faction_speed 1000

## 1. Newly founded colony built in the world (3 min)
1. With `debug_faction_speed 1000`, poll `/foundry sites founded` every few seconds until at least one faction colony appears (`[planned, 0 pieces]` or `[inhabited, ...]`).
2. Pause speed (`/foundry config debug_faction_speed 1`) as soon as a colony is founded so its initial single-piece build can be observed cleanly. Note its name, faction, and `(X, Z)`.
3. Teleport ~80 blocks away from `(X, Z)` (chunks loaded, outside `MIN_PLAYER_DIST = 48`) and wait 10 s for `colony_build::tick` to place piece 0 (`townhall`).
4. Poll `/foundry sites founded`: verify the colony is now `[inhabited, 1 pieces]` (or more if already grown).
5. Fly to `(X, Z)` and confirm the placed town hall stands on the terrain. Shot: `factions-s4-01-founded.png`.

PASS: a newly founded colony transitions from `planned` to `inhabited` and its template is physically built in the world.

## 2. Colony growth (2 min)
1. Teleport ~80 blocks away from `(X, Z)` and set `/foundry config debug_faction_speed 1000`.
2. Wait until `/foundry sites founded` shows the colony's piece count has increased (e.g. `1 pieces` -> `3+ pieces`, adding ring buildings such as house, farm, guard tower as population crosses `4 + 4 * built`).
3. Pause speed (`/foundry config debug_faction_speed 1`), fly to `(X, Z)`, and screenshot the grown colony showing the additional built structures around the town hall. Shot: `factions-s4-02-grown.png`.

PASS: piece count increases and additional ring structures are built in the world around the town hall.

## 3. Resettlement after ruin (3 min)
1. Locate the colony's `foundry_settlements:town_hall` block, switch to survival, and break it (`Ctl break` or mine it) so the colony becomes `Ruined`. Verify `/foundry sites founded` reports `[ruined, ...]`.
2. Switch back to creative, teleport ~80 blocks away from `(X, Z)`, and set `/foundry config debug_faction_speed 1000`.
3. Wait past `faction_resettle_days` (20 days) and subsequent expansion epochs until `/foundry sites founded` shows the site is no longer `ruined` (transitions to `planned` and then `inhabited` with rebuilt pieces, by the same or an enemy faction).
4. Fly to `(X, Z)` and confirm the resettled colony is rebuilt in the world. Shot: `factions-s4-03-resettled.png`.
5. Check `<world>/foundry_settlements/regions/` file count stays local to visited regions (no `.tmp`/`.bad` files).
6. Restore `/foundry config debug_faction_speed 1`.

PASS: ruining the colony marks it `ruined`, and advancing faction epochs resettles and rebuilds it in the world while region storage stays local.

## Report
Report steps 1-3 PASS/FAIL with raw `/foundry sites founded` outputs, region file count, screenshots, and any `foundry:` warning lines from the log.
