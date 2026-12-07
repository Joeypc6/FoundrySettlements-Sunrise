# REPAIR RP4: builders repair ghosts; a turned block is damage

Build: the commit under test. One game, 10 minutes at most.
`evidence/repair-rp4-*`. Quote every reply and status line raw. Wait 2 s after every world edit before reading
`/foundry repair`.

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

Any fill that fails is a setup FAIL: stop and report it. Then:

    /tp @s 0 100 0
    /foundry found Rp
    /foundry config repair_auto false
    /foundry config repair_delay_seconds 5
    /foundry build cook_hut 8 100 8 0
    /foundry debug complete                  -> "... 0 failed; 1 workplaces."
    /foundry repair                          -> "Rp has no damaged blocks."

The hut: floor y=100, walls y=101..102 at x=6..10, z=6..10, corners oak_log, door on the south side at 8 101 10.

## 1. The turned log (round 1764 step 2)
    /execute if block 6 101 6 minecraft:oak_log[axis=y]      -> "Test passed"
    /setblock 6 101 6 minecraft:oak_log[axis=x]
    /foundry repair

Expect "Rp: 1 damaged blocks in 1 buildings.", "... Needs: -. ..." and "- 6 101 6 oak_log (turned)".
Log: `block_changed 6 101 6 minecraft:oak_log -> minecraft:oak_log: Queued`.
Shot `repair-rp4-01-turned`.

Open the door at 8 101 10 (game_interact) and close it again. `/foundry repair` still shows exactly 1 block.

Put it right by hand:

    /setblock 6 101 6 minecraft:oak_log[axis=y]
    /foundry repair                          -> "Rp has no damaged blocks."

## 2. Fire holds the repair
    /setblock 6 101 6 minecraft:oak_log[axis=x]
    /setblock 6 102 7 minecraft:air
    /setblock 6 102 9 minecraft:air
    /setblock 17 100 8 minecraft:oak_planks
Stand at 17 100 5 facing 17 100.5 8:

    /foundry blaze ignite 0.5
    /foundry repair now                      -> "Ordered 0 repairs; 1 wait for a fire to go out."
    /foundry repair                          -> 3 blocks, "Waiting for the fire to go out."
    /foundry blaze out
    /foundry fires                           -> 0 fires

## 3. The builder repairs
    /tp @s 0 100 0
    /setblock 8 100 -8 minecraft:chest
    /foundry zone stockpile 8 100 -8 8 100 -8
    /foundry recruit                          (call the colonist A)
    /foundry repair now                      -> "Ordered 1 repairs; 0 wait for a fire to go out."
    /foundry repair                          -> "Repair order #N, priority 6."
    /foundry orders                          -> one "Repair" order

Open `/foundry menu zones` -> "Work orders", shot `repair-rp4-02-orders`, close.

With the chest still empty, within 90 s the log is turned back:

    /execute if block 6 101 6 minecraft:oak_log[axis=y]      -> "Test passed"

and the two frames wait: quote `/foundry info A` (waiting for timber_frame) and `/foundry requests` if it lists it.

    /item replace block 8 100 -8 container.0 with foundry_settlements:timber_frame 5

Within 3 minutes:

    /execute if block 6 102 7 foundry_settlements:timber_frame     -> "Test passed"
    /execute if block 6 102 9 foundry_settlements:timber_frame     -> "Test passed"
    /foundry repair                          -> "Rp has no damaged blocks."
    /foundry orders                          -> "No open orders."
    /data get block 8 100 -8 Items           -> 3 left, or 3 minus what A still carries

Shot `repair-rp4-03-done`.

## 4. Cancel pauses
    /setblock 6 102 7 minecraft:air
    /foundry repair now                      -> "Ordered 1 repairs; ..."
    /foundry order <N> cancel                (N from `/foundry repair`)
    /foundry config repair_auto true
Wait 15 s.

    /foundry repair                          -> "Not repaired: its order was cancelled.", no order line

## 5. New damage resumes by itself
    /setblock 6 102 9 minecraft:air
Wait 15 s.

    /foundry repair                          -> "Repair order #M, priority 6." with 2 blocks

Within 3 minutes `/foundry repair` -> "Rp has no damaged blocks."

## PASS
Steps 1-5 as stated, and the log has no panic or `with_state re-entered`.

## PC retest: Foundry's own writes never queue damage (RP4 own-write fix)
Fix: Foundry records the state it writes at a cell (builder fill, repair, axis correction) for 20 ticks; a change ending in that state is `OwnWrite`, never `(turned)`.

    /foundry repair clear
    /setblock 6 101 6 minecraft:oak_log[axis=x]
    /foundry repair                          -> "- 6 101 6 oak_log (turned)" (a real rotation still queues)
    /foundry repair now
Let Ada turn it back (and place any missing frames), then:

    /execute if block 6 101 6 minecraft:oak_log[axis=y]      -> "Test passed"
    /foundry repair                          -> "Rp has no damaged blocks." (no phantom (turned) ghost)

Rp2 step 2: `/setblock 6 101 6 minecraft:air`, wait for the fill to restore it, then `/foundry repair` -> no damaged blocks. Toggle the door at 8 101 10 open and closed: still none.
Log must show no `block_changed 6 101 6 minecraft:oak_log -> minecraft:oak_log: Queued` after Foundry's own write (`OwnWrite` or nothing), and no `with_state re-entered`.