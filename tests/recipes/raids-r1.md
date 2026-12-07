# RAIDS R1: raider probes and looks (build 1526e05e436ff5d9af502c00fe70c54189982692, branch t3/raids-r1-raider-entities)

One run, cap 10 minutes. No camp needed. Evidence: shots and chat lines under evidence/raids-r1-*.
Run probes 1 to 3 first and report them even if the rest is cut.

## Setup (1 min)
Flat test world, cheats, **creative** (raiders ignore creative players).
`/difficulty normal` (raiders do not spawn on peaceful), `/gamerule minecraft:spawn_mobs false`,
`/gamerule minecraft:advance_time false`, `/time set noon`, `/weather clear`. Open sky, flat ground.

The command is `/foundry debug raider <culture> [role] [tier 0-5]`: cultures barbarian, pirate, egyptian,
norsemen, amazon; roles melee (default), archer, chief. It spawns one raider 2 blocks east (+X) of you and
tags it `foundry_raid_probe`.

## Probe 1: no burning in sunlight (2 min)
    /foundry debug raider egyptian
    /foundry debug raider egyptian archer
    /foundry debug raider barbarian archer
    /summon minecraft:zombie ~3 ~ ~        (control: must catch fire)
    (wait 30 s, screenshot)

PASS: the control zombie burns; the mummy (zombie template, bare head), the mummy archer and the barbarian
archer (skeleton template) never do. Each spawn line in chat reads
`... Target goals: ..., 2 nearest_target, 3 nearest_target` (copy one line).
Afterwards: `/kill @e[type=!minecraft:player]`, `/kill @e[type=minecraft:item]`.

## Probe 2: the chief's locator-bar marker (1 min)
    /foundry debug raider barbarian chief
    /tp @s ~-60 ~ ~ -90 0
    (screenshot of the HUD)

PASS: a red marker for the chief on the locator bar (bottom of the screen). Walk or tp sideways: it moves.
Also record whether a marker shows for `/foundry debug raider barbarian` (expected: none).
Then `/kill @e[type=!minecraft:player]`.

## Probe 3: replaced drops, and experience (1 min)
    /kill @e[type=minecraft:item]
    /foundry debug raider pirate
    /give @s minecraft:netherite_sword
    (hit it until it dies; screenshot the drops)
    /data get entity @e[type=minecraft:item,limit=1] Item
    /data get entity @e[type=minecraft:experience_orb,limit=1] Value

PASS: exactly one item entity, an emerald (no scimitar, no template drop); experience totals 5.

## Looks: all fifteen (3 min)
Stand at a spot, then for each culture and role run the command, then `/tp @s ~ ~ ~2`, so they form a line.
Right after each spawn: `/execute as @e[tag=foundry_raid_probe] run data merge entity @s {NoAI:1b}`.
Screenshot each from the front (3 to 4 blocks, facing it), and one of the whole line.

PASS per raider: MineColonies' model and texture (no zombie or skeleton body showing, no missing-texture
purple), weapon in the right hand, no flicker between armour and skin.
- barbarian: stone axe; archer bow; chief: chief sword and full chainmail.
- pirate: scimitar; archer bow; chief: scimitar and a pirate hat, coat, trousers, boots.
- egyptian: mummy empty-handed with hanging bandage strips; archer bow; chief (pharaoh) golden mask, jaw,
  scepter in hand (drawn as the scepter, not a bow).
- norsemen: shieldmaiden stone axe; archer bow; chief stone axe.
- amazon: spearman iron spear; archer bow; chief bow. Taller legs, no floating or sunken parts.

## Tiers (1 min)
    /foundry debug raider barbarian melee 3      (full iron, iron axe with glint)
    /foundry debug raider amazon archer 3        (full iron, bow with glint)
    /foundry debug raider norsemen chief 5       (netherite, netherite axe)
    /foundry debug raider pirate chief 5         (keeps the pirate set)

## Fight and reload (1 min)
`/kill @e[type=!minecraft:player]`, `/gamemode survival`, give yourself full iron armour.
`/foundry debug raider barbarian` and `/foundry debug raider barbarian archer`.
PASS: both attack you (the axe walks up, the archer shoots arrows); record rough damage per hit.
Back to creative, save and quit to title, reopen.
PASS: the surviving raiders are still there with the same look and gear; in survival they attack again.

## No zombie villagers (30 s, needs the follow-up build)
`/kill @e[type=!minecraft:player]`, `/difficulty hard`, creative.
`/foundry debug raider barbarian`, then `/summon minecraft:villager ~3 ~ ~1` and wait for the kill.
PASS: the villager dies and **no** zombie villager appears (`/execute if entity @e[type=minecraft:zombie_villager]`
says the test failed). Then `/difficulty normal`.

Report: probes 1, 2, 3 PASS/FAIL first, then looks per raider, tiers, fight, reload. Include any
`foundry:` warning lines from the game log.
