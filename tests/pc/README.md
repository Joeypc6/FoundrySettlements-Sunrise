# In-game proof

`carryon.ps1` is the scripted Carry On scenario (cases a-f); `carryon-run.ps1` runs it with Carry On, then a smoke
run without it. Both need the maintainer's game driver, passed as `-Harness`, which is not part of this repository.

    carryon-run.ps1 -Round <unique number> -Harness <driver.ps1> -Staging <dir> -CarryOn <carryon.smod>

The scenario writes screenshots to `tests/evidence/carryon/` (not committed).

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
| no path | walks or jobs that failed for want of a way | |
| rescues | times the camp moved it out because it could not walk | |
| stuck | walks that stayed in one block for more than 20 seconds, retries included | 0 |
| pause avg/max | ticks without work between two blocks in reach | 0 / 5 |
| hungry total/longest | hungry (starving, while asleep) with food it could get | longest 600 |
| tired total/longest | awake at bedtime with a bed to go to | longest 1200 |
| lost fights | chases given up because no way led to the target | |

## Injury looks (#219 to #224)

`injury-art.ps1` puts one colonist, a row of cows and a raider through every injury look: frostbite, cuts, burns,
infection, bleeding, bandages, scars, the gore setting, the hand on the wound, the limp, and bites. It prints PASS or
FAIL for what `/foundry debug wound show` says is drawn, and takes a picture of each look from both sides. Compare
the pictures with `docs/art/injury-219.png` to `injury-224.png`, which `tools/render_injuries.py` makes from the same
textures and numbers. The flinch lasts a third of a second, so only some of the `bite` pictures can catch it.
The places on every other mob, adult and young, are in `docs/art/injury-mobs-*.png` (`tools/render_mob_wounds.py`).
`tools/make_mob_faces.py <dir> --check` holds each of them against the game's own models and skins.
