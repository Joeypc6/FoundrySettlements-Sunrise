# Power: grid, overvoltage, amps, cut cable (#432, #148)

Not run yet. Write the result and screenshots on the issue.

New superflat creative world, cheats on, mod installed (Jade optional).

### Setup (once)
```
/gamemode creative
/tp @s 0 -60 8
/foundry found Power
/foundry recruit
/foundry hire <name from the recruit message> electrician
/setblock 4 -60 8 minecraft:chest
/foundry zone stockpile 3 -60 7 5 -60 9
/item replace block 4 -60 8 container.0 with foundry_settlements:tin_cable_4x 8
/item replace block 4 -60 8 container.1 with foundry_settlements:tin_cable_1x 8
/give @s minecraft:coal 8
```

### Proof 1: grid (10 cables, transformer, freezer, lights)
```
/setblock 0 -60 0 foundry_settlements:combustion_generator_mv[facing=east]
/fill 1 -60 0 3 -60 0 foundry_settlements:copper_cable_1x
/setblock 4 -60 0 foundry_settlements:transformer_lv_mv[facing=west]
/fill 5 -60 0 11 -60 0 foundry_settlements:tin_cable_4x
/setblock 12 -60 0 foundry_settlements:electric_freezer
/setblock 10 -60 1 foundry_settlements:electric_light
/setblock 11 -60 1 foundry_settlements:electric_light
```
Right-click the generator with coal.
Expect: both lights turn on. `/foundry hall`, tab **Power**: an `MV: makes ...` line, `LV: makes 0 EU/t, uses 12 EU/t`, `Stored: ...`, `No warnings`. With Jade: a tin cable shows `Cable: .. of 32 V, .. of 4 A`; the freezer shows `.. V, .. A, .. of 640 EU`.

### Proof 2: overvoltage
```
/setblock 0 -60 4 foundry_settlements:combustion_generator_mv[facing=east]
/fill 1 -60 4 2 -60 4 foundry_settlements:tin_cable_1x
/setblock 3 -60 4 foundry_settlements:electric_light
```
Right-click the generator with coal.
Expect: chat `A cable burned from overvoltage at (...)`; a cable turns into burnt cable; the Power tab shows `Burnt or broken cables waiting for an Electrician: 1`. Then:
```
/setblock 0 -60 4 minecraft:air
```
Expect: the electrician takes a `tin_cable_1x` from the chest and puts it where the burnt one was; the warning goes away.

### Proof 3: too many amps
```
/setblock 0 -60 12 foundry_settlements:combustion_generator_lv[facing=east]
/setblock 1 -60 11 foundry_settlements:combustion_generator_lv[facing=south]
/fill 1 -60 12 3 -60 12 foundry_settlements:tin_cable_1x
/setblock 4 -60 12 foundry_settlements:electric_freezer
/setblock 3 -60 13 foundry_settlements:electric_light
```
Right-click each generator with coal.
Expect: after the second one is fuelled, chat `A cable burned from too many amps at (...)` and one of the three cables is burnt. Then `/setblock 1 -60 11 minecraft:air` and wait for the electrician to replace it.

### Proof 4: cut cable (grid of proof 1)
Left-click the tin cable at `8 -60 0` (do not sneak).
Expect: the lights go out; the Power tab shows `Burnt or broken cables waiting for an Electrician: 1`; the electrician takes a `tin_cable_4x` from the chest and places it at `8 -60 0`; the lights come back and the warning goes.

### Extra, for #148 (live wire and cable order)
```
/setblock 8 -60 0 foundry_settlements:tin_wire_4x
/summon minecraft:cow 8 -59 0
/gamemode survival
```
Expect: standing on the wire hurts you and the cow about twice a second; a colonist walking across the line goes around it.

Then in the Build menu, Production, pick a tin cable and place one next to `12 -60 4`.
Expect: the electrician fetches it from the chest and lays it.
