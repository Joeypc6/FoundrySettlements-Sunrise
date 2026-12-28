# HAZARDS (#926): ash, haze, hums, lightning, relics and vaults in the game

**Passed in the game** (runs `t3-hazards-r20`, `t3-skies-r23`, `t3-relic-r20`, `t3-vault-r21`). Sheet: `docs/evidence/926-hazards.jpg`.

Script: `tests/pc/tier3-857-863.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `T3_PART` picks the part.
Parts `hazards`, `skies`, `relic` and `vault`.

| Step | Do | Expected |
|---|---|---|
| 1 | `hazards`: toxic ash; the allowed area of one colonist lies in the open, of another under a roof | ash drifts down and the horizon dims; the one outside grows seriously sick, the one under the roof stays under 10% |
| 2 | `skies`: volcanic haze | the horizon dims and it is colder |
| 3 | a dread hum, a soothing hum | everybody at home feels it |
| 4 | a dry lightning storm; the game is frozen at each strike for its picture | bolts strike, no rain |
| 5 | `relic`: `/foundry event fire war_machine` until both hulls have come | a letter names a Dread Spire or a Blight Hulk; the Spire weighs on moods, plants round the Hulk wither |
| 6 | go close | three guards wake |
| 7 | smash the core | the hull is gone, rare parts lie there |
| 8 | `vault` (seed 424242, natural world): fly to a ruin | broken pillars and one warning |
| 9 | break the shell | three husks and two strays wake; two crates of loot stand inside |
| 10 | break the caskets | every one wakes its sleeper |

Hazards are started by command. Animals in the ash, death by ash, grid surges, solar panels under haze, the borders to a neighbour and the ring of the Hulk after two days are only in unit tests. The picture of the guards inside the vault is from `t3-vault-r15`.
