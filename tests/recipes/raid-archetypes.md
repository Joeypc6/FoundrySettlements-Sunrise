# RAID2 (#892): sappers, siege, skyfall and split raids in the game

**Passed in the game** (runs `uxt2-sappers-r16`, `uxt2-siege-r16`, `uxt2-counter-r16`, `uxt2-skyfall-r16`, `uxt2-split-r16`). Sheet: `docs/evidence/892-raid-archetypes.jpg`.

Script: `tests/pc/ux1-tier2-851-856.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `UXT2_PART` picks the part.
Parts `sappers`, `siege`, `counter`, `skyfall` and `split`.

| Step | Do | Expected |
|---|---|---|
| 1 | a stone brick wall right round the settlement with a chest in it; `/foundry raid tactic sappers 10` | the letter names Sapper Breachers; they dig a small hole and come in through it, the chest stands |
| 2 | `/foundry raid end` | nothing is left to restore |
| 3 | a finished hut; `/foundry raid tactic siege 12` | the letter names the siege; at their site supplies land and sandbags and a mortar go up |
| 4 | wait | a salvo falls every 40 seconds and breaks blocks of the hut |
| 5 | break the mortar | "left their mortars": they charge; `/foundry raid end` clears the camp |
| 6 | another siege; a Siege Mortar with a guard of skill 20 and Blast Shells; `/foundry mortar auto` once their mortar stands | the shells break their mortar or supplies and they charge |
| 7 | a room under two layers of stone, one under a single layer and a town hall; `/foundry raid tactic skyfall 12` | the letter warns, smoke stands over the landing spots, nobody is down yet |
| 8 | half a minute later | they land round the town hall; none in the room under two layers, whose roof is whole |
| 9 | `/foundry raid tactic split 16` | two or three groups gather at least 60 degrees apart, wait one to two minutes and then charge together |
