# In-game proof

`carryon.ps1` is the scripted Carry On scenario (cases a-f); `carryon-run.ps1` runs it with Carry On, then a smoke
run without it. Both need the maintainer's game driver, passed as `-Harness`, which is not part of this repository.

    carryon-run.ps1 -Round <unique number> -Harness <driver.ps1> -Staging <dir> -CarryOn <carryon.smod>

The scenario writes screenshots to `tests/evidence/carryon/` (not committed).

## Lights, converter, events, flood and power scenarios

Dot-sourced the same way; each needs a fresh creative superflat world and prints PASS/FAIL lines. `rf-155.ps1`
also needs Powah.

| script | proves |
|---|---|
| `lights-153.ps1` | carried torches, dyed lamps, raid alarm, gameplay light without the client extra (#153) |
| `rf-155.ps1` | a Powah furnator feeding the LV grid through the converter, its readout, rules (#155) |
| `events-173.ps1` | the easy random events (#173) |
| `flood-443.ps1` | a river flood across Save and Quit; the driver supplies `$world` (#443) |
| `power-432.ps1` | grid, overvoltage, amps, cut cable and repair (#432) |
| `events-438.ps1` | a good, a bad and a weather event and the Events tab (#438) |
| `events-174.ps1` | the 18 medium events, each effect read from the world or the save; `EVENTS174_PART` 1-3 (#174) |
| `events-175.ps1` | war machine, field fortress, siege camp, curse stone, sealed crypt, politics, narrator styles, caravan ambush; `EVENTS175_PART` 1-4 (#175) |
| `infest-51.ps1` | a hive in a dark cave, its insects, jelly and spread, the window and map, guards clearing it; `INFEST51_PART` 1-2, Frontier and Jade as extra mods (#51) |
| `caravans-86.ps1` | a trip alone with its report, a rescue, a led trip, a trading caravan; `CARAVANS86_PART` 1-3 (#86) |
| `weapons-237.ps1` | a steel axe's cuts and bruises on an armoured raider, a smith's weapon in a guard's hand, a fletcher's bow in a hunter's (#237, #497) |
| `scale-867.ps1` | ranks of a LAN guest, one settlement's event beside its neighbour, a settlement that stands still while its owner is away, a night slept away, 40 settlements at 20 ticks a second; `SCALE867_PART` 1-4 (#867) |
| `tier1-846-850.ps1` | pasts and passions, inspirations, day plans, production bills, the storyteller; `TIER1_PART` passion, packs, fade, insp, insp2, sched, bills, story (#871, #874, #877, #880, #883) |
| `ux1-tier2-851-856.ps1` | the window overhaul with every tab in four languages and grey controls; traps, turrets, mortars, cover; sappers, siege, skyfall, split raids; combat devices; allowed areas, panic, home area; tonics; illness and lasting conditions; `UXT2_PART` as listed in the recipes, `UXT2_LANGS` for `lang` (UX1, #888, #892, #895, #898, #902, #905) |
| `tier3-857-863.ps1` | weddings, parties, funerals and fights; the Signal Console, sky-merchants, pods and a neighbour over LAN; quests; seasons, soils, basins; constructs; hazards, relics and vaults; the Aether Ark; `T3_PART` as listed in the recipes, `vault` in a natural world with seed 424242, `jade` with Jade (#908, #912, #915, #919, #922, #926, #929) |

The last three share the helpers of `tier-common.ps1`.

## Jade and kidnapping scenarios

Dot-source these scenarios from a Windows PC driver that supplies `Ctl`, `Say`,
`Note`, and `Shot`. The dedicated drivers and their fixtures are maintained
outside this repository.

- `jade.ps1` needs a fresh Jade-enabled instance. The driver supplies `$instance`,
  `$log`, and a `$jadeProofToken` matching the instance's `.jade-proof-instance`
  marker. The scenario writes Jade profiles and copies screenshots from the driver.
- `kidnap-k11.ps1` needs an English SDK846 capture world and driver helpers
  `Initialize-K11CaptureEnvironment`, `Set-K11CaptureVolume`,
  `Confirm-K11CaptureAnchor`, `Confirm-K11FoundedAnchor`,
  `Assert-K11CaptureBedScan`, `Set-K11CaptureBed`, `Get-K11FoundrySetting`,
  and `Set-K11FoundrySetting`.
  See [the manual K11 recipe](../recipes/kidnap-k11.md) for the fixture and
  remaining proof steps.

## Horse travel (#532)

Use the external Windows driver with a verified native build in an isolated muted
profile. Use disposable colony saves, an English command locale, and the named
offline player who owns the fixture. The driver verifies the fixture and live
owner UUID before the scenario.

Set `FOUNDRY_HORSE_RIDER` to a unique, able-bodied roster name and
`FOUNDRY_HORSE_ORIGIN` to three integer coordinates inside its claim. The spawn
eight blocks east must also be in the claim. Pick an open elevation. The
scenario creates a 77-by-9 stone lane with four blocks of headroom, then sends
the colonist 64 blocks east. It checks unique horse and rider selectors.

Run each case with `FOUNDRY_HORSE_CASE` in a fresh copy, except for `reload`.

- `arrival` observes the approach and mount, checks at least 32 blocks of
  mounted progress toward the goal in XZ, and checks both entities are within
  four horizontal blocks of the goal at the first passenger-less sample and
  the first grounded sample. The grounded rider must be within three blocks
  of the horse.
- `cancel` changes the movement order during the ride. It checks the dismount
  near the interruption and verifies that Brenna can approach, reserve and
  ride the same horse.
- `danger` incapacitates the horse through Foundry's animal command and checks
  that the rider reaches a grounded exit near the interruption.
- `blocked` adds a wall across the route ahead of the mounted pair and checks
  that they stop and dismount before the goal.
- `rule-off` sends the same long order with riding disabled and checks that
  the rider walks to the goal.
- `save` freezes the game while the expected rider is mounted, replaces the
  long journey with a short movement order, rechecks the mounted pair, uses
  the integrated control `save-all` operation, and writes a witness file to the
  absolute path in `FOUNDRY_HORSE_STATE`. After a clean shutdown, run
  `horse-save-proof.py mounted` against the closed save and witness. Confirm
  the exact passenger hierarchy, recovery record and persisted short order
  before launching `reload`
  on that same copy. After recovery and a second clean shutdown, run
  `horse-save-proof.py recovered` to check the grounded rider and cleared
  passenger relationship and recovery record. If recovery finished before
  the first reload sample, the rider can already be walking toward the saved
  order. Both entities must still be within eight horizontal blocks of the
  saved position. An observed dismount also requires the rider to be within
  three horizontal blocks of the horse.

Keep the artifact hashes, case logs, closed-save results and screenshots.
Accept a case only after the scenario passes and the driver verifies clean
shutdown. The horse riding rule remains opt-in while PC proof is pending.

## Weapon, animal and boss art (#360, #388, #496)

`art-360-388-496.ps1` shows all fifty melee weapons and the three bows in chests beside vanilla tools, each shape in
the player's hand (the bows at each pull stage), on armour stands and in a colonist's hand, the animal blocks and beds, the three boss remains from three sides, and the herd and golem
pages. It needs a fresh superflat scratch world, an English locale and the driver helpers `Cmd`, `Say`, `Ctl`, `Go`,
`Note` and `Shot`. It checks that the content loads and stands; a person judges the shots in
`tests/evidence/art-360-388-496/`.

## Colonist behaviour long play (#680)

`ai-longplay.ps1` builds the same colony every time (10 colonists, stocked chests, a field, a house order, an
upgrade order, a sealed cave with three monsters, a cliff and a pit), turns `/foundry debug ai on`, sprints one
day, one night and the next morning, and prints the table. Run it in a fresh superflat scratch world with an English
locale; the driver supplies `Cmd`, `Say`, `Ctl`, `Go`, `Note` and `Shot`. Set `FOUNDRY_AI_LABEL` to the version
under test; the table is also written to `tests/evidence/ai-longplay/<label>.txt`, one file per version to compare.
It stops after nine minutes of sprinting and then reports `INCOMPLETE` with the ticks it reached.

Table columns, one row per colonist and one for the camp (times in ticks, 20 a second):

| column | meaning | limit |
|---|---|---|
| idle % | share of the working day spent without a task while the board held work it could take | under 5 |
| held up % | share of the working day spent without a task while all its free work was held up (missing material, a failed try, full arms); a high share means the idle share says little | |
| no path | walks or jobs that failed for want of a way | |
| rescues | times the camp moved it out because it could not walk | |
| stuck | walks that stayed in one block for more than 20 seconds, retries included | 0 |
| pause avg/max | ticks without work between two blocks in reach | 0 / 5 |
| hungry total/longest | hungry (starving, while asleep) with food it could get | longest 600 |
| tired total/longest | awake at bedtime with a bed to go to | longest 1200 |
| lost fights | chases given up because no way led to the target | |

## Windows, Build menu and animals

Dot-source these in `-Mode scenario`; each writes PASS/FAIL lines and screenshots under `tests/evidence/`
(`look-*` screenshots need a person). Use a fresh flat-enough world and an English client.

- `windows-330-331-348-568.ps1`: zone overlay and rename, butcher table, corpse loot, research search and queue. Needs a
  1280x720 window. Look at: overlay layers, zone and work-spot names, the overlay with "Always show zones" on and every tool
  closed, the butcher rows (nearby stock, cooks while idle) and each GUI scale. Not covered: sounds, a world reload, a
  second player of low rank at an open butcher window.
- `build-menu-296.ps1`: the Build menu end to end.
- `animals-362.ps1`: the animal rows, hunger, the egg and shorn-sheep replay, the animal window, nests.

## Injury looks (#219 to #224)

`injury-art.ps1` puts one colonist, a row of cows and a raider through every injury look: frostbite, cuts, burns,
infection, bleeding, bandages, scars, the gore setting, the hand on the wound, the limp, and bites. It prints PASS or
FAIL for what `/foundry debug wound show` says is drawn, and takes a picture of each look from both sides. Compare
the pictures with `docs/art/injury-219.png` to `injury-224.png`, which `tools/render_injuries.py` makes from the same
textures and numbers. The flinch lasts a third of a second, so only some of the `bite` pictures can catch it.
The places on every other mob, adult and young, are in `docs/art/injury-mobs-*.png` (`tools/render_mob_wounds.py`).
`tools/make_mob_faces.py <dir> --check` holds each of them against the game's own models and skins.
