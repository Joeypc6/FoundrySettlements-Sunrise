# FIRE F5: what burns away (build the commit under test)

One run, cap 10 minutes (about 8 expected). Evidence under evidence/fire-f5-*.
Probes: item extraction from a burning container on the level, only the burning half of a double chest,
ash and charcoal, the report line.

## Setup (1 min)
Flat test world, cheats. `/time set day`, `/gamerule minecraft:advance_time false`, `/difficulty peaceful`,
`/gamerule minecraft:spawn_mobs false`, `/weather clear`, heal. Ground top at y=99 (adjust all y if not).
No recruits.

    /gamemode creative
    /tp @s 0 100 0
    /foundry found ashes
    /foundry config fire_spread false          (lit blocks still burn out; nothing spreads)
    /fill -14 99 -2 14 99 14 minecraft:stone

## a. containers (3 min)
A single chest at -4, and a double chest at 4/5 (facing north: `type=left` is the western half).

    /setblock -4 100 4 minecraft:chest[facing=north]{Items:[{Slot:0b,id:"minecraft:wheat",count:64},{Slot:1b,id:"minecraft:iron_ingot",count:12},{Slot:2b,id:"minecraft:tnt",count:2}]}
    /setblock 4 100 4 minecraft:chest[facing=north,type=left]{Items:[{Slot:0b,id:"minecraft:wheat",count:32}]}
    /setblock 5 100 4 minecraft:chest[facing=north,type=right]{Items:[{Slot:0b,id:"minecraft:wheat",count:32}]}

Check it is one double chest (open it once, or `/data get block` both). Light each, looking at it:

    /tp @s -4 100 1 facing -4 100.4 4
    /foundry blaze ignite 1
    /tp @s 4 100 1 facing 4 100.4 4
    /foundry blaze ignite 1
    /foundry fires                              -> 2 records, both `chest`

After 30 s:

    /data get block -4 100 4 Items              -> wheat below 64 or TNT gone; iron 12
    /data get block 5 100 4 Items               -> wheat 32, untouched          shot fire-f5-01-burning

Wait for chat (about 2 minutes in all):

    "The fire is out: 2 blocks and 98 stored items lost."                       shot fire-f5-02-report

Then:

    /data get block 5 100 4 Items               -> wheat 32 (the other half keeps everything)
    /execute if block 5 100 4 minecraft:chest[type=single]                       -> passed
    /execute if entity @e[type=item,nbt={Item:{id:"minecraft:iron_ingot",count:12}}]   -> passed
    /execute if entity @e[type=item,nbt={Item:{id:"minecraft:wheat"}}]           -> failed
    /execute if entity @e[type=tnt]                                              -> failed

PASS: all as marked, no explosion.

## b. ash and charcoal (4 min)
    /kill @e[type=item]
    /fill -10 100 8 -10 100 8 minecraft:oak_planks        then the same at x = -7 -4 -1 2 5 8 11 (z=8)
    /fill -10 100 12 -10 100 12 minecraft:oak_log         then the same at x = -7 -4 -1 2 5 8 11 (z=12)

Light all 16, each from 3 blocks north of it (`/tp @s <x> 100 <z-3> facing <x> 100.5 <z>`,
`/foundry blaze ignite 1`). Wait for the report (logs take about 3.5 minutes):

    "The fire is out: 16 blocks and 0 stored items lost."

PASS:
- every one of the 16 cells holds no planks or log any more;
- some of them hold ash: `/execute if block <x> 100 <z> foundry_settlements:filth[kind=ash]`
  (about half; none at all is a FAIL)                                           shot fire-f5-03-ash
- `/execute if entity @e[type=item,nbt={Item:{id:"minecraft:charcoal"}}]` passes (8 logs at 25%:
  a miss happens 1 run in 10; then light 8 more logs once before calling FAIL);
- Jade or F3 on an ash cell names Ash; the town hall's recent events show "A fire burnt 16 blocks".

Report a and b as PASS/FAIL with the replies. No error in the log naming `fire`, `capability` or `filth`.
