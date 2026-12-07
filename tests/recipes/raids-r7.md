# RAIDS R7 + doctor exemption: PC recipe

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

## Setup (on the pad)
1. `/gamemode creative`
2. `/foundry found RaidCmd`
3. `/foundry recruit` three times; call the colonists A, B and C (from `/foundry roster`).
4. Place two beds for B and C and a guard hut for A:
   - `/setblock 4 100 4 minecraft:red_bed[facing=north,part=foot]`
   - `/setblock 4 100 3 minecraft:red_bed[facing=north,part=head]`
   - `/setblock 8 100 4 minecraft:red_bed[facing=north,part=foot]`
   - `/setblock 8 100 3 minecraft:red_bed[facing=north,part=head]`
   - `/foundry build guard_hut -8 100 4 0` then `/foundry debug complete`
   - `/foundry hire A guard`
   - `/foundry priority B doctor 1`
5. Wait 30 s so the camp scan sees the beds.

## 1. Guide page and config keys
1. `/foundry guide raids`
   Expect title `== Raids and defence ==` and 5 lines covering raids, guards/rally, civilians sheltering and the doctor exemption, `/foundry raid(s)` commands, and the raid `/foundry config` keys.
2. `/foundry config raid_doctors_shelter` -> expect `raid_doctors_shelter = false`.
3. `/foundry config raid_difficulty 11` -> expect refusal naming `0` and `10`.
4. `/foundry config raid_difficulty 5` -> expect `raid_difficulty = 5`.

## 2. Status and per-camp toggle
1. `/foundry raids status` -> expect the raid level / beds / difficulty / nights line and the chance line.
2. `/foundry raids off` -> expect `Raids are now off for RaidCmd.`
3. `/foundry raids status` -> expect `Raids are off for this colony.`
4. `/foundry raids on` -> expect `Raids are now on for RaidCmd.`

## 3. Doctor during raid (default exempt, owner-overridable)
1. `/difficulty normal`
2. Give C a treatable wound (for example `/foundry body hurt C left_leg 4 cut` or hit C once lightly) so B has a patient to treat inside the shelter.
3. `/foundry raid barbarian 4` -> expect `The raid started with 4 raiders.`
4. Wait 20 s, then check `/foundry info B` and `/foundry info C`:
   - C's status is `Sheltering at home` near `8 100 4`.
   - B (doctor) is NOT `Sheltering at home` and continues treating C.
5. Override the rule: `/foundry config raid_doctors_shelter true`. Wait 20 s and check `/foundry info B`:
   - B now shelters (`Sheltering at home`).
6. Restore the default: `/foundry config raid_doctors_shelter false`.

## 4. Rally, end raid, peaceful refusal, and ransom stub
1. `/tp @s 12 100 12` then `/foundry rally` -> expect `Rallied 1 guards to your position.`
2. `/foundry raid end` -> expect `The raid has been ended.`
3. `/foundry raid end` again -> expect `No raid is under way.`
4. `/difficulty peaceful` then `/foundry raid barbarian 4` -> expect `There are no raids on peaceful.`
5. `/difficulty normal`
6. `/foundry ransom pay C` -> expect `Ransom is not available yet.`

PASS: every expected line above matches, B stays on duty during the raid with `raid_doctors_shelter = false` and shelters when `raid_doctors_shelter = true`.
