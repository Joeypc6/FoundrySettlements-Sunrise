# GEAR (#895): combat devices in the game

**Passed in the game** (runs `uxt2-ward-r14`, `uxt2-smoke-r14`, `uxt2-devices-r16`, `uxt2-frenzy-r17`, `uxt2-triple-r17`, `uxt2-siegegun-r17`). Sheet: `docs/evidence/895-combat-gear.jpg`.

Script: `tests/pc/ux1-tier2-851-856.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `UXT2_PART` picks the part.
Parts `ward`, `devices`, `frenzy`, `triple`, `siegegun` and `smoke`.

| Step | Do | Expected |
|---|---|---|
| 1 | `/foundry fabricate smoke_satchel 1` and `ward_belt 1` with a smith at the fabrication bench | both are made |
| 2 | `/foundry gear <name> ward_belt` | they fetch and wear it; the Gear tab shows it |
| 3 | draft them; a foe 21 blocks away | a ring of blue dust shows the ward |
| 4 | three arrows, a blow, `damage ... foundry_settlements:static_surge`, two arrows | the arrows cost ward energy only; the blow goes through; the surge breaks the ward; then arrows hurt |
| 5 | 35 seconds later, one arrow | the ward is up again |
| 6 | a colonist with a Smoke Satchel; one arrow, then 14 more | it bursts at the first hit; most of the others miss |
| 7 | a field fortress whose turret shoots at a colonist with a satchel | no shot while the smoke lasts, shots again once it has cleared |
| 8 | a raid; a drafted colonist with a Stun Arc Rod attacks a raider; `/foundry gear <name> use` | the raider lies down |
| 9 | the same with a Frenzy Rod | the raider strikes the others; the save lists it as frenzied |
| 10 | the same with a Triple Blast and a Siege Launcher at 28 blocks | one shot after a warning, raiders are hurt, no block breaks, the launcher is used up |
