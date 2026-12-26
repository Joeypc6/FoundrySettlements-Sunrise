# SCHED3 (#877): day plans in the game (#746, #875, #876)

**Passed in the game** (run `tier1-sched-c`). Sheet: `docs/evidence/877-day-plans.jpg`.

Script: `tests/pc/tier1-846-850.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `TIER1_PART` picks the part.
Part `sched`: three colonists with `foundry_settlements:single_bed` beds (a vanilla bed in the claim is nobody's home).

| Step | Do | Expected |
|---|---|---|
| 1 | `/foundry menu schedule`, or the Day plans tab of the settlement window | a row per colonist, the hours, the legend |
| 2 | click Sleep in the legend, drag over a row, also to the left | the hours under the drag are painted, no other row changes |
| 3 | right click an hour | that hour is cleared |
| 4 | click Sleep again to put the brush down, click an hour twice | it steps through the kinds |
| 5 | click a name; each of the five plans; Copy plan to another colonist | the saved plan is the one shown |
| 6 | Night owl, Standard day and an all-Recreation plan, at noon | the owl sleeps in its bed, the second does not, the third plays |
| 7 | the same at midnight | the owl is up, the standard day sleeps |
| 8 | Standard day for one tired colonist, Guard night shift for another, sleep through the night | the first wakes rested with an evening of play behind it, the second is more tired |
| 9 | a guest over LAN at the Visitor rank | no window and no command: visitors have no way into the hut |
| 10 | the guest at the Ally rank | the grid shows, strokes, clicks and plans change nothing, the plans read "Your rank may not do this." |
| 11 | the guest at the Member rank drags over a row | saved, and the host's open window shows it |

GUI scales 3 and 4, and German, are covered by the layout tests (`no_cut_tests`), not by this run.
