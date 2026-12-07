# RAIDS R2: the raid runtime

One game, 10 minutes at most. Evidence (chat lines quoted raw, shots) as evidence/raids-r2-*.
Raiders do not march to the colony yet (R3): they stay around where they appeared. That is not a FAIL.

## Setup (2 min)
Video setting: render distance at least 12 (the raiders start 96 to 150 blocks out, in loaded ground).
Usual day/advance_time/heal setup, but `/difficulty normal` (NOT peaceful), `/gamemode creative`. Then the PAD of
tests/recipes/batch3-steps.md, then widen its floor so the raiders have somewhere to stand:

    /gamerule minecraft:max_block_modifications 1000000
    /fill -160 100 -160 160 103 160 minecraft:air
    /fill -160 98 -160 160 99 160 minecraft:stone
    /foundry found Raid
    /foundry build cook_hut 8 100 8 0
    /foundry debug complete
    /kill @e[type=!minecraft:player]

A fill that fails is a setup FAIL: stop and report it. (A superflat world without the PAD works too.)

## A. Booked raid: warning, boss bar, camp fires, preparation (4 min)
    /foundry debug raid tonight          -> "A raid is set for the next nightfall."
    /time set 6000
    (wait 3 s)
    /time set 13500

Expected within a second, with a horn:
- chat "Strangers have been spotted: <Culture>, to the <direction> of Raid!"
- a red notched boss bar "<Culture> - <direction>", full. Shot raids-r2-warning.

    /foundry debug raid state

-> "<Culture>: 2 of 2 raiders, at the camp fires, 1 camp fires, 3 nights left, started from X Y Z."
Then `/tp @s X 108 Z` (from that line), look down: one lit campfire and two raiders. Shot raids-r2-camp.
`/execute if entity @e[tag=foundry_raid]` -> "Test passed. Count: 2". The chief has a red locator-bar marker.

Preparation end: wait until 3 minutes after the warning at the latest, then `/foundry debug raid state`.
-> the same line with "raiding" instead of "at the camp fires" (75 s, or 150 s when they camp within 100 blocks).

    /kill @e[tag=foundry_raid]

-> "Only 1 raiders left!", "The <Culture...> from the <direction> ..." (one win line), one of the three
"Victory! / You defended / Together ... Raid ..." lines, a win horn, the bar gone.
`/foundry debug raid state` -> "No raid is under way. Blocks still to restore: 0". The campfire is gone.

## B. End by percentage, and a hit ends the waiting (2 min)
    /tp @s 0 110 0
    /foundry debug raid now 20           -> "The raid started with 20 raiders."

Chat: "A huge horde of <Culture> is coming from the <direction> toward Raid, and they are not here to play!"
    /foundry debug raid state            -> "... 20 of 20 raiders, at the camp fires, 4 camp fires ..."
    /tp @s X 108 Z
    /damage @e[tag=foundry_raid,limit=1,sort=nearest] 1 minecraft:player_attack by @s
    /foundry debug raid state            -> "... raiding ..."
    /kill @e[tag=foundry_raid,limit=18]

-> "Only 5 raiders left!" once. `/foundry debug raid state` -> "2 of 20"; both glow, the bar is a tenth full.
Shot raids-r2-glow.

    /kill @e[tag=foundry_raid,limit=1]

-> within a second the raid is over (win line, victory line, horn, bar gone) and
`/execute if entity @e[tag=foundry_raid]` -> "Test failed" (the last one left by itself).

## C. End by peaceful (1 min)
    /tp @s 0 110 0
    /foundry debug raid now 10           -> "The raid started with 10 raiders."
    /difficulty peaceful

-> "The raiders are gone: there are no raids on peaceful.", no victory line, bar gone.
`/foundry debug raid state` -> "No raid is under way. Blocks still to restore: 0".
    /foundry debug raid now 10           -> "No raid: one is already under way, or the world is on peaceful."
    /difficulty normal

## D. Only if time remains: restart mid-raid
`/foundry debug raid now 5`, save and quit to title, reopen: the bar is there, `/execute if entity @e[tag=foundry_raid]`
counts at most 5 (tp to the camp first). `/difficulty peaceful` afterwards.

Report A, B, C PASS/FAIL and any `foundry:` warning lines from the log.
