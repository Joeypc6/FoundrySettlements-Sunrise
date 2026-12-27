# ENDGAME (#929): the Aether Ark from its first part to the launch in the game

**Passed in the game** (runs `t3-ark-r15`, `t3-waves-r18`). Sheet: `docs/evidence/929-endgame.jpg`.

Script: `tests/pc/tier3-857-863.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `T3_PART` picks the part.
Parts `ark` and `waves`.

| Step | Do | Expected |
|---|---|---|
| 1 | `ark`: a helm and twelve keels without research, then with the five researches (`/foundry learn`) | the helm stays silent; then the Ark tab counts what is missing; the reactor does not start |
| 2 | four thrusters, a reactor and two berths | the Ark tab says complete; two passengers are picked |
| 3 | start the reactor in the tab | it starts, and a launch is refused with the hours left |
| 4 | sprint until the first wave has come, then `/foundry debug reactor due` | raiders come after half a day; an hour after the command "The Aether Reactor is stable." |
| 5 | launch | the whole server is told; the ark is gone, a Victory Plaque stands; the two are gone and the third stays |
| 6 | use the plaque | the Victory Chronicle opens on its page |
| 7 | recruit again and wait | the settlement plays on |
| 8 | `waves`: the same ark, its reactor started by command, sprint as long as the game may last | one wave after another, about a day apart |

Research is granted by command. During the startup the colonists cannot be hurt, are kept fed and rested, and each wave is sent home by command once it has come: how a settlement fares against the waves is not proven here. After the first wave of `ark` the rest of the startup is skipped by command, since a game of ten minutes cannot hold five days; its full length, the later waves, a destroyed reactor, waiting while nobody is online and the dormant ark are only in unit tests.
