# DIS (#905): illness, immunity and lasting conditions in the game

**Passed in the game** (runs `uxt2-illness-r17`, `uxt2-recovery-r14`, `uxt2-chronic-r17`, `uxt2-asthma-r17`). Sheet: `docs/evidence/905-diseases.jpg`.

Script: `tests/pc/ux1-tier2-851-856.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `UXT2_PART` picks the part.
Parts `illness`, `recovery`, `chronic` and `asthma`.

| Step | Do | Expected |
|---|---|---|
| 1 | `/foundry event fire disease_outbreak` | one to three fall ill, the chat tells it |
| 2 | a room with three hospital beds, a doctor, medicine; `/foundry debug illness <name> plague` | the patient lies in a hospital bed, the doctor tends them, Health shows both meters |
| 3 | let time pass; tend a colonist with `flu` too | immunity outruns the plague; the one with flu is well again and the chat says so |
| 4 | `/foundry debug illness <name> cataracts` | one eye has cataracts, on Health and on Issues |
| 5 | Health, that eye, Install bionic eye; a bionic eye in stock | the doctor fits it and the cataracts are gone |
| 6 | `/foundry debug illness <name> asthma` | a doctor tends it; the patient keeps working |
