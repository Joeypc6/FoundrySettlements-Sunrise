# RAIDS R4b: raider torches, fire archers, and pharaoh arrows

Not yet run on the PC. One game, 10 minutes at most. Evidence (raw chat lines, shots) as `evidence/raids-r4b-*`.

## PAD: run this at the start of EVERY game, after the usual day/advance_time/heal setup (use `/difficulty normal`, NOT peaceful)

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

    /difficulty normal
    /gamemode creative
    /foundry found ArsonTest
    /foundry build cook_hut -20 100 -20 0
    /foundry debug complete
    /foundry config arson true
    /foundry config fire_spread false
    /fill 10 100 8 10 102 12 minecraft:oak_planks

## A. Torch carriers (size >= 8, off-hand torch, 40 ticks at wall, 600-tick cooldown) (3 min)

    /foundry debug raid now 10
    /foundry debug raid state
    /tp @e[tag=foundry_raid] 9 100 10

1. Hit one raider lightly to end preparation:
       /damage @e[tag=foundry_raid,limit=1,sort=nearest] 1 minecraft:player_attack by @s
2. Inspect the raiders: 2 of the 10 carry a `minecraft:torch` in their off hand. Shot `raids-r4b-torch-carrier`.
3. Keep the torch carriers beside the plank wall (`9 100 10`) for 3-4 seconds (40 ticks per attempt, 35% per carrier; with 2 carriers, 58% on the first wave; if neither lights, teleport again or wait 30 s for the 600-tick cooldown).
4. Run `/foundry fires`: expect at least 1 fire on `minecraft:oak_planks` at `10 100..101 8..12`, cause `Raider`, size ~0.2. Shot `raids-r4b-torch-fire`.
5. Clean up: `/foundry blaze out` and `/kill @e[tag=foundry_raid]`.

## B. Pharaoh burning arrows (3 min)

    /foundry debug raider egyptian chief
    /tp @e[type=foundry_settlements:pharao,limit=1] 4 100 10
    /gamemode survival

1. Stand behind the plank wall at `12 100 10` so the Pharaoh shoots arrows into the oak planks at `10 100..102 8..12`.
2. Observe the arrows flying on fire (3 s burn). Shot `raids-r4b-pharaoh-arrow`.
3. After 4-6 arrows hit the oak planks, run `/foundry fires`: expect a fire record on the oak planks (`Cause::Raider`, `0.5 x flam` = 50% per hit).
4. Switch back to `/gamemode creative` and `/foundry blaze out`.

## C. `arson false` disables both torches and burning arrows (2 min)

    /foundry config arson false
    /gamemode survival

1. Stand behind the plank wall at `12 100 10` while the Pharaoh shoots 6 arrows into the planks.
2. Observe arrows are NOT on fire, and `/foundry fires` reports 0 fires.
3. `/gamemode creative`, `/kill @e[type=foundry_settlements:pharao]`, `/foundry config arson true`.

Report A, B, C PASS/FAIL, raw `/foundry fires` output, and any `foundry:` warning lines from the log.
