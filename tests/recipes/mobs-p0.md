# MOBS P0 (seam, traits): PC recipe

## PAD: run this at the start of EVERY game, after the usual day/peaceful/advance_time/heal setup

    /tp @s 0 100 0
    /fill -32 100 -32 32 106 32 minecraft:air
    /fill -32 107 -32 32 113 32 minecraft:air
    /fill -32 114 -32 32 120 32 minecraft:air
    /fill -32 98 -32 32 99 32 minecraft:stone
    /kill @e[type=minecraft:item]
    /gamerule minecraft:spawn_mobs false
    /weather clear

Any fill that fails is a setup FAIL: stop and report it. Found the camp only AFTER the pad is done, on it.
P0 is a seam; its in-game evidence is small. One game, 10 minutes at most, quit afterwards.

## 1. Data rows (needs ANIMALS S0 only)
1. PAD. `/reload`.
2. `/summon minecraft:llama 2 100 0`, then `/foundry animal info` while looking at it. It lists `pack_slots 5`.
3. `/summon minecraft:wither 6 100 0 {NoAI:1b}`, `/foundry animal info`: the wither is refused (not tameable, no downing, no corpse).
PASS: step 2 shows `pack_slots 5`; step 3 shows no tame/knock-out/corpse option. Kill the wither with `/kill`.

## 2. Commands exist
1. `/foundry found Mob`, `/foundry recruit`. Call the colonist A (from `/foundry roster`).
2. `/foundry mobs` answers without an error (G2 fills the status text; before it, a short empty status is fine).
3. `/foundry colonist awake A 3`: answers "A has now been awake for 3 days."
4. `/foundry colonist awake Nobody 0`: answers "No colonist named Nobody."
On a world under 3 days old, step 3 answers that the world is not 3 days old yet; let 3 days pass first.
PASS: all three answers as written, no stack trace in the log.

## 3. Items and block
1. `/give @s foundry_settlements:guano 4`, `/give @s foundry_settlements:boss_remains`.
2. Place the boss_remains block at 4 100 4: it shows a placeholder model and the block's loot table drops nothing when broken in survival.
3. Look at the guano item in a crafting table with 1 guano: bone meal appears (`guano_bone_meal`).
PASS: all three behave as stated.
