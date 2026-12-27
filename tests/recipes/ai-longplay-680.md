# Long play test of colonist behaviour (#680)

Script: `tests/pc/ai-longplay.ps1`. Same colony every time: 10 colonists with ten Foundry single beds, stocked
chests, a farm zone, a farm hut to upgrade, one `medievaloak.residence1` order, a sealed cave with three zombies,
a cliff and a pit. Day time runs from 1000 for 26000 ticks: a day, a night, the next morning.

## Run

In parts of at most ten minutes on one saved world. The counts are kept in the camp's save.

```
$env:FOUNDRY_AI_LABEL = '<label>'
$env:FOUNDRY_AI_PART = '1'   # builds the colony; ends at day tick 10500
<driver> -Scenario tests\pc\ai-longplay.ps1 -Name <run>-p1
$env:FOUNDRY_AI_PART = '2'   # ends at 22000, the whole night
<driver> -Scenario tests\pc\ai-longplay.ps1 -World <driver folder>\ai-save\<label>\AiWorld -Name <run>-p2
$env:FOUNDRY_AI_PART = '3'   # ends at 26000 and says AI-LONGPLAY RAN
<driver> ... -World <driver folder>\ai-save\<label>\AiWorld -Name <run>-p3
```

The evidence of each part has `<label>.txt` (the table so far) and `<label>-breaches.txt` (`/foundry debug ai
breaches`: who broke a limit, when, where, and the task, open job and status then).

A reload between parts drops tasks, paths and remembered doors, and the driver shows noon for a moment before the
script puts the clock back. A hungry or tired stretch that crosses a part boundary is counted as two.

## Limits

| Measure | Limit | Table column |
|---|---|---|
| Hungry with food in reach | never over 600 ticks (30 s) | hungry total/longest |
| Tired at night with a free bed | asleep within 1200 ticks (1 min) | tired total/longest |
| Stuck: walking over 400 ticks (20 s), or unable to work at its spot over 40 ticks or until the job is given up | 0 | stuck |
| Pause between two blocks in reach | 0 on average, 5 at most | pause avg/max |
| Idle with open work | under 5 % of the working day | idle % |

A colonist without a bed is not counted as tired: check the roster for "No Bed" (the script does at night).

## Table template

| Label, revision | idle % (all / worst) | held up % | no path | rescues | stuck | pause avg/max | hungry longest | tired longest | lost fights | Verdict |
|---|---|---|---|---|---|---|---|---|---|---|
| `<label>` `<sha>` | | | | | | | | | | |

## Results

| Label, revision | idle % (all / worst) | held up % | no path | rescues | stuck | pause avg/max | hungry longest | tired longest | lost fights | Verdict |
|---|---|---|---|---|---|---|---|---|---|---|
| wave26 `e794198a`, 26165 ticks sampled | 2.0 / 3.7 (first day 3.3 / 5.6) | 15.5 | 0 | 0 | 0 | 0.0 / 8 | 73 | 68 | 1 | pauses over limit |
| main `18c94693`, 25243 ticks, one part | 74.4 / 77.7 | not shown | 0 | 0 | 0 | 0.0 / 1 | 59 | not measured | 11 | idle over limit |
| wave23-lane-q `1b820c98`, 26140 ticks | 0.8 / 1.0 (first day 0.9 / 1.3) | 28.7 | 0 | 1 | 0 | 0.0 / 1 | 228 | 54 | 0 | all limits met (stricter counters) |
| generated land `f4960ca2`, 26177 ticks | 0.1 / 0.2 (first day 0.1 / 0.3) | 0.0 | 0 | 0 | 0 | 0.0 / 3 | 81 | 75 | 1 | all limits met |
| flat `f4960ca2`, parts 1 and 2 only, 22041 ticks | 1.4 / 2.4 (first day 1.8 / 2.7) | 1.8 | 0 | 1 | 0 | 0.0 / 1 | 0 | 61 | 0 | all limits met (two parts) |
| flat `61684638`, 26225 ticks | 0.4 / 0.8 (first day 0.7 / 1.2) | 5.7 | 0 | 0 | 1 | 0.0 / 3 | 75 | 57 | 0 | stuck over limit |
| flat `8d1413c3`, 26100 ticks | 0.6 / 1.6 (first day 0.9 / 2.4) | 3.5 | 0 | 0 | 0 | 0.0 / 4 | 79 | 71 | 0 | all limits met |

The rows are not fully comparable. The older table counted held up work as idle, and that run's colony had
vanilla beds, which are never homes inside the claim, so nobody's bedtime was measured. One run of each: results
differ between runs (with the same mod code, an earlier try of the first two parts had a longest pause of 1 tick).

The `61684638` run broke the stuck limit: a colonist on the way to a store moved less than a block for 400 ticks
while the walker reported progress, so the 160-tick give-up never fired. From `8d1413c3` the give-up also looks at the
cells the colonist walks. Both runs are on a patched engine, one run each, with a zombie fought and killed at the end.
In the `8d1413c3` run one colonist ate in passing (two breads, from food 47).

Breaches of the wave26 run:

| Tick | Colonist | What | Doing |
|---|---|---|---|
| 890 | Esme | paused 6 ticks | next block to clear 7 blocks away, inside build range |
| 6977 | Greta, Jory | idle 200 ticks | resting task (`Loiter`) while a wool jacket waited to be sewn |
| 7354 | Dov | paused 8 ticks | placing a timber frame in the cell next to them |

The `1b820c98` row is one run of all three parts on a patched engine, with every bed checked at night. Its counters
are stricter than the ones behind the older rows (standing in its own way is a pause even when the job is dropped, and
standing unable to work over 40 ticks or giving a job up counts as stuck), so stuck and pause figures do not compare.
No job was given up in this run. The one rescue moved a walker stuck on its way to a block (the older 160-tick rule).

"Lost fights" (no limit) counts attacks given up for want of a way: 0 on `1b820c98`, 20 on `c089931e` (16 of them one
colonist), at the monsters in the sealed cave.

Held up work was high (28.7 % on `1b820c98`, 30.6 % after part 1 on generated land) because finished goods went to the
nearest stockpile chest even when it was full; the job then waited and tried again. In the generated-land part one
sewing job made up about 90 % of it. With a chest that has room chosen instead, the same part read 1.6 %, and the same
flat part 1.8 % where `1b820c98` had 36.6 % (other changes from main lie between those two revisions). What is left on
the flat row is one block to place and one sewing job that found no room at a try.

The generated-land row: the same colony on an ordinary world, seed 424242, at the site the script picked (centre
-160 0, natural ground y 67 to 80, forest, water at one of six sample points). Five building plots were levelled (hut,
stores, beds, farm, house) and a stone shell built for the monster cave; no cliff or pit was added. At the end, on
easy, a zombie in a leather helmet was summoned in the open by day: a colonist went to fight it after 20 ticks, others
joined, it was knocked down and was gone after 360 ticks.

Both `f4960ca2` rows are one run each on a patched engine. Two earlier tries of the generated-land part 1 broke a limit
or showed the fault above (held up 30.6 % on `db2aed4d`; one stuck on `537064e6`, a dropped item out of reach from the
edge of the chosen cell). The rule that now takes such an item did not come into play in the `f4960ca2` runs, so only
its unit tests show it.
