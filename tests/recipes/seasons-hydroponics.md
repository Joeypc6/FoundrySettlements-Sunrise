# SEASONS (#919): the year, the soils, basins and sun lamps in the game

**Passed in the game** (runs `t3-year-r16`, `t3-soil-r20`, `t3-basin-r18`, `t3-jade-r19`). Sheet: `docs/evidence/919-seasons.jpg`.

Script: `tests/pc/tier3-857-863.ps1`, dot-sourced by the maintainer's game driver in a fresh superflat creative world, English, 1280x720 at GUI scale 2; `T3_PART` picks the part.
Parts `year`, `soil`, `basin` and `jade`.

| Step | Do | Expected |
|---|---|---|
| 1 | `year`: noon of the third day of each season | `/foundry event list` and the overview name season and day; summer is warmest, winter far below frost; wheat grows in three seasons and stands still in winter without dying |
| 2 | `seasonal_temperature` off; the next spring | winter is mild without the swing; crops grow again in spring |
| 3 | `soil`: wheat on farmland over coarse dirt, dirt and podzol and on Rich Loam, sixteen rounds | coarse dirt slowest, then dirt; podzol and Rich Loam faster |
| 4 | `basin`: six basins and a Sun Lamp under a roof, without power | the lamp is dark and nothing grows |
| 5 | coal in both generators | the lamp is lit; the basins grow more than half as fast again as moist farmland in the sun |
| 6 | midwinter | the basins grow, the field outside stands still |
| 7 | a farm zone over the basins | a farmer harvests them and sows again |
| 8 | cut the cable | after 14 minutes every crop stands, after 20 they have wilted |
| 9 | the build menu | the Production page shows the basin with its parts |
| 10 | `jade`: with Jade installed, look at the beds, a dead and a running basin | fertility and state in the tooltip |

Growth is sped up with `random_tick_speed` and `/tick sprint`. Growth in hot and cold biomes, sleeping through the night and which seeds a farmer picks for which soil are only in unit tests.
