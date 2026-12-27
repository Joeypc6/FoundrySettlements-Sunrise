# AREAS (#898): allowed areas, panic and the home area in the game

**Passed in the game** (runs `uxt2-areas-r23`, `uxt2-herd-r19`, `uxt2-panic-r14`, `uxt2-homearea-r14`). Sheet: `docs/evidence/898-areas.jpg`.

Script: `tests/pc/ux1-tier2-851-856.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `UXT2_PART` picks the part.
Parts `areas`, `herd`, `panic` and `homearea`.

| Step | Do | Expected |
|---|---|---|
| 1 | town hall, Build, Areas: New area, Paint; click two corners on the ground, right-click | the window makes way, the box shows in the world; `/foundry area` counts nine by seven blocks |
| 2 | a colonist's Gear tab: press Allowed area | they walk in and stay for 30 looks |
| 3 | `/foundry area colonist <name> <area>` for everyone; an item inside, one outside | the hauler fetches only the one inside and never leaves; unrestricted, the other too |
| 4 | tame a cow; `/foundry area animal Cow Yard` | it walks in and stays |
| 5 | mark the area as safe; a raid; press Panic | everyone but the guard is inside and stays; `/foundry area panic off` ends it |
| 6 | `/foundry area home auto off`, erase it and paint a small box; filth and a burning log inside and outside | inside the fire is put out and the filth cleaned; outside the log burns down and the filth stays |
