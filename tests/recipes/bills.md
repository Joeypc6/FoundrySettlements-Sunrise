# BILLS3 (#880): production bills in the game

**Passed in the game** (run `tier1-bills-c`). Sheet: `docs/evidence/880-bills.jpg`.

Script: `tests/pc/tier1-846-850.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `TIER1_PART` picks the part.
Part `bills`: a stockpile chest, crafting table, furnace and fabrication bench, colonists hired as crafter, cook,
smith, tailor and hauler.

| Step | Do | Expected |
|---|---|---|
| 1 | `/foundry bill add craft minecraft:bedrock 1` | refused, no recipe |
| 2 | 3 crafts of sticks, 2 chests, 8 charcoal | exactly 12 sticks from 6 planks, 2 chests from 16 planks, 8 charcoal |
| 3 | a bread bill, `/foundry bill until <id> 20 10` | bakes to 20, then "Paused until 10 are left" |
| 4 | leave 11 bread, wait 400 ticks; then leave 10 | still paused at 11; at 10 it bakes up to 20 again |
| 5 | deny oak planks for a door, then clear it; an unknown tag | no recipe, then made; the tag is refused |
| 6 | a crafting table with only birch planks allowed, oak in store too | 4 birch used, no oak |
| 7 | `/foundry menu zones`, Bills, open a bill; + and - on Times left and Lowest skill, Output | the saved bill follows every click |
| 8 | lowest skill 4 with a crafter of 3, then of 4 | "No colonist who may work ...", then made |
| 9 | the same bill with its output on the floor and no hauler, then a hauler | the barrels lie on the floor, then are carried in |
| 10 | a wooden hand at the fabrication bench, an iron pickaxe, a wool shirt | each made |
| 11 | Save and Quit, reopen | the same bills in the same order, the bread bill still paused |

The tailor dresses the colony unasked and takes leather for it, so step 10 keeps the tailor off until the hand is made.
