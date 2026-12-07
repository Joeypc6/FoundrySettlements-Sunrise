# Factions S2: discovery and claim gate (FEATURES row 100)

One game, 10 minutes at most, op player. The .smod is named in the lane's report.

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
the pad is done, on it, near 0 100 0. Everything below takes place on the pad unless a step teleports to a seed site.

## 1. Derived position matches `/locate` and probing caches region files (row 100)
1. `/foundry found Gate`, then `/foundry sites known` (expect: "No faction sites known yet.").
2. `/foundry sites near`: quote all 5 lines. Note the `empty_colony` coordinates `(X, Z)` and faction name `F`.
3. `/locate structure #foundry_settlements:empty_colony`: quote the line. Verify that `/locate` finds an `empty_colony`
   consistent with `/foundry sites near` (within one chunk if it is the nearest inhabited one, or note if `/locate`
   returned a closer abandoned colony).
4. Teleport to the inhabited colony from step 2: `/tp @s <X> 110 <Z>` (adjust Y to ground if needed). Wait 10 s for
   the 2/s probe budget and 256-block discovery pass.
5. `/foundry sites known`: quote the output. PASS if the site at `<X> ~ <Z>` appears with faction `F` and state
   `inhabited`.

## 2. Inhabited town hall refuses W1 claim (row 100)
1. At the inhabited colony from step 1, find its generated `foundry_settlements:town_hall` block and right-click it
   (`game_interact` on the town hall block).
2. Expect chat: `"<F> lives here."` (matching faction `F`). `/foundry sites` must still list only `Gate`.
   PASS if refused with `"<F> lives here."` and no second colony was founded.

## 3. Region file persistence and local loading (row 100)
1. Save and quit to the title.
2. Check `<world>/foundry_settlements/regions/`: verify that `r.<rx>.<rz>.json` exists for the visited region(s)
   (`rx = floor(X / 2048)`, `rz = floor(Z / 2048)`), quote its first 200 characters, verify no `.tmp` or `.bad` file
   sits beside it, and report the total file count in `regions/` (must stay local to visited regions, not hundreds).
3. Re-open the world. `/foundry sites known`: the discovered site is still listed.

## 4. Control: abandoned colony still claims when inhabited_percent is 0 (row 100)
1. `/foundry config faction_inhabited_percent 0`.
2. Teleport 3000 blocks away (`/tp @s 3000 110 3000`) and run `/locate structure #foundry_settlements:empty_colony`.
3. Teleport to that colony's town hall and right-click it. Expect it to be claimed (no `"lives here."` refusal).
4. Restore `/foundry config faction_inhabited_percent 70`.

## Report
For each numbered step: PASS or FAIL with the quoted chat and region file details. Do not report a step you did not run.
