# DRUGS (#902): tonics, policies and dependence in the game

**Passed in the game** (runs `uxt2-tonics-r14`, `uxt2-draughts-r17`, `uxt2-habit-r17`). Sheet: `docs/evidence/902-drugs.jpg`.

Script: `tests/pc/ux1-tier2-851-856.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `UXT2_PART` picks the part.
Parts `tonics`, `draughts` and `habit`.

| Step | Do | Expected |
|---|---|---|
| 1 | `/foundry bill add cook foundry_settlements:hearth_mash 2` with wheat and sugar | a cook makes mash |
| 2 | mash in a stockpile barrel | Stores, Tonics shows it and the time left; two days later it is Hearth Ale |
| 3 | one colonist on No Tonics, one on Social Only, ale in stock, after work and bored | only the second drinks an ale; nobody becomes dependent |
| 4 | Save and Quit, reopen | policies and barrels as before |
| 5 | `/foundry tonic take <name> vigor_draught`; time 36 blocks before and after | they fetch and drink it and walk faster |
| 6 | `/foundry tonic take <name> feverbane`; four times `/foundry event fire disease_outbreak` | others fall ill, never the one with Feverbane |
| 7 | `/foundry tonic take <name> glimmer_dust` again and again | the Health tab shows tolerance, then dependence; the chat tells it |
| 8 | a day without, then more | withdrawal starts and shows on Health and Mood; some six days after the last dose they are free of it |
