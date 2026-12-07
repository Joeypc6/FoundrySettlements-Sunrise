# REPAIR RP3: amber ghosts of damaged blocks

Build: the commit under test. One game, 10 minutes at most.
that renders (screenshots are the proof). Evidence under `evidence/repair-rp3-*`. Quote every reply raw.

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
    /foundry debug complete                  -> "... 0 failed; 1 workplaces."
    /foundry build cook_hut -10 100 8 0      -> order #2; do NOT complete it (no colonist, so it stays unfinished)
    /setblock 0 103 20 minecraft:stone

View point, used for every shot (stand on the stone, look between the two huts):

    /tp @s 0.5 104 20.5 facing 0 101 8

Shot `repair-rp3-00-before`: west the blue see-through hut with a white outline and "Order #2: ... (0/T placed)",
east the solid hut. Nothing amber.

## 1. Amber ghosts beside a blue order
    /tp @s 5 100 8
    /foundry repair damage 3                 -> "Damaged N blocks." with N > 0
    /foundry repair                          -> "Rp: N damaged blocks in 1 buildings." (write N down)
    /tp @s 0.5 104 20.5 facing 0 101 8
Wait 3 s. Shot `repair-rp3-01-ghosts`.

Expect in one picture:
- east hut: the removed blocks drawn see-through AMBER, an amber box tight round them, label
  "Repair: <hut name> (N blocks)" with the same N;
- west hut: still blue with a white outline and its "Order #2" label;
- stairs, logs and the door amber copies face the way the standing blocks did (compare with shot 00).

## 2. Save and reload
Save and quit to the title screen, open the same world again, then:

    /foundry repair                          -> the same N
    /tp @s 0.5 104 20.5 facing 0 101 8
Wait 3 s. Shot `repair-rp3-02-reloaded`: same amber ghosts, same label, the blue order still there.

## 3. Cost of the see-through copies (REPAIR.md section 11.3)
Read the FPS three times from the view point with the ghosts up, note N.

## 4. A filled cell is not drawn
Take one `- x y z block` line of `/foundry repair` and `/setblock x y z` that block (full id).

    /foundry repair                          -> N - 1 (a door or bed takes both halves)
Wait 3 s. Shot `repair-rp3-03-filled`: that amber copy is gone (the real block stands), the label reads N - 1.

## 5. Clear
    /foundry repair clear                    -> "Cleared ... damaged blocks."
Wait 3 s. Shot `repair-rp3-04-cleared`: nothing amber, no "Repair" label, the blue order still there.
Read the FPS three times again and report both sets with N.

## PASS
Shots 1 and 2 show amber ghosts and the blue order together, 3 and 4 as stated, and the log has no panic,
`with_state re-entered` or "a build preview wasn't sent". Seeing a stranger's side is the unit test
`a_stranger_sees_repairs_but_no_orders`; a second client is only used if one is already running.
