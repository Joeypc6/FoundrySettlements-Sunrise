# PASSION4 (#871): pasts, passions and fading skills in the game

**Passed in the game** (runs `tier1-passion-g`, `tier1-packs-c`, `tier1-fade-a`). Sheet: `docs/evidence/871-passions.jpg`.

Script: `tests/pc/tier1-846-850.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `TIER1_PART` picks the part.
Parts `passion`, `packs` and `fade`.

| Step | Do | Expected |
|---|---|---|
| 1 | recruit somebody, `/foundry visit`, right-click the traveller | the card lists childhood, adulthood and the skills with their flames |
| 2 | `/foundry welcome` with the asked item in hand, `/foundry menu <name> skills` | the same past, passions and skills as on the card |
| 3 | `/foundry info <name>` until somebody is incapable of something; `/foundry hire` and `/foundry priority` for that work | both refused: "... will never work as ...: <past>" |
| 4 | `/foundry menu work`, click that cell | it is grey, its tooltip names the past, nothing changes |
| 5 | the same person's Skills page | the work reads "Can't do: <past>", not "Your rank may not do this." |
| 6 | a data pack with `data/tier1/foundry_backstories/moon_miner.json` (Miner +5, no cooking, no violence) and a `broken.json` naming the skill `juggling`; `/reload`; recruit 4 | the log names only `broken`; the new ones are Moon Miners unless they are fighters or have a passion for a ruled-out work |
| 7 | press Draft on a Moon Miner's sheet and on another's | the first button is grey and says why, the second colonist is drafted |
| 8 | remove the pack, `/reload` | nobody breaks |
| 9 | `/foundry passion <name> craft none`, then `interested`, then `burning`; the same bill of 96 buttons each time | each earns more XP than the one before (5, 12 and 17 in the last run) |
| 10 | `/foundry skill set` crafter 9 and crafter 6 with some XP, `/foundry config skill_decay_percent 500`, 24000 ticks without crafting | the level 9 skill keeps its XP for three days, then loses 1 a day and stays level 9; level 6 loses nothing |
| 11 | `skill_decay_percent 0` | nothing fades |
| 12 | Save and Quit, reopen | pasts, passions and XP as before |
