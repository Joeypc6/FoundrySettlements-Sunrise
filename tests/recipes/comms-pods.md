# COMMS (#912): the Signal Console, sky-merchants and cargo pods in the game

**Passed in the game** (runs `t3-console-r15`, `t3-aid-r21`, `t3-ship-r15`, `t3-pods-r15`, `t3-peers-r15`). Sheet: `docs/evidence/912-comms.jpg`.

Script: `tests/pc/tier3-857-863.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `T3_PART` picks the part.
Parts `console`, `aid`, `ship`, `pods` and `peers`.

| Step | Do | Expected |
|---|---|---|
| 1 | `console`: a console on a cable without power | it says it has no power, in the world and by command |
| 2 | coal in the generator; use the console | it opens the Comms tab; the button calls a caravan for 15 goodwill, a second one is refused; the caravan comes within a day |
| 3 | `aid`: an allied faction (goodwill set by command); ask for fighters | refused without a raid; in a raid of 8 the button calls three to six fighters for 20 goodwill, in the colour of their faction and with a weapon; raiders fall; the same ally is tired for two days |
| 4 | `ship`: `/foundry event fire airship_trader` | the letter; nothing answers without power; with power the trade window opens; what is bought comes down by pod beside the Trade Beacon and lies in the store |
| 5 | `pods`: 32 wheat, `/foundry pod coords 150 150` with three Launch Tubes | one pod and three volatile oil are spent; it lands and leaves the wheat in a barrel; the closed console window stays closed |
| 6 | 9000 blocks; the land of a stranger; a roof over the tubes | each is refused with its reason |
| 7 | a gift of silver to a faction | refused while its base is unknown; after a visit the gift leaves and goodwill rises |
| 8 | `peers`: a second client over LAN founds a settlement 200 blocks away with a powered console | alliance, pact and a trade of 20 wheat for 10 iron, accepted there, hold on both sides; a pod with 16 wheat lands in their store |

Faction sites are made to grow by config so that one is in reach. What each kind of sky trader brings, a caravan that travels by pod, a pod sent back, offers that lapse and the limits on flights are only in unit tests.
