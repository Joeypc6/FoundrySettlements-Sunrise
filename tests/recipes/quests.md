# QUESTS (#915): the quest board and its places in the game

**Passed in the game** (runs `t3-stash-r18`, `t3-trade-r16`, `t3-mast-r17`). Sheet: `docs/evidence/915-quests.jpg`.

Script: `tests/pc/tier3-857-863.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `T3_PART` picks the part.
Parts `stash`, `trade` and `mast`.

| Step | Do | Expected |
|---|---|---|
| 1 | `stash`: two offers by `/foundry quest offer` | a letter and the Quests tab show them; the button accepts the stash, `/foundry quest decline` the vein |
| 2 | fly there | at least 96 blocks from the settlement; nothing stands until somebody comes, then the stash with guards |
| 3 | kill the guards by command, walk up | "Quest done", the goods lie there |
| 4 | pick a reward in the Quests tab | "Reward on its way", then the silver is in the store and the board is empty |
| 5 | wait | with everybody gone the place is gone and the ground as before |
| 6 | `trade`: goods wanted; `/foundry quest send` | a courier takes exactly the goods from the store, the Caravans tab shows the trip, they arrive; the chosen goodwill is paid |
| 7 | `mast`: a mast quest | it starts by itself; the mast stands when somebody comes; breaking its core ends it; the ground is as before once everybody has left |
| 8 | a rich vein, accepted | the outcrop stands; mined out (by command) it is done |

Offers are put on the board by command. The board's own schedule, bandit outposts, peace talks, refugees in flight, deadlines and unclaimed rewards are only in unit tests.
