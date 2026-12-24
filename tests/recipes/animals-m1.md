# ANIMALS M1: mob rules (FEATURES row 134, spec 9A)

Scripted: `tests/pc/animals-362.ps1` with `$env:ANIMALS_PART=3` covers 1, 2, 3.1 to 3.4, 4 and 5. The creeper of 3.5 is by hand.

One game, 10 minutes at most, op player. The .smod is named in the lane's report.

Note: M1 implements per-mob behaviour (`vanilla`, `neutral`, `harmless`) and per-reason-group spawn switches (`natural`, `spawner`, `event`) from the `foundry_settlements:mob_rules` data map overlaid with saved `/foundry config mob ...` overrides, plus runtime provoked tracking and the 10-tick target driver.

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

## 1. Data map default and command guards

1. Run `/foundry config mob minecraft:creeper`.
   PASS: chat prints `minecraft:creeper: behaviour=neutral, spawn: natural=on, spawner=on, event=on`.
2. Run `/foundry config mob minecraft:player behaviour harmless` and `/foundry config mob foundry_settlements:colonist behaviour harmless`.
   PASS: both are refused (`cannot be changed with mob rules`).

## 2. Spawn switch (`natural off`) vs `/summon` and spawn egg

1. Run:
   - `/difficulty easy`
   - `/time set midnight`
   - `/gamerule minecraft:advance_time true`
   - `/foundry config mob minecraft:zombie spawn natural off`
   - `/gamerule minecraft:spawn_mobs true`
2. Wait 30 s around the pad (outside the lit area, or dim the pad) so night mobs spawn naturally.
   PASS: other night mobs (skeletons, spiders, creepers) may spawn, while `/execute if entity @e[type=minecraft:zombie]` fails (no natural zombies).
3. Run `/summon minecraft:zombie ~4 ~ ~`.
   PASS: the zombie spawns (`/execute if entity @e[type=minecraft:zombie]` succeeds).
4. Give yourself a zombie spawn egg (`/give @s minecraft:zombie_spawn_egg`) and use it on the pad.
   PASS: the second zombie spawns (spawn eggs and `/summon` are never blocked by mob rules).
5. Clean up: `/kill @e[type=minecraft:zombie]`, `/gamerule minecraft:spawn_mobs false`, `/gamerule minecraft:advance_time false`, `/time set day`, `/foundry config mob minecraft:zombie spawn natural default`.

## 3. Neutral behaviour and provoked expiry

1. Prepare:
   - `/difficulty easy`
   - `/foundry config mob minecraft:zombie behaviour neutral`
   - `/gamemode survival`
   - `/effect give @s minecraft:resistance 600 4 true`
   - `/summon minecraft:zombie ~3 ~ ~ {PersistenceRequired:1b,ArmorItems:[{},{},{},{id:"minecraft:leather_helmet",count:1}]}`
2. Stand 3 blocks from the zombie for 30 s without hitting it.
   PASS: the zombie does not chase or attack you.
3. Punch the zombie once with an empty hand.
   PASS: the zombie immediately targets and chases/attacks you.
4. Pillar up 4 blocks (out of melee reach, within 32 blocks) and wait 35 s without hitting it again.
   PASS: after 30 s (600 ticks) from the last hit, the zombie drops its target and wanders away.
5. Check default creeper neutrality: `/summon minecraft:creeper ~3 ~ ~` and stand beside it for 30 s untouched.
   PASS: the creeper does not approach or swell. Clean up with `/kill @e[type=minecraft:creeper]`.

## 4. Harmless behaviour and reload persistence

1. With the zombie from step 3 still present, run `/foundry config mob minecraft:zombie behaviour harmless`.
2. Stand beside it, punch it once, and wait 10 s.
   PASS: it does not target you and deals no damage.
3. Save and quit to title, then reopen the world.
4. Run `/foundry config mob minecraft:zombie`.
   PASS: chat still reports `behaviour=harmless, spawn: natural=on, spawner=on, event=on` and no `ERROR` or `panic` in the log.
5. Restore `/foundry config mob minecraft:zombie behaviour default` and `/kill @e[type=minecraft:zombie]`.
   PASS: `/foundry config mob minecraft:zombie` reports `behaviour=vanilla, spawn: natural=on, spawner=on, event=on`.

## Report
For each numbered step: PASS or FAIL with the quoted chat. Do not report a step you did not run.
