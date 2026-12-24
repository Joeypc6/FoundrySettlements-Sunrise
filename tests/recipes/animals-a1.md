# ANIMALS A1: knock-outs, waking, and the lying look (FEATURES row 117, specs/ANIMALS.md section 2)

Scripted: `tests/pc/animals-362.ps1` with `$env:ANIMALS_PART=3` covers section 2 (reload while downed), the `/kill` bypass of section 3 and section 4 (bed). The rest is by hand.

One game, 15 minutes at most, op player, Sunrise 846e8b1944 (requires S0 commit 2 `engine/animals/table.rs` merged alongside A1). Evidence (chat lines quoted raw, screenshots with F3+B) as `evidence/animals-a1-*.png`.

Setup before PAD: `/time set day`, `/gamerule advance_time false`, `/difficulty peaceful`, `/gamemode creative`, cheats on, heal the player.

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

Any fill that fails (for example "too many blocks") is a setup FAIL: stop and report it. Run all steps below on the pad near `0 100 0`.

## 1. Lethal knock-out, lying look, low box, interaction block, and waking

    /foundry config animal_death_down_percent 100
    /foundry config animal_downed_seconds 20
    /give @s minecraft:diamond_sword
    /summon minecraft:cow 2 100 0

1. Attack the cow with the diamond sword until it goes down (health drops to 1 and death is cancelled).
2. Check tags and AI:
   - `/data get entity @e[type=minecraft:cow,limit=1,sort=nearest] Tags` -> includes `"foundry.downed"`.
   - Enable F3+B and capture `evidence/animals-a1-cow-down.png`. Expect: the cow lies on its side resting on the ground, with a low hitbox (`[0.9, 0.5, 0.3]`, not vanilla's tiny `0.2` sleeping box).
   - Observe for 10 s: the cow does not walk.
   - Try right-clicking with an empty bucket and with wheat: milking and breeding are consumed/blocked.
3. Wait out the 20 s timer:
   - `/data get entity @e[type=minecraft:cow,limit=1,sort=nearest] Tags` -> `"foundry.downed"` is gone.
   - Cow stands up (`Standing` pose), walks again, and has at least 30% max health (`>= 3.0`).
   - Capture `evidence/animals-a1-cow-woke.png`.

## 2. Reload persistence while downed

    /foundry config animal_downed_seconds 120
    /foundry animal down

1. Verify `foundry.downed` tag is present and the cow lies on its side.
2. Save, quit to title, and rejoin the world.
3. Expect: the cow is still tagged `foundry.downed`, still lying on its side with the low F3+B box, and still does not walk. Capture `evidence/animals-a1-reload.png`.

## 3. Already-downed lethal hit, blunt weapons at 0%, and `/kill` bypass

1. With the cow from section 2 still downed and `animal_death_down_percent 100`, hit it with the diamond sword until lethal:
   - Expect: it dies (an already-downed animal never rolls downed again).
2. Blunt knock-out at 0%:
   - `/foundry config animal_death_down_percent 0`
   - `/foundry config animal_low_health_down_percent 0`
   - `/give @s minecraft:iron_shovel`
   - `/summon minecraft:cow 2 100 0`
   - Hit the cow with the iron shovel until low health (`<= 25%`) or lethal:
   - Expect: it goes down with `"foundry.downed"` (blunt never kills a standing animal even at 0%).
   - Clean up with `/kill @e[type=minecraft:cow,limit=1,sort=nearest]` (and verify with `animal_death_down_percent 100` on a fresh standing cow that `/kill` kills immediately with no `foundry.downed`).

## 4. Animal bed 2x wake speed

    /foundry config animal_downed_seconds 20
    /setblock 4 100 0 foundry_settlements:animal_bed
    /summon minecraft:cow 4 100.5 0
    /tp @s 3 100 0
    /foundry animal down

1. Measure time until `"foundry.downed"` clears and the cow stands up.
2. Expect: wakes in ~10 s (half of 20 s). Remove the cow and bed afterwards.

## 5. Look and box probe across species (spec 2.3)

Enable F3+B. Set `/foundry config animal_downed_seconds 300`. For each mob below, summon near `0 100 0`, run `/foundry animal down`, inspect from two angles, capture a screenshot, check that the hitbox is clickable and low, and record any double-rotation (child part also named `root`), floating/sinking offset, or upright layer (such as mooshroom mushrooms):

1. Baby cow: `/summon minecraft:cow 2 100 0 {Age:-24000}` -> `evidence/animals-a1-baby-cow.png`
2. Red sheep (wool layer): `/summon minecraft:sheep 4 100 0 {Color:14}` -> `evidence/animals-a1-sheep.png` (confirm wool rotates with body)
3. Mooshroom (block layer): `/summon minecraft:mooshroom 6 100 0` -> `evidence/animals-a1-mooshroom.png` (record whether mushrooms rotate or stay upright)
4. Saddled horse (equipment layer): `/summon minecraft:horse 8 100 0 {Tame:1b,SaddleItem:{id:"minecraft:saddle",count:1}}` -> `evidence/animals-a1-horse.png` (confirm saddle rotates with body)
5. Chicken (`merge_nbt` check): `/summon minecraft:chicken 2 100 4` -> `/foundry animal down`:
   - `/data get entity @e[type=minecraft:chicken,limit=1,sort=nearest] EggLayTime` -> `2147483647`.
   - `/data get entity @e[type=minecraft:chicken,limit=1,sort=nearest] Tags` -> still has `"foundry.downed"` after `merge_nbt`, and AI stays paused.
   - `/foundry animal wake` -> `EggLayTime` resets near `6000` and chicken walks again.
   - `evidence/animals-a1-chicken.png`
6. Camel (`set_pose` refusal + sitting fallback + `merge_nbt` check): `/summon minecraft:camel 6 100 4` -> `/foundry animal down`:
   - Expect: camel sits (`LastPoseTick` negative), keeps `"foundry.downed"` tag and paused AI.
   - `/foundry animal wake` -> camel stands up (`LastPoseTick` positive).
   - `evidence/animals-a1-camel.png`

## 6. Hostile tameables, undead fire clear, target clearing, and in-tick death

Switch to Easy with player protection:

    /difficulty easy
    /effect give @s minecraft:resistance 600 4 true
    /effect give @s minecraft:regeneration 600 4 true
    /foundry config animal_death_down_percent 100

1. Spider: `/summon minecraft:spider 2 100 -4` -> `/foundry animal down` -> lies on its side, stops attacking; `evidence/animals-a1-spider.png`.
2. Zombie (daylight burning cleared): `/summon minecraft:zombie 5 100 -4` -> `/foundry animal down` -> lies on its side, fire ticks clear in daylight so it does not burn to death; `evidence/animals-a1-zombie.png`.
3. Target clearing: summon a wild spider and a sheep near each other, down the sheep -> confirm spider does not target the downed sheep (and a zombie targeting a villager/player drops target when downed).
4. In-tick death (fall / fire):
   - `/summon minecraft:cow 10 125 0` (lethal fall inside the entity's own tick).
   - Expect: survives landing with health `1.0`, `"foundry.downed"` tag, lying pose and paused AI (confirms writes made inside `living_death` stick during an entity's own tick).
   - Also test burning a cow in a single fire block with `animal_death_down_percent 100` (put out fire right after) if fall test passes.
5. Optional if a modded tameable or wolf datapack entry is present: repeat `/foundry animal down` and screenshot.

## Pass / Gap criteria

- PASS: sections 1-6 pass, all probed models lie cleanly on their side (camel sits) with clickable low boxes, and `merge_nbt` / in-tick death preserve tags and AI pause.
- Record any visual defect (double-turned root, detached wool/saddle, upright mooshroom mushrooms) or hook refusal verbatim — if root-pose rotation cannot carry a model cleanly, report it as the API gap candidate (`setupRotations` living draw transform hook) per spec 2.3.
