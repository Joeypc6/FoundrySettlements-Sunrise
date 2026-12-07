# REPAIR RP5 + RP6: damaged-buildings windows, chat, and raider door ghosts

Build: the commit under test. One game, 10 minutes at most.
Evidence under `evidence/repair-rp5-rp6-*`. Quote every reply, chat line and `game_ui` dump raw.
Wait 2 s after every world edit before reading `/foundry repair`.

## Setup
    /time set day
    /gamerule minecraft:advance_time false
    /difficulty peaceful
    /gamemode creative
    heal

## PAD (from `batch3-steps.md`)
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

## 1. Build a hut and a residence, damage both (RP5 chat + windows)
    /tp @s 0 100 0
    /foundry found Rp5
    /foundry config repair_auto false
    /foundry config repair_delay_seconds 5
    /foundry build cook_hut 8 100 8 0
    /foundry debug complete
    /foundry build medievaloak.residence1 -12 100 8 0
    /foundry debug complete
    /foundry repair                          -> "Rp5 has no damaged blocks."

Damage two wall blocks on the cook hut and two on the residence (with `/setblock ... minecraft:air`):
    /setblock 6 102 7 minecraft:air
    /setblock 6 102 9 minecraft:air
    /setblock -14 102 5 minecraft:air
    /setblock -14 102 6 minecraft:air

Wait 2 s.
- Chat must show two `"<building> is damaged: <n> blocks."` lines (one per building, no spam on a second hit within 30 s). Quote them raw.
- `/foundry repair` lists 2 damaged buildings.

## 2. Work orders window: Damaged section, Repair and Clear (RP5)
Open the work orders window (`/foundry menu orders` or via Town Hall -> Work orders):
- Dump `game_ui` and take shot `repair-rp5-rp6-01-workorders.png`.
- Verify the `"Damaged"` header and both rows (`cook hut` and `small cottage`) with block counts, items needed, `Repair` and `Clear` buttons.
- GUI coordinates (window size 468x243, `bx=92`, `LEFT_PAGE=25`, `WORK_LIST_Y=66`, `row_h=30`; with 0 open orders, row 0 is the `Damaged` header, row 1 is the first damaged building at `y=96..126`, row 2 is the second at `y=126..156`):
  - Row 1 `Repair` button center: `(326, 111)`; `Clear` button center: `(392, 111)`.
  - Row 2 `Repair` button center: `(326, 141)`; `Clear` button center: `(392, 141)`.
- Click `Clear` on the residence (`small cottage`) row once: label changes to `"Sure?"` (armed). Click it again within 5 s: the residence row disappears.
- Close the window. `/foundry repair` lists only the cook hut (residence ghosts are 0).

## 3. Hut window: Damaged section and Repair button (RP5)
Right-click the cook hut block (or open its hut window) and switch to tab 2 (`Build and repair`):
- Dump `game_ui` and take shot `repair-rp5-rp6-02-hut.png`.
- Verify `"2 blocks damaged"`, `"Repair damage"` button (enabled), and `"Clear damage"` button.
- Click `"Repair damage"` (`game_click_button`).
- Close the window. `/foundry orders` lists 1 open Repair order for the cook hut even though `repair_auto` is `false`.
- `/foundry repair clear` to clean up before RP6.

## 4. Raider breaks a door and leaves a `Cause::Raider` ghost (RP6)
    /difficulty normal
    /foundry config raid_break_doors true
    /foundry config raid_break_blocks false
    /setblock 8 100 -8 minecraft:chest
    /item replace block 8 100 -8 container.0 with minecraft:oak_door 4
    /foundry zone stockpile 8 100 -8 8 100 -8
    /foundry recruit
    /foundry config repair_auto true
    /foundry debug raid now 2

Wait for a raider to reach the closed door of the cook hut (at `8 101 10`) and break it, then end or kill the raiders (`/difficulty peaceful`):
- `/foundry repair` shows the broken door with `Cause: raiders` (both halves). Shot `repair-rp5-rp6-03-raider-door.png`.
- Within 3 minutes, the builder fetches an `oak_door` from the stockpile and re-hangs it; `/foundry repair` reports `"Rp5 has no damaged blocks."`.

PASS: steps 1–4 all pass as stated, with screenshots `repair-rp5-rp6-01-workorders.png`, `repair-rp5-rp6-02-hut.png`, and `repair-rp5-rp6-03-raider-door.png`.
