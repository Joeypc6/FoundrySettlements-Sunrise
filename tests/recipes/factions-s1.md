# Factions S1: sites core (FEATURES row 100)

One game, 10 minutes at most, op player. The .smod is named in the lane's report.

Note: S1 implements the pure core (`core/sites.rs`, `core/expansion.rs`): `random_spread` candidate derivation, seed owners and names, `Site`, `RegionState`, closed-form lazy `advance`, and per-region 10-day founding/resettlement epochs. Region-file I/O, discovery and building founded sites in the world arrive in S2 and S4; this PC recipe proves that S1 keeps `/foundry debug sites` and `/locate` chunk alignment intact and that all faction expansion rules are live.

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
the pad is done, on it, near 0 100 0.

## 1. Seed candidate maths matches `/locate` (row 100, FACTIONS-EVO 5.1/5.2)

1. Stand at `0 100 0` and run `/foundry debug sites`.
   Expect five lines, one per structure set (`empty_colony`, `amazon_camp`, `barbarian_camp`, `desert_camp`, `ship`):
   `<set>: <faction name> at X ~ Z (N blocks)` or `<set>: no held site within 5000 blocks`. Quote all five lines raw.
2. Cross-check each set with vanilla `/locate`:
   - `/locate structure #foundry_settlements:empty_colony`
   - `/locate structure #foundry_settlements:amazon_camp`
   - `/locate structure #foundry_settlements:barbarian_camp`
   - `/locate structure #foundry_settlements:desert_camp`
   - `/locate structure #foundry_settlements:ship`
3. For `amazon_camp`, `barbarian_camp`, `desert_camp` and `ship`, compare the chunk coordinates `floor(x / 16)` and
   `floor(z / 16)` of `/locate` against `/foundry debug sites`. PASS if every set found within 5000 blocks lands in
   the exact same chunk (`X, Z` is the chunk centre `cx*16+8, cz*16+8`, so up to 8 blocks from `/locate`'s chunk corner).
   For `empty_colony`, `/locate` may report a nearer abandoned colony (which `debug sites` skips); if `debug sites`
   reported one, teleport near it (`/tp @s X 150 Z`) and run `/locate structure #foundry_settlements:empty_colony` to
   confirm the structure sits in that exact chunk.

## 2. Seed inhabited percent rule affects `debug sites`

1. Return to `0 100 0`. Run `/foundry config faction_inhabited_percent 0`, then `/foundry debug sites`.
   PASS: `empty_colony` now says `empty_colony: no held site within 5000 blocks` (all abandoned), while the four
   camp/ship sets keep their held sites unchanged.
2. Restore `/foundry config faction_inhabited_percent 70` and run `/foundry debug sites` again.
   PASS: `empty_colony` returns to the exact same faction and coordinates as in step 1.

## 3. Faction expansion rules and reload compat

1. Check the S1 rules are readable and accept their documented defaults:
   - `/foundry config faction_expansion_days` (expect `10`)
   - `/foundry config faction_expansion_percent` (expect `15`)
   - `/foundry config faction_resettle_days` (expect `20`)
   - `/foundry config debug_faction_speed` (expect `1`)
2. Save and quit to title, then reopen the world. Run `/foundry debug sites` at `0 100 0` again.
   PASS: identical five lines and no `ERROR` or `panic` in the log.

## Report
For each numbered step: PASS or FAIL with the quoted chat. Do not report a step you did not run.
