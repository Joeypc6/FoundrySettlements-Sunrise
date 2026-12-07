# REPAIR RP2: detection and clear (step-0 probe + proof)

Build: `evidence/next/foundry_settlements.smod` (SHA.txt 0c45d1518cbeac6665da6071c0f90d39cc6a6f2a), Sunrise main
846e8b1944. One game, cap 10 minutes. Evidence under `evidence/repair-rp2-*`. Quote every reply raw.

The mod logs what `block_changed` told it as `foundry repair: block_changed x y z old -> new: Verdict`
(first 200 lines of a run). Verdicts: `Queued` (becomes a ghost), `OwnWrite` (Foundry's own write),
`Excused` (a member's break or a piston), `Filled` (a ghost's block went back).

## Setup
    /time set day
    /gamerule minecraft:advance_time false
    /difficulty peaceful
    /gamemode creative
    heal

Then PAD from `batch3-steps.md` (exactly as written there), then:

    /tp @s 0 100 0
    /foundry found Rp
    /foundry build cook_hut 8 100 8 0
    /foundry debug complete          -> "... 0 failed; 1 workplaces."
    /foundry repair                  -> "Rp has no damaged blocks."

The hut: floor y=100, walls y=101..102 at x=6..10, z=6..10, corners oak_log, door on the south side at 8 101 10.
Wait 2 s after every world edit before reading `/foundry repair`.

## 1. /setblock (step-0 probe)
    /setblock 6 102 7 minecraft:air
    /foundry repair
Expect:

    Rp: 1 damaged blocks in 1 buildings.
    Building at 8 100 8: 1 blocks. Needs: 1 timber_frame. Cause: unknown.
    - 6 102 7 timber_frame

Log: `block_changed 6 102 7 foundry_settlements:timber_frame -> minecraft:air: Queued`.
No log line at all is the probe's main FAIL: `/setblock` is not heard. Stop and report.

    /setblock 6 102 7 foundry_settlements:timber_frame
    /foundry repair                  -> "Rp has no damaged blocks."   (log: ...: Filled)

## 2. Filling restores the orientation
    /setblock 6 101 6 minecraft:air
    /setblock 6 101 6 minecraft:oak_log[axis=x]
    /execute if block 6 101 6 minecraft:oak_log[axis=y]    -> "Test passed"
    /foundry repair                  -> "Rp has no damaged blocks."

## 3. `/foundry repair clear <at>`
    /setblock 6 102 7 minecraft:air
    /foundry repair                  -> 1 damaged block
    /foundry repair clear 6 102 7    -> "Cleared 1 damaged blocks."
    /foundry repair                  -> "Rp has no damaged blocks."
    /setblock 6 102 7 foundry_settlements:timber_frame

## 4. Sticky piston on a wall block: not damage
    /setblock 5 101 8 minecraft:sticky_piston[facing=east]

Then 10 times, 1 s apart:

    /setblock 4 101 8 minecraft:redstone_block
    /setblock 4 101 8 minecraft:air

Check once during the first cycle that the wall block moved (`/execute if block 7 101 8 foundry_settlements:timber_frame`
while powered -> "Test passed"). After the 10th:

    /execute if block 6 101 8 foundry_settlements:timber_frame   -> "Test passed"
    /foundry repair                  -> "Rp has no damaged blocks."
    /setblock 5 101 8 minecraft:air

## 5. The owner breaking a wall leaves none
    /tp @s 4 100 9
game_break the block 6 102 9 (look at its west face).

    /execute if block 6 102 9 minecraft:air    -> "Test passed"
    /foundry repair                  -> "Rp has no damaged blocks."   (log: ... 6 102 9 ...: Excused)

If a ghost shows and the log says `Queued`, the agent's break skipped `break_block`: say so, do not call it PASS.

## 6. The hut window's Clear
    /setblock 10 102 8 minecraft:air
    /foundry menu zones
Under "Workplaces" click the cook row's open button, then "Build and repair". The tab shows "1 blocks damaged" and
"Clear damage" above Repair. Shot `repair-rp2-01-window`. Click "Clear damage": it reads "Click again to clear".
Click it again within 5 s: both lines disappear. Close the window.

    /foundry repair                  -> "Rp has no damaged blocks."

## 7. TNT (step-0 probe)
    /tp @s 0 100 0
    /summon minecraft:tnt 11.5 101 8.5 {fuse:40}
Wait 5 s.

    /foundry repair                  -> at least 1 damaged block in 1 building       shot repair-rp2-02-tnt (the wall)
Log: at least one `...-> minecraft:air: Queued` line.

    /foundry repair clear            -> "Cleared N damaged blocks." (N = the count above)

## 8. Ignited creeper (step-0 probe)
    /difficulty easy
    /summon minecraft:creeper 8.5 100 4.5 {ignited:1b}
Wait 5 s.

    /difficulty peaceful
    /foundry repair                  -> at least 1 damaged block; log has new `Queued` lines
    /foundry repair clear

If no explosion comes, report it and go on. (An enderman is optional: report it only if one is seen taking a block.)

## 9. Foundry's own writes (step-0 probe)
    /tp @s 5 101 8
    /foundry repair damage 1         -> "Damaged N blocks." with N > 0
    /foundry repair                  -> the count equals N (each cell once)
Log: either `OwnWrite` lines for these cells, or none (both are fine; `Queued` for them is a FAIL).

    /foundry repair clear

## PASS
Steps 1-6 as stated, TNT (and the creeper if it exploded) give ghosts, step 9 counts each cell once, and the log has
no `with_state re-entered` or panic.
