# INSP3 (#874): inspirations in the game

**Passed in the game** (runs `tier1-insp-b`, `tier1-insp2-b`). Sheet: `docs/evidence/874-inspirations.jpg`.

Script: `tests/pc/tier1-846-850.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `TIER1_PART` picks the part.
Parts `insp` and `insp2`. `/foundry inspire <name> <kind>` gives an inspiration at once.

| Step | Do | Expected |
|---|---|---|
| 1 | inspire anyone | chat line, golden glint over the head, "Inspired: ... (54 hours left)" on the sheet, a letter on the Events tab |
| 2 | `work`: time a bill of 16 charcoal before and with it | about 1.5 times as fast |
| 3 | `creativity` on a tailor of level 3: five plain hats, then four with a fresh inspiration each | the inspired ones are about two quality levels better; each uses its inspiration up |
| 4 | `go`: time a walk of 36 blocks before and with it | about 1.5 times as fast |
| 5 | `shoot` on a guard | accepted (the accuracy itself is only covered by the unit tests) |
| 6 | `taming` on a rancher, mark a cow to tame | the first attempt succeeds |
| 7 | `recruitment` on a warden, `/foundry prisoner <name> recruit` | the prisoner joins at the next talk, whatever the resistance |
| 8 | `/foundry caravan`, `/foundry trade` before and after `trade` | the window names the inspired colonist, the sell percentage rises and the buy percentage falls by a tenth |
| 9 | put goods in the cart by mouse, press Accept trade, open the window again | "made the most of the moment: inspired trade", and the plain prices are back |
| 10 | an unknown kind; `taming` on somebody who keeps no animals | both refused with a reason |
