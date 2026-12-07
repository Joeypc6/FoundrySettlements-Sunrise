# Batch 3: exact steps (checked against main 635105c3 / next129 code )

These steps replace the batch-3 brief wherever the two differ. Run them in order, one game each, 10 minutes at most,
and quit after each game. Rounds start at 1720.

## PAD: run this at the start of EVERY game, after the usual day/peaceful/advance_time/heal setup

The test world is not flat. Pale moss carpets keep colonists busy ("Pick up pale_moss_carpet"), and lava in a cave
lights world fires ("vine at -49 43 46, cause Lava"). Clear a 65x65 pad around 0 100 0:

    /tp @s 0 100 0
    /fill -32 100 -32 32 106 32 minecraft:air
    /fill -32 107 -32 32 113 32 minecraft:air
    /fill -32 114 -32 32 120 32 minecraft:air
    /fill -32 98 -32 32 99 32 minecraft:stone
    /kill @e[type=minecraft:item]
    /gamerule minecraft:spawn_mobs false
    /weather clear

Any fill that fails (for example "too many blocks") is a setup FAIL: stop and report it. Found the camp only AFTER
the pad is done, on it, near 0 100 0. Everything below takes place on the pad. Where a recipe says "y=100", the
ground top is 99.

## 1. Relic gate (row 64)
1. PAD. `/foundry found Arch`, then `/foundry recruit`. Call the colonist A (from `/foundry roster`).
2. `/foundry grant metallurgy`, `/foundry grant prosthetics`, `/foundry grant bionics`, `/foundry grant advanced_bionics`.
   Do NOT grant relic yet.
3. `/foundry menu A operations`. The window shows "Operations ordered: 0/5" and an "Operations" button.
   CLICK that button with game_click_button.
4. The page "A - operations" lists the body parts. CLICK the row for the left arm.
5. The page "A - Left arm" lists "Install Relic Arm". Its row must be greyed with "Needs the Relic research first".
   Dump game_ui (raw text) and take a window shot (wait 11 s, check by eye).
6. Close it. `/foundry grant relic`. Repeat steps 3-5: the Relic Arm row is now enabled (no gate text).
PASS: the gate text shows before the grant and is gone after it.

## 2. Fabrication no-room (row 64)
1. PAD. `/foundry found Fab`, then `/foundry recruit`. Call the colonist A. Run `/foundry priority A smith 1`.
2. Chest with 12 stick and 4 leather at 8 100 6: `setblock 8 100 6 minecraft:chest`, then fill it with `item replace`, then
   `/foundry zone stockpile 8 100 6 8 100 6`.
3. `/give @s foundry_settlements:fabrication_bench`, then place it at 4 100 4 (within 16 of the hall).
4. Wall all four sides two high (the bench is at y=100; the code also tries standing at y-1 and y+1, which this covers):
       /fill 3 100 4 3 101 4 minecraft:stone
       /fill 5 100 4 5 101 4 minecraft:stone
       /fill 4 100 3 4 101 3 minecraft:stone
       /fill 4 100 5 4 101 5 minecraft:stone
5. `/foundry fabricate peg_leg 1` places the order. Wait 60 s.
6. Run BARE `/foundry fabricate`. Expect three lines: "Peg Leg x1", "1 pieces on order, 1 benches in reach.",
   "No room to work at the bench". Quote them raw.
7. Right-click the bench (game_interact on 4 100 4 from above, e.g. standing at 4 102 4 looking down). Take a window
   shot, which should show the same reason.
8. Control: `/setblock 3 100 4 minecraft:air` and `/setblock 3 101 4 minecraft:air`. Wait 60 s. Bare `/foundry fabricate`
   no longer shows the reason, and within about 60 s more `/foundry stock` shows 1 peg_leg.
PASS: steps 6, 7 and 8 as stated.

## 3. Small fixes
`smallfix` mode, unchanged, but do PAD first if the mode lets you run commands before its checks. Otherwise run it as is
and say so in the report.

## 4. Crawl (tests/recipes/crawl.md (a), (b), (e) and (f); (c) and (d) are optional)
- PAD, then the recipe's setup. Stand at the camp centre before the two bed `setblock`s, because they use `~`.
- After placing the bed, wait 30 s so the camp's scan sees it, and only then start (a).
- The states for `body set` are: missing, natural, peg, simple, bionic, advanced, relic.
- Expected text: chat "A is down.", the body tab "Downed: cannot walk", chat "A crawled to a bed.".
- Ignore the recipe's "Known gap" note on this build (next129): the box may stay tall on the client. That is expected
  here and not a FAIL.

