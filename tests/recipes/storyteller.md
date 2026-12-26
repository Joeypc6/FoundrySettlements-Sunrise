# STORY3 (#883): wealth, raid points and storytellers in the game

**Passed in the game** (run `tier1-story-d`). Sheet: `docs/evidence/883-storyteller.jpg`.

Script: `tests/pc/tier1-846-850.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `TIER1_PART` picks the part.
Part `story`: Home with five colonists and Brook with three, 200 blocks apart, on Normal difficulty.

| Step | Do | Expected |
|---|---|---|
| 1 | wait a minute, `/foundry raids status` | wealth 5000 from five colonists, and raid points |
| 2 | put 20 stacks of diamonds in the stockpile, wait a minute | wealth and raid points rise |
| 3 | `/foundry menu roster`, Events tab | item, building and people wealth, raid points, the adaptation bar, three storytellers, the difficulty; an empty settlement shows 0, never -0 |
| 4 | choose each storyteller | the next threat is 8-12, half to 9, or 3-6 days away |
| 5 | press the difficulty once | Hard, and points half again as high |
| 6 | `/foundry raids status` at Brook; choose another storyteller there | Brook has its own wealth, points and difficulty; Home keeps its storyteller |
| 7 | `/foundry raid` at Home | about one raider per 60 points |
| 8 | one colonist goes down, another dies | adaptation falls each time and raid points with it |
| 9 | `/foundry raid end` | the next threat waits at least 3 days after losses (5 when more than half were lost) |
| 10 | look at Brook again | no raid, adaptation not lowered |
