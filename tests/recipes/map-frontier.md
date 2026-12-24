# MAP rows 109-112: Foundry + Frontier on Sunrise main 846e8b1944

Staged in `evidence/next-frontier/`: `foundry_settlements.smod` (+ `SHA.txt`) and `frontier.smod` (local 846 copy, never
pushed). The Frontier settings card is stubbed in this copy: its settings page is Sunrise's standard one. That is not a FAIL.

## Script

`tests/pc/frontier-55.ps1`, run by the maintainer's game driver on a normal world (superflat has no faction sites), at
most 10 minutes a run. Build Frontier for the same Sunrise pin as Foundry.

| Run | Driver options | Parts |
| --- | --- | --- |
| 1 | `-World normal -ExtraSmods <frontier.smod>` | (a)-(e) and the raid marker, the relog inside the run |
| 2 | `-World normal`, `$env:FOUNDRY_FRONTIER = 'off'` | (f) |

Every `FRONTIER55 ... PASS` line is needed in both runs. `INCONCLUSIVE: no barbarian camp in reach` is not a pass: the
reported mismatch was a barbarian camp. The script cannot read areas or markers (the server's map view has no command),
so the `map-*` shots in `tests/evidence/frontier-55/` are judged by eye with the steps below.

## By hand

First copy the Frontier-linked Foundry into `next/`, because the stage step reads Foundry from there:
(SHA.txt must read 7beb74f2da98d54019c93f14c4ec86a6707065a1.) Afterwards restore `next/` from `next130/` for the other recipes.

Stage once (PowerShell), with a fresh round number `N` for every game:


(Run with your own game test script; keep logs and screenshots as evidence.)
`Cmd`/`Say` for the commands below, `Ctl look-at x y z`, `Ctl wait <ticks>` and `Shot <label>`.

- World map: `Cmd 'frontier map'`, `Ctl wait 40`, `Shot`, then `Ctl close` (if it stays open: `Ctl key esc tap`).
  Colony and faction names show on the world map only.
- Minimap: the top corner of a normal shot with no screen open.
- Check every shot by eye. A PASS from chat text alone does not count.

## Game 1: (a), (b), (c), (d). 10-minute cap

Usual day/peaceful/advance_time/heal setup, then PAD (`recipes/batch3-steps.md`). Stay in creative.

### (a) own colony area (row 109)
1. `/tp @s 0 100 0`, `/foundry found Home`.
2. `Ctl wait 60`. Shot `map-a-mini`: the minimap shows a coloured outline.
3. World map. Shot `map-a-world`: one square of 9x9 chunks (blocks x -64..79, z -64..79), labelled `Home`.

### (b) another owner's colony shows only its area (row 111)
1. `/tp @s 320 100 0`, `/fill 316 99 -4 328 99 10 minecraft:stone`, `/fill 316 100 -4 328 104 10 minecraft:air`.
2. `/foundry debug colony Other`. Expect `Founded Other at 320 100 0 for another owner; you are not a member.`
3. `Ctl wait 60`. Shot `map-b-mini`: the outline of `Other` (a colony is discovered by coming near it, #195).
4. World map. Shot `map-b-world`: `Home` and the discovered area `Other`.
5. Fire in the foreign claim: `/setblock 322 100 4 minecraft:oak_planks`, `/tp @s 322 100 1`,
   `Ctl look-at 322.5 100.5 4.5`, `/foundry blaze ignite 0.5` (expect `Fire lit at ...`), `Ctl wait 40`.
   Shot `map-b-fire-mini` and a world-map shot `map-b-fire-world`: **no** `F` marker. `/foundry blaze out`.

### (c) fire markers (row 110)
1. `/tp @s 2 100 1`, `/setblock 2 100 4 minecraft:oak_planks`, `Ctl look-at 2.5 100.5 4.5`.
2. `/foundry blaze ignite 0.5`, `Ctl wait 40`, `/foundry fires` (1 record at 2 100 4).
3. Shot `map-c-mini` and world-map shot `map-c-world`: one orange `F` at the fire.
4. `/foundry blaze out`, `Ctl wait 60`. World-map shot `map-c-out`: the `F` is gone.
5. Outside every claim: `/tp @s 160 100 1`, `/fill 156 99 -2 164 99 8 minecraft:stone`,
   `/setblock 160 100 4 minecraft:oak_planks`, `Ctl look-at 160.5 100.5 4.5`.
   `/foundry blaze ignite 0.5` is refused: `That block is outside every colony's land.` Because `Cmd` throws on a
   refused command, run this one as `Ctl command 'foundry blaze ignite 0.5'` and quote the reply.
6. Light it for real: `/setblock 160 101 4 minecraft:fire`, `Ctl wait 40`. World-map shot `map-c-outside`: **no** `F`.
   Then `/fill 160 100 4 160 101 4 minecraft:air`.

### (d) faction sites (row 112)
1. `/tp @s 0 100 0`, `/foundry debug sites`. Six lines, one per set (five before VILLAGES V6 merged):
   `<set>: <holder> at X ~ Z (N blocks)` or `<set>: no held site within 5000 blocks`. Quote them raw.
2. Cross-check each line, searching from the site itself:
   `/execute positioned X 64 Z run locate structure #foundry_settlements:<set>` (that line's `X`, `Z`). The reply is
   the site's chunk corner, so `floor(x/16)` and `floor(z/16)` must equal those of `X`, `Z`. Any mismatch: quote both,
   FAIL. Do not compare with `/locate` run from spawn: like vanilla, it returns the first start of the nearest search
   ring, which need not be the nearest one. The `barbarian_camp` line must hold a site; with none, the part is
   inconclusive.
3. Take the line with the smallest `N`. Before going near: world-map shot `map-d-before` (no area at that site).
   If the site is within 96 blocks already, take the second smallest.
4. `/tp @s X 150 Z` (fill in), then `/effect give @s minecraft:slow_falling 600 0 true`. `Ctl wait 200` (10 s).
5. Shot `map-d-mini` and world-map shot `map-d-world`: a 9x9-chunk area in the faction colour, labelled `<holder>`.
   FAIL if it is missing after 10 s; wait 10 s more and say which of the two times it appeared.
6. `/tp @s 0 100 0`, world-map shot `map-d-after`: both `Home` and (pan toward the site) the faction area remain.
7. `Ctl save`. Note the round number `N` and the site's `X Z`.

## Game 2: (e) relog (rows 109, 112)

Same command line with a fresh `-Round` and `-WorldRound N` (game 1's round), so the same world is reopened.

1. `Ctl wait 100`. Do not run any `/foundry` command first.
2. `/tp @s 0 100 0`, `Ctl wait 60`. Shot `map-e-mini`: the `Home` outline is back.
3. World map. Shot `map-e-world`: `Home` and the faction area from (d) are both there; the discovered `Other` area at x 320 too.
4. `Cmd 'frontier settings'`: the settings page opens (standard page, no card). Shot `map-e-settings`. `Ctl close`.
5. `Ctl logs`: quote any line with `foundry: the minimap view`, `panic` or `ERROR`.

## Game 2, after (e): raid marker (row 110). Not yet run by anyone

1. `/tp @s 0 100 0`, `/foundry recruit` twice, `/difficulty normal`, `/gamerule minecraft:spawn_mobs false`.
2. `/foundry debug raid tonight` (expect `A raid is set for the next nightfall.`). World-map shot `map-g-before`:
   **no** `R` (a raid that is only scheduled sends nothing).
3. `/time set 12900`, `/gamerule minecraft:advance_time true`, `Ctl wait 400`, `/foundry raids status` (quote it).
4. Once the status shows the raid has started: shot `map-g-mini` and world-map shot `map-g-world`: one red `R`
   (at the raiders' spawn point; on the minimap it may sit on the edge). If no raid starts within 60 s more, quote
   the status and mark the raid half BLOCKED, not FAIL.
5. `/difficulty peaceful`, `/gamerule minecraft:advance_time false`, `/time set noon`, `Ctl wait 100`.
   World-map shot `map-g-after`: the `R` is gone.

## Game 3: (f) Frontier absent


(Profile `the test profile`, Foundry only, from the same `next-frontier/` package.)

1. `/tp @s 0 100 0`, `/foundry found Plain`, `Ctl wait 100`, `/foundry roster`.
2. `/setblock 2 100 4 minecraft:oak_planks`, `/tp @s 2 100 1`, `Ctl look-at 2.5 100.5 4.5`,
   `/foundry blaze ignite 0.5`, `Ctl wait 100`, `/foundry blaze out`.
3. `/foundry debug sites` still prints one line per set (six after V6). Shot `map-f`: no minimap.
4. `Ctl logs`: no `ERROR`, no `panic`, no `minimap view` line. Quote any.

## PASS summary (FEATURES.md rows)

- 109 (own colony areas): (a) and (e).
- 110 (raid and fire markers): (c) 1-4 and the raid steps.
- 111 (knowledge gate): (b), (c) 5-6 and `map-g-before`.
- 112 (visited faction sites): (d) and (e).
- (f) must also pass before any row is marked Done.
