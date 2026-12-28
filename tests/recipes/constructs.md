# MECHS (#922): the clockwork constructs in the game

**Passed in the game** (runs `t3-frames-r20`, `t3-shock-r20`, `t3-shots-r20`, `t3-husks-r18`, `t3-remnant-r20`). Sheet: `docs/evidence/922-constructs.jpg`.

Script: `tests/pc/tier3-857-863.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `T3_PART` picks the part.
Parts `frames`, `shock`, `shots`, `husks` and `remnant`.

| Step | Do | Expected |
|---|---|---|
| 1 | `frames`: the four side by side, then each let loose on the player | whole from the front, side and back; the Blade Stalker and the Dreadnought come for the player |
| 2 | `shock`: a thrown Shock Charge at a Blade Stalker and a Dreadnought | it stands still, comes to, and a second charge does nothing; the save knows |
| 3 | drowning, cold, magic, fire and poison; a blow | only the blow harms it, no blood |
| 4 | `shots`: an Arc Marksman and a Siege Bombard 30 blocks off | both keep their distance and hit; the ground stays whole |
| 5 | `husks`: kill all four; a smith at the fabrication bench | one husk each, no bodies; all four are on order, and the first taken apart gives clockwork components and steel |
| 6 | `remnant`: `/foundry raid construct 6` against six guards with resistance | the letter names the Clockwork Remnant; six constructs and nobody else; they charge and fight; no block breaks; beaten, the raid is over with no bodies or captives |

The raid is called by command and its end is brought about by command after the fight. That one raid in four is theirs, the price of each unit, captivity and lightning are only in unit tests.
