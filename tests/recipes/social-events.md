# SOCIAL (#908): a wedding, a party, a funeral and a fight in the game

**Passed in the game** (runs `t3-wedding-r15`, `t3-party-r20`, `t3-funeral-r18`). Sheet: `docs/evidence/908-social.jpg`.

Script: `tests/pc/tier3-857-863.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `T3_PART` picks the part.
Parts `wedding`, `party` and `funeral`.

| Step | Do | Expected |
|---|---|---|
| 1 | `wedding`: newcomers arrive as couples (`join_couple_percent` 100); two of them carry things side by side until their bond is over 50; days pass | one proposes, "are engaged" and a hint names the Wedding Spot |
| 2 | a Wedding Spot; `/foundry wed` | everybody walks over and stands round it, "got married"; the pair feels "Just married", guests "Danced at a wedding"; the save says married |
| 3 | `party`: a campfire and `/foundry party`; in a new settlement `/foundry debug party due` first | the letter names the host, at least three of six stand round the fire; a second party is refused at once and, once this one has ended, for days; guests feel "Had fun at a party" |
| 4 | `funeral`: a grave; one of six is killed by command | a hauler buries the body, the others gather at the grave; at least three feel "Said a proper farewell"; one funeral each |
| 5 | `/foundry brawl` between two who can fight | the letter names both, they trade blows with bare fists, it ends, both live and one at least is bruised |

The couple arrives as one, its courtship is not seen; the fight starts by command too. Courtship from nothing, affairs, tender nights, breakups and fights that rivals start by themselves are only in unit tests.
