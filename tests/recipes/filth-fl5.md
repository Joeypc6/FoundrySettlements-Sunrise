# FILTH FL5: Weathering and gore-aware stains (rows 104, 107)

One game, at most 10 minutes. Day, peaceful, `advance_time` false, player healed.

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

## Part A: Weathering in rain (row 104)

1. Setup a colony and a finished building with an enclosed room:
       /gamemode creative
       /tp @s 0 100 0
       /foundry found Weather
       /foundry config filth_tracking_percent 0
       /foundry build cook_hut 8 100 8 0
       /foundry debug complete
   Wait 5 s and confirm `/foundry rooms` lists the cook's hut room.
2. Place level 1 blood inside the cook's hut (stand inside its 3x3 interior floor, e.g. at `10 101 10` or whichever interior floor cell `/foundry rooms` covers):
       /tp @s 10 101 10
       /foundry filth add blood 1
   Verify `/foundry filth` reports 1 blood cell and a room cleanliness line (not "You are not in a room.").
3. Place level 1 blood and level 1 ash outdoors, within 8 blocks of `5 100 10`:
       /tp @s 4 100 10
       /foundry filth add blood 1
       /tp @s 4 100 12
       /foundry filth add ash 1
   Verify with `/execute if block` that all three filth blocks are present:
       /execute if block 4 100 10 foundry_settlements:filth[kind=blood,level=1]
       /execute if block 4 100 12 foundry_settlements:filth[kind=ash,level=1]
4. Turn rain on and run one weathering step from `6 100 10` (within 8 blocks of all three cells):
       /weather rain
       /tp @s 6 100 10
       /foundry filth weather
   PASS:
   - Reply reads `Weathering changed 1 filth cells`.
   - Outdoor blood at `4 100 10` is gone (`/execute if block 4 100 10 minecraft:air` passes).
   - Outdoor ash at `4 100 12` stays (`/execute if block 4 100 12 foundry_settlements:filth[kind=ash,level=1]` passes).
   - Indoor blood inside the cook's hut stays (`/foundry filth` still counts 1 blood cell and 1 ash cell).
5. Check the guide page:
       /foundry guide filth
   PASS: shows the "Filth and cleaning" title and 4 lines with Back / Contents / Next links.

## Part B: Gore-aware stains and live remesh (row 107)

1. Clear weather and place four level 5 stains side by side on the stone pad:
       /weather clear
       /tp @s -4 100 0
       /foundry filth add blood 5
       /tp @s -4 100 2
       /foundry filth add insect_blood 5
       /tp @s -4 100 4
       /foundry filth add bile 5
       /tp @s -4 100 6
       /foundry filth add vomit 5
2. Stand at `-2 102 3` looking down at `-4 100 3` so all four stains are in view.
   - With **Gore ON** (default): take screenshot `fl5-gore-on.png`.
     PASS: `blood` is dark red, `insect_blood` is yellow-green, `bile` is murky olive, `vomit` is greenish.
3. Open `Options > Mods > Foundry Settlements` and toggle **Gore** to **OFF**, then return to the game (no restart, no chunk reload).
   - Wait 2 s and take screenshot `fl5-gore-off.png` from the same spot.
     PASS: `blood`, `insect_blood`, and `bile` all turn neutral grey (`#7A7570`) without restarting; `vomit` keeps its greenish colour.
4. Toggle **Gore** back to **ON** and return to the game.
   - Wait 2 s and take screenshot `fl5-gore-on-again.png`.
     PASS: `blood` returns to red, `insect_blood` to yellow-green, `bile` to olive without restarting.