## 5. FILTH FL3 (tests/recipes/filth-fl3.md)
- PAD replaces the recipe's own "Flat test world" setup. Then run the recipe's commands from `/gamemode creative` on.
- Part b's `/fill -20 99 20 20 99 24 minecraft:oak_planks` is on the pad, so that is fine.
- `/foundry build cook_hut 8 100 8 0` and then `/foundry debug complete` as written.
- The 3x3 hut with one blood stain reads "Very dirty" at about -1.11 with 0.0%. That is correct and a PASS.

## 6. FIRE F5 (tests/recipes/fire-f5.md)
- PAD, then the recipe from `/gamemode creative` on. Run `/foundry blaze out` right after `/foundry found ashes`, so
  that no old fire record counts.
- The expected report is exactly "The fire is out: 2 blocks and 98 stored items lost.": the single chest loses
  64 wheat and 2 TNT, the left half loses 32 wheat, and the iron drops as an item.
- If `/foundry fires` lists any record that is not at -4 100 4 or 4 100 4, quote it and go on. It is noise, not a FAIL.

## 7. Raids XP (tests/recipes/raids-r1.md probe 3)
1. PAD. `/foundry found Raid`. Run `/experience set @s 0 levels` and `/experience set @s 0 points`, then
   `/experience query @s points`, which should be 0.
2. `/kill @e[type=minecraft:item]`, then `/foundry debug raider pirate`, then `/give @s minecraft:netherite_sword`, held in hand.
3. Kill it with game_attack only (NOT /kill, since a command kill drops no XP). Note where it died.
4. Wait 3 s and tp onto the death spot so the orbs reach you. Wait 3 s more.
5. Run `/experience query @s points` and `/experience query @s levels`. PASS: points 5 and levels 0.
6. Run `/execute if entity @e[type=minecraft:item]` and dump the item ids with
   `/data get entity @e[type=minecraft:item,limit=1] Item`. PASS: exactly one item, an emerald.

## 8. Fire smoke (rows 98/99)
1. PAD. `/foundry found Smoke`, then `/foundry blaze out` (this clears old records), then `/foundry fires`, which should list 0 fires.
2. `/setblock 2 100 4 minecraft:oak_planks`. Stand at 2 100 1, facing 2 100.5 4. Run `/foundry blaze ignite 0.5`,
   then `/foundry fires`. PASS: exactly 1 record, oak_planks at 2 100 4, cause Debug.
3. `/foundry blaze out`, then `/foundry fires`. PASS: Fires: 0.
4. Flint and steel: `/setblock 2 100 8 minecraft:oak_planks`, `/give @s minecraft:flint_and_steel`, stand at 2 101 6
   looking at the top of 2 100 8, then use the item. Run `/foundry fires`: quote it raw (a record may or may not show, see
   #8296; just report it).

## 9. Surgery (row 63)
1. PAD. `/foundry found Surg`, then `/foundry recruit` twice. Call them A (the patient) and B (the doctor).
   Run `/foundry skill set B doctor 8`, `/foundry priority B doctor 1` and `/foundry priority A doctor 0`.
2. Stockpile: `setblock 8 100 6 minecraft:chest`, then `/foundry zone stockpile 8 100 6 8 100 6`.
3. Bed: `/setblock 6 100 0 minecraft:red_bed[facing=east,part=foot]`, then `/setblock 7 100 0 minecraft:red_bed[facing=east,part=head]`.
   Wait 30 s for the scan.
4. `/foundry menu A operations`, CLICK "Operations", CLICK the left arm row, then CLICK the order button on the "Remove"
   row. The page now says "Operations ordered: 1/5". Take a window shot.
5. Within about 60 s, A's status (`/foundry info A`) reads "Going to a bed for an operation" and then A lies in the bed.
   B comes and operates. Read `/foundry info A` and `/foundry info B` every 30 s, at most 5 minutes.
6. PASS when `/foundry menu A body` shows the left arm "Missing" (shot) and `/foundry stock` or the chest
   (`/data get block 8 100 6 Items`) holds the arm part item.
7. If there is time, order "Install a natural part" on the left arm (it shows "In stock: 1"), wait, and check that the arm
   is Natural again.
Quote every status line raw.

## 10. Tailor (row 61, tests/recipes/tailor-row61.md A and C; B if time)
- PAD first. The earlier run failed because A spent the whole time picking up pale moss carpets.
- Chest at 8 100 6 with `item replace block 8 100 6 container.0 with minecraft:leather 8`.
- Read `/foundry tailor` every 30 s, at most 4 minutes.

## 11. Dark cell (tests/recipes/dark-cell.md)
- The prison-light mode builds at 20 100 -10, which is inside the pad. Run PAD first, then the mode.
