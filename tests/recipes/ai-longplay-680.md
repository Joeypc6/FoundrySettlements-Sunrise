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
| Stuck over 400 ticks (20 s) | 0 | stuck |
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
| wave23-lane-q `c089931e`, 26189 ticks | 0.8 / 1.3 (first day 1.0 / 1.5) | 13.0 | 1 | 1 | 0 | 0.0 / 5 | 326 | 217 | 20 | measured limits met; one builder stood still about 160 ticks until its job ended in "no way", which the counters miss |

The two rows are not fully comparable. The older table counted held up work as idle, and that run's colony had
vanilla beds, which are never homes inside the claim, so nobody's bedtime was measured. One run of each: results
differ between runs (with the same mod code, an earlier try of the first two parts had a longest pause of 1 tick).

Breaches of the wave26 run:

| Tick | Colonist | What | Doing |
|---|---|---|---|
| 890 | Esme | paused 6 ticks | next block to clear 7 blocks away, inside build range |
| 6977 | Greta, Jory | idle 200 ticks | resting task (`Loiter`) while a wool jacket waited to be sewn |
| 7354 | Dov | paused 8 ticks | placing a timber frame in the cell next to them |

The `c089931e` row is one run of all three parts on a patched engine, with every bed checked at night. "Lost
fights" (no limit) counts attacks given up for want of a way, here at the monsters in the sealed cave, mostly by one
colonist. One colonist has the Night Owl trait and sleeps by day.

Its first try, `b65a9682` (part 1 only), paused up to 26 ticks: a builder standing on the block to break kept its old
path for up to a second after being sent aside. It now replans at once and hops off (`c089931e`).
