# DEF (#888): traps, turrets, mortars and cover in the game

**Passed in the game** (runs `uxt2-traps-r16`, `uxt2-turrets-r19`, `uxt2-mortar-r18`). Sheet: `docs/evidence/888-defenses.jpg`.

Script: `tests/pc/ux1-tier2-851-856.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `UXT2_PART` picks the part.
Parts `traps`, `turrets` and `mortar`.

| Step | Do | Expected |
|---|---|---|
| 1 | place the four spike traps, the four mines and a Quench Popper; press the Blast Mine with an empty hand | spikes stand ready, mines are empty, the chat says "not armed" |
| 2 | stock gunpowder, fire charges, redstone and clay; a colonist who hauls | all four mines and the popper are filled |
| 3 | put a colonist on the Blast Mine | nothing goes off |
| 4 | put a husk on each of the eight | each goes off; the spikes hurt, the Flame Mine sets it alight, no block breaks |
| 5 | take the husks away | builders reset the spikes, haulers refill the mines |
| 6 | light nine planks two blocks from the popper | it bursts, every flame goes out, the planks stand, foam lies about; a hauler fills it with clay again |
| 7 | `/foundry guide defences`, `devices`, `areas`, `tonics`, `raids`, `medicine` | each reads as text |
| 8 | `power_enabled true`; a Sentry on an LV generator, an Autocannon on two MV ones, a Longshot behind a transformer set to step up with the multimeter | "Turrets ready: 0 of 3" until haulers and a smith fit the barrels and the generators run, then 3 of 3 |
| 9 | empty hand on the Sentry; sneak and press twice | it reads "Rounds: 200/200"; it switches off and on again |
| 10 | husks before each turret, a cow beside them | the husks fall, the cow is unhurt, all three spent rounds |
| 11 | break one cable of the Sentry and put it back | 2 of 3 ready, then 3 of 3 |
| 12 | take a turret down by hand in survival; then `setblock ... air destroy` the first of three in a row beside a husk | the first makes no blast; the other explodes, takes both neighbours along and hurts the husk |
| 13 | a Siege Mortar with a guard; `/foundry mortar fire` at 5 blocks, then three Blast Shells at 40 | too near is refused; three shells are used, the husks at the target fall, the ground stays whole |
| 14 | one Flame Shell; `/foundry mortar hold` | husks burn; the crew stops |
| 15 | 20 arrows at a colonist in the open, behind sandbags from their side, and from behind | about half stop at the sandbags, none in the open or from behind |
