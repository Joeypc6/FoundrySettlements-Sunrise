# CRAFT7 (#713): modded crafting in the game

**Not run yet.** Script: `tests/pc/crafting.ps1`, run by the maintainer's game driver (`Cmd`, `Say`, `Ctl`,
`Note`, `Shot`). One game on the Windows PC, 10 minutes at most, op player, English command locale.

## Setup

- A world with Foundry Settlements and AE2, cheats on. The script builds everything itself on a stone pad
  around `0 100 0`: a chest, a crafting table, a furnace, an inscriber and a charger, each AE2 machine next
  to a creative energy cell.
- No client recipe mod is needed: the recipes come from the server.

## Pass

Every `CRAFT ... PASS` line, and `press order:` shows the silicon press before the logic processor press
(or the other way round): that is the mold swap. The chain is a furnace smelt (certus quartz dust to
silicon), two inscriber prints and the processor assembly.

## If it fails

- `order accepted` FAIL: read the `foundry recipes stats` line. No generation means the recipe capture did
  not finish; a missing `ae2:inscriber` or `minecraft:smelting` type means the recipe is not there.
- A colonist status of "No storage space" at the inscriber: the runner could not put an item into the slot it
  asked for (it loads from the top and unloads from the bottom). Record the status and the inscriber's block
  data; that is an inscriber slot adapter gap.
- "No power" at a machine: check the energy cell touches it.

## Second mod (by hand)

#713 asks for two mods. With Powah installed, build a powered energizing orb next to the same camp, put one
set of an energizing recipe's ingredients in the chest, run `/foundry machine run <recipe id> 1` and record
whether the product lands in the chest. One run per batch and one item per orb slot are the limits.
