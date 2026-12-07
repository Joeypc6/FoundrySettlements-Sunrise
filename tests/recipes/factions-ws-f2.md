# Factions WS + F2 (FEATURES rows 96 and 100)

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

Any fill that fails is a setup FAIL. Found the camp only AFTER the pad is done, near 0 100 0.

## 1. Evolution is fed (row 96)
1. `/foundry found Evo`, then `/foundry recruit` twice. `/foundry evolution`: quote both lines.
   "Today: industry 0, kills 0".
2. `/give @s minecraft:cobblestone 8`, place 4 blocks by hand on the pad (not `/setblock`: it is not a placement).
3. `/setblock 6 100 6 minecraft:furnace`, put 4 coal in the fuel slot and 3 raw_iron in the input with
   `/item replace block 6 100 6 container.1 with minecraft:coal 4` and `container.0 with minecraft:raw_iron 3`.
   Wait 35 s.
4. `/foundry evolution`: industry is 10 (4 placements + 3 smelts x 2). PASS if 10; quote it.
5. `/foundry evolution day`, wait 2 s, `/foundry evolution`: time and industry are above 0, today is back to 0,
   the faction clock has moved. Quote it.
6. `/foundry evolution set 199`, `/foundry config evolution_time_weight 1000000`, `/foundry evolution day`:
   chat says "The factions grow stronger: Medieval." Quote it, then `/foundry config evolution_time_weight 6600`.

## 2. world.json survives a reload (row 100)
1. `/foundry factions`: quote all nine rows. Note the faction clock from `/foundry evolution`.
2. Save and quit to the title. Check the file `<world>/foundry_settlements/world.json` exists (quote its first
   200 characters) and that no `world.json.tmp` or `.bad` is beside it.
3. Re-open the world. `/foundry evolution` and `/foundry factions` show the same factor and names; the clock is
   not lower.

## 3. Trade, gift, call (row 100)
Names for the commands are the kind keys: settlement, guild, union, gentle_tribe.
1. `/setblock 8 100 8 minecraft:chest`, `/item replace block 8 100 8 container.0 with minecraft:emerald 64`,
   `/foundry zone stockpile 8 100 8 8 100 8`. Wait 10 s.
2. `/foundry gift guild 40`: "took your gift: +..". `/foundry factions` shows the guild above 0 and the chest holds
   24 emeralds.
3. `/foundry gift pirates 1`: refused, "never changes its mind".
4. `/foundry call settlement`: "will send a caravan within a day"; the settlement is 15 lower.
   `/foundry call guild` is refused ("still on its way").
5. `/tick sprint 24000`, then wait for chat "A caravan of <settlement name> came to Evo". Quote it, then
   `/foundry guests` (it names the same faction and its goodwill).

## 4. Killing, stripping, sending home (row 100)
1. With the caravan of step 3 here: `/foundry goodwill <its kind key> 10`, hit the lead trader to death yourself.
   Chat shows "<name>: -20 goodwill (killed their trader)." Quote it.
2. `/foundry event crash`, wait 5 s, stand next to the survivor, `/foundry member strip`: "Stripped <name>.",
   a "-40 goodwill (stripped a downed member)" line, and a leather chestplate and leggings on the ground.
   Run it again: "No downed faction member with clothes is near you."
3. `/foundry survivor release`: "They will go home once safe and healed: 1." (the survivor of step 2). Without a
   hospital bed the +16 can't be shown in 10 minutes; unit tests cover it.

## Report
For each numbered step: PASS or FAIL with the quoted chat. Do not report a step you did not run.
