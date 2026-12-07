# FIRE F2 step 0: engine probes (build 2ac941dae04ae84641515f16b4861185707da350, branch t3/foundry-fire-f2-engine-hooks)

One run, cap 10 minutes (about 7 expected). No camp needed. The probe cancels fire world-wide while on.
Evidence: `FIREPROBE` lines in the game log and in chat; save them with shots under evidence/fire-f2-probe-*.

## Setup (1 min)
Flat test world, cheats, **creative**. `/time set day`, `/gamerule minecraft:advance_time false`, `/difficulty peaceful`,
`/weather clear`, heal. Leave `fire_spread_radius_around_player` and `tnt_explodes` at their defaults.
Stand on open ground and write down your block position X Y Z (feet). All coordinates below are offsets; don't wander off.

    /fill X-12 Y Z-12 X+12 Y+6 Z+12 minecraft:air
    /fill X-12 Y-1 Z-12 X+12 Y-1 Z+12 minecraft:stone

## a1. block_ignite, lava
    /fill X+6 Y-1 Z-1 X+8 Y-1 Z+1 minecraft:lava
    /fill X+5 Y+1 Z-2 X+9 Y+1 Z+2 minecraft:oak_planks
    /foundry blaze probe all
    /gamerule minecraft:random_tick_speed 100
    (wait 30 s)
    /foundry blaze probe report
    /fill X+5 Y Z-2 X+9 Y+3 Z+2 minecraft:stone replace minecraft:fire
    /fill X+5 Y+1 Z-2 X+9 Y+1 Z+2 minecraft:air replace minecraft:oak_planks
    /fill X+6 Y-1 Z-1 X+8 Y-1 Z+1 minecraft:stone
    /gamerule minecraft:random_tick_speed 3

PASS: report has `ignite[lava]: N` (N >= 1); the fire fill says no blocks (0); the planks fill says 25.

## a2. block_ignite, lightning (needs Normal)
    /difficulty normal
    /fill X-8 Y-1 Z-1 X-6 Y-1 Z+1 minecraft:oak_planks
    /foundry blaze probe all
    /summon minecraft:lightning_bolt X-7 Y Z        (3 times, 3 s apart)
    (wait 3 s)
    /foundry blaze probe report
    /fill X-10 Y Z-3 X-4 Y+2 Z+3 minecraft:stone replace minecraft:fire
    /fill X-8 Y-1 Z-1 X-6 Y-1 Z+1 minecraft:stone
    /difficulty peaceful

PASS: report has `ignite[lightning]: N` (N >= 1); the fire fill says 0. Record any `lightning_strike[..]` line (the fallback hook).

## b. cancelling block_spread stops spread and burn-away (3 min), plus flint and steel
    /fill X-2 Y Z+6 X+2 Y+2 Z+10 minecraft:oak_planks hollow        (66 planks)
    /foundry blaze probe spread
    /give @s minecraft:flint_and_steel

Hold it and use it **once** on the box's near wall: block (X, Y, Z+6), north face, so fire appears at (X, Y, Z+5).
Then light the roof:

    /fill X-1 Y+3 Z+7 X+1 Y+3 Z+9 minecraft:fire
    (screenshot; wait 150 s; screenshot)
    /foundry blaze probe report
    /fill X-3 Y Z+4 X+3 Y+5 Z+11 minecraft:air replace minecraft:fire        (note the count)
    /fill X-2 Y Z+6 X+2 Y+2 Z+10 minecraft:air replace minecraft:oak_planks  (note the count)

PASS: report has `spread: N` (N >= 1), **no** `burn:` line and **no** `ignite[spread]` line; the planks fill says 66; the fire
fill says at most 10 (the ones lit; some may have aged out). `spread from:` lists positions among the lit fires
(roof Y+3, or (X, Y, Z+5)), so adoption by `from` works.
Also record: `right_click: 1` with `minecraft:flint_and_steel at [X, Y, Z+6] face ...`, and whether any
`ignite[flint_and_steel]` line shows (expected: none, the player path skips block_ignite).

## c. priming TNT from the mod
    /setblock X Y Z-9 minecraft:tnt

Look at the TNT block (from where you stand), then:

    /foundry blaze tnt

PASS: chat says `FIREPROBE prime_tnt: true`, the block is replaced by a flashing primed TNT and it explodes about 4 s later.

## End
    /foundry blaze probe off
    /gamerule minecraft:random_tick_speed 3
    /difficulty peaceful

Report each of a1, a2, b, right_click, c as PASS/FAIL with the raw FIREPROBE report lines.
If a2 or b fails, stop and report: the spec has a fallback for each (FIRE.md section 13).
