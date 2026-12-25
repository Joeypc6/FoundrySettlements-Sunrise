# CRAFT7 (#713): modded crafting in the game

**Passed in the game** (run `s-craft-4`, revision `cd83d3be`, patched engine). Script: `tests/pc/crafting.ps1`, run by the maintainer's game driver (`Cmd`, `Say`, `Ctl`,
`Note`, `Shot`). One game on the Windows PC, 10 minutes at most, op player, English command locale.

## Setup

- A world with Foundry Settlements, AE2 and Powah, cheats on. The script builds everything itself on a stone
  pad around `0 100 0`: a chest, a crafting table, a furnace, an inscriber and a charger (each next to a
  creative energy cell), and an energizing orb at `4 100 3` with a starter energizing rod at `4 100 5` next to
  a Powah creative cell.
- No client recipe mod is needed: the recipes come from the server.
- Run: the maintainer's game driver with `tests/pc/crafting.ps1`, a flat world, `-ExtraSmods <ae2.smod>,<powah.smod>`.
- The build tool takes a `--with` mod only when something declares it. For this run only, add
  `powah = { version = "^2.3.17-alpha.1", optional = true }` under `[dependencies]` in `sunrise-mod.toml`;
  never commit it.

## Steps and expected results

| Step | Command | Expected |
| --- | --- | --- |
| 1 | `foundry found CraftTest`, two `foundry recruit`, `foundry zone stockpile 2 100 0 2 100 0`, priorities `operate` and `craft` 1 | two colonists work |
| 2 | `foundry craft make ae2:logic_processor 1` | "will craft"; the inscriber holds one press, then the other; processor and both presses end in the chest |
| 3 | `foundry machine run ae2:charger/charged_certus_quartz_crystal 1` | "queued"; the charged crystal ends in the chest |
| 4 | `foundry craft make powah:steel_energized 2` | "will craft"; one iron and one gold ingot in two orb slots; two energized steel end in the chest |
| 5 | remove the cell and rod, `foundry machine run powah:energizing/energized_steel 1`, then `foundry machine cancel <n>` | the orb is loaded; after the cancel both ingots are in the chest again and the orb is empty |

## Pass

Every `CRAFT ... PASS` line. `silicon press used` and `logic press used` are the mold swap. The first chain is a
furnace smelt (certus quartz dust to silicon), two inscriber prints and the processor assembly. Counts are read from the
block data: one processor, one of each press, one charged crystal, two energized steel, and after the cancel exactly one
more iron and one more gold ingot in the chest than while the orb held them. The waits end at fixed times after the start
(220, 280, 370, 430 and 470 s), so a slow part fails instead of running into the 10-minute cap.

## If it fails

- `gave up at ... s`: that part ran out of its share of the time.
- `order accepted` FAIL: read the `foundry recipes stats` line. No generation means the recipe capture did
  not finish; a missing `ae2:inscriber`, `powah:energizing` or `minecraft:smelting` type means the recipe is
  not there.
- A colonist status of "No storage space" at a machine: it could not put an item into the machine. Record the
  status and the machine's block data.
- A press or ingot left in a machine after its batch: the hand take failed. A press never leaves an inscriber
  by a face (AE2 gives automation only the output), and an orb gives up only its result.
- "No power" at an AE2 machine: check the energy cell touches it. At the orb: `data get block 4 100 5` must
  show energy above 0.
