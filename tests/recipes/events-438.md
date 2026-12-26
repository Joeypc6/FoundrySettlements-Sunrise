# Events on the PC (#438, #172, #175)

Not run yet. Write the result and screenshots on the issue.

Setup: creative world, operator, Foundry build. `/difficulty peaceful`, `/time set day`, `/gamerule advance_time false`, `/foundry found Evidence`, place the town hall. Plant at least 9 wheat side by side on farmland within 32 blocks of the town hall.

1. Good: `/foundry event fire supply_crates`. Expect "starts at the next pass", then the letter "Supply crates have fallen from the sky near the colony!", barrels falling at the colony edge and a "Supply crates" marker. Screenshot letter and barrels. Each crate becomes one filled barrel; over a glass floor the crate breaks through, so the barrel sits where the glass was with nothing above it.
2. Bad: `/foundry event fire crop_blight`. Expect the letter "Crop blight has struck a planted field!…", one wheat gone at once, neighbours marked with particles and dead after about 60 s. (With no crops nearby nothing happens.) Screenshot.
3. Weather: `/foundry event fire lightning_storm`. Expect the letter "A lightning storm is gathering: strikes may start fires." and strikes within 24 blocks every 3 to 9 s for about 100 s. Screenshot.
4. Right-click the town hall, open the **Events** tab: the three events, newest first. Screenshot.

Extra checks for the new code (optional for #438, needed to close the lines on a PC):
- `/foundry event list`: a line "Season: Spring, day N of 5." (by the world's days; 5 is the rule `season_days`).
- `/foundry event fire war_machine`: with Jade, look at a wreck block: "Event: <marker label>". The effect is random. If the letter says plants are withering, grass and crops near the wreck disappear over the next seconds and logs/leaves stay; break all wreck blocks and it stops. Repeat until both variants were seen.
- Growth stop, biome and letter-sound filters need a test data pack; copy the two examples from `specs/EVENTS.md` into `data/example_pack/foundry_events/`, `/reload`, then `/foundry event fire example_pack:supply_drop` (a bell sound should play once).
