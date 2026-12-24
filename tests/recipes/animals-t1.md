# ANIMALS T1: player taming, revenge, orders, offspring and conversion (FEATURES row 120)

Scripted: `tests/pc/animals-362.ps1` with `$env:ANIMALS_PART=3` covers 1.3 to 1.5, 4, 5, the pig of 6, 7 and 8; `ANIMALS_PART=4` covers 2, 3 and the mooshroom of 6. Every sound is by hand. Section 2 now refuses a standing spider with "can only be tamed while downed".

One game, 10 minutes at most, op player. The `.smod` is named in the lane's report.

## PAD: run this at the start of EVERY game, after the usual day/peaceful/advance_time/heal setup

The test world is not flat. Pale moss carpets keep colonists busy ("Pick up pale_moss_carpet"), and lava in a cave
lights world fires ("vine at -49 43 46, cause Lava"). Clear a 65x65 pad around 0 100 0:

    /tp @s 0 100 0
    /fill -32 100 -32 32 106 32 minecraft:air
    /fill -32 107 -32 32 113 32 minecraft:air
    /fill -32 114 -32 32 120 32 minecraft:air
    /fill -32 98 -32 32 99 32 minecraft:stone
    /kill @e[type=item]
    /gamerule minecraft:spawn_mobs false
    /weather clear

Any fill that fails is a setup FAIL. Run all animal steps on this pad near 0 100 0.

## 1. Player taming, cooldown and persistence (row 120)
1. `/foundry config tame_revenge_percent 0`, `/foundry config player_tame_skill 20`.
2. `/summon minecraft:cow 2 100 0`, `/give @s minecraft:wheat 16`.
3. Sneak + right-click the cow with wheat.
   Expected: chat says `You tamed Cow.`; `/data get entity @e[type=minecraft:cow,limit=1,sort=nearest] Tags` contains
   `"foundry.tamed"`.
4. Save and quit to the title, then re-open the world.
   Expected: `/data get entity @e[type=minecraft:cow,limit=1,sort=nearest] Tags` still contains `"foundry.tamed"`.
5. Cooldown check: `/foundry config player_tame_skill 0`, `/summon minecraft:horse 4 100 0`, `/give @s minecraft:apple 4`.
   Sneak + right-click the horse with an apple until it fails (`Horse was not won over.`). Sneak + right-click again
   immediately: chat says `Horse is not ready to be tamed again yet.` and no apple is consumed.
6. Reset skill: `/foundry config player_tame_skill 8`.

## 2. Hostile taming refusal before R1 (row 120)
1. `/difficulty easy`, `/effect give @s minecraft:resistance infinite 4 true`, `/effect give @s minecraft:regeneration infinite 4 true`.
2. `/summon minecraft:spider 4 100 4 {NoAI:1b}`, `/give @s minecraft:spider_eye 4`.
3. Sneak + right-click the spider with a spider eye.
   Expected: chat says `Hostile creatures cannot be tamed yet.` and the spider does not gain `"foundry.tamed"`.
4. `/kill @e[type=minecraft:spider]`.

## 3. Revenge on failed taming (row 120)
1. Install a small test data pack in the world's `datapacks/` folder with
   `data/foundry_settlements/data_maps/entity_type/animal.json` overriding `minecraft:pig` to
   `{ "wildness": 0.99, "revenge_tame": 1.0, "foods": ["minecraft:carrot"] }`, then `/reload`.
2. `/difficulty easy`, `/foundry config tame_revenge_percent 100`, `/foundry config player_tame_skill 0`.
3. Switch to survival (`/gamemode survival`) with resistance 5 + regeneration 5 still active, `/summon minecraft:pig 3 100 0`,
   `/give @s minecraft:carrot 4`.
4. Sneak + right-click the pig with a carrot.
   Expected: chat says `Pig turns on you!`, and the pig chases and strikes the player over the next 10 seconds.
5. `/gamemode creative`, `/kill @e[type=minecraft:pig]`, `/foundry config player_tame_skill 8`.

## 4. Vanilla wolf taming adoption (row 120)
1. `/summon minecraft:wolf 2 100 3`, `/give @s minecraft:bone 16`.
2. Plain right-click with bones until vanilla taming succeeds (hearts + collar).
   Expected: `/data get entity @e[type=minecraft:wolf,limit=1,sort=nearest] Tags` contains `"foundry.tamed"`.

## 5. Born tame offspring (row 120)
1. `/foundry config player_tame_skill 20`.
2. Summon two cows at `0 100 6` and `1 100 6`, tame both (sneak + wheat or `/foundry animal tame` beside each).
3. Plain right-click both tamed cows with wheat so they breed and spawn a calf.
   Expected: `/data get entity @e[type=minecraft:cow,nbt={Age:-24000},limit=1,sort=nearest] Tags` (or the baby cow's Tags)
   contains `"foundry.tamed"`.

## 6. Conversion veto and mooshroom shear veto (row 120)
1. `/summon minecraft:pig -4 100 0`, stand beside it, `/foundry animal tame`.
2. `/summon minecraft:lightning_bolt -4 100 0`.
   Expected: `/execute if entity @e[type=minecraft:pig,distance=..10]` passes and
   `/execute if entity @e[type=minecraft:zombified_piglin,distance=..10]` fails (the tamed pig did not convert).
3. `/summon minecraft:mooshroom -4 100 4`, stand beside it, `/foundry animal tame`, `/give @s minecraft:shears 1`.
4. Right-click the tamed mooshroom with shears.
   Expected: the mooshroom remains a mooshroom and does not convert into a cow.

## 7. Tamed undead daylight burn and Peaceful despawn (row 120)
1. `/difficulty easy`, `/time set 6000`.
2. `/summon minecraft:zombie -6 100 0`, stand beside it, `/foundry animal tame`.
3. Wait 5 seconds in direct sunlight.
   Expected: zombie does not burn (`Fire` stays `<= 0` via `/data get entity @e[type=minecraft:zombie,limit=1,sort=nearest] Fire`).
4. `/foundry config tamed_undead_burn true`, wait 3 seconds.
   Expected: zombie catches fire in sunlight (`Fire > 0`). Reset `/foundry config tamed_undead_burn false`.
5. `/difficulty peaceful`, wait 3 seconds.
   Expected: `/execute if entity @e[type=minecraft:zombie,distance=..16]` still passes (tamed zombie did not despawn).

## 8. Release (row 120)
1. Stand beside a tamed cow and run `/foundry animal release`.
   Expected: chat says `Done.` and `/data get entity @e[type=minecraft:cow,limit=1,sort=nearest] Tags` no longer contains
   `"foundry.tamed"`.

## Report
For each numbered section: PASS or FAIL with the quoted chat or `/data get` output. Do not report a step you did not run.
