# Fireplace 3D model, flames, smoke and crackle (one game, 10 minutes at most)

No colony is needed: a `setblock` fireplace keeps its `lit` value while no camp knows it.

## Setup
1. Usual day/peaceful/advance_time/heal setup, then PAD from `recipes/batch3-steps.md` (ground top is y=99).
2. `/gamemode creative`, then `/time set 18000`.
3. Wall, chimneys (open front at y=101 so the smoke leaving the hole shows) and the two fireplaces:

       /fill -4 100 5 4 103 5 minecraft:stone_bricks
       /fill -3 100 4 -3 103 4 minecraft:stone_bricks
       /fill -1 100 4 -1 103 4 minecraft:stone_bricks
       /fill 1 100 4 1 103 4 minecraft:stone_bricks
       /fill 3 100 4 3 103 4 minecraft:stone_bricks
       /fill 2 102 3 2 103 3 minecraft:stone_bricks
       /fill -2 102 3 -2 103 3 minecraft:stone_bricks
       /setblock 2 100 4 foundry_settlements:fireplace[facing=north,lit=true]
       /setblock -2 100 4 foundry_settlements:fireplace[facing=north,lit=false]

4. Press F1 (HUD and hand hidden). Hold an empty hand. Gore setting does not matter. Wait 20 s.

## Shots (particles are sparse: take 3 per view, a few seconds apart)
- a. Lit front: `/tp @s 2.5 100 1.5 0 26`
- b. Lit 3/4: `/tp @s 4.5 100 1.8 40 21`, then the other side `/tp @s 0.5 100 1.8 -40 21`
- c. Unlit front and 3/4: `/tp @s -1.5 100 1.5 0 26`, then `/tp @s -3.5 100 1.8 -40 21`
- d. Smoke close-up (fly): `/tp @s 2.5 101 1.5 0 12`, then the chimney top `/tp @s 2.5 103 0.5 0 -15`

## PASS
- The opening is a real recess with dark inner walls; logs are separate 3D pieces; nothing looks painted on.
- Lit: animated crossed flames on the logs, glowing at night; small flames and now and then a spark inside the hearth;
  thin campfire smoke from the top hole; a campfire crackle roughly twice a minute (listen, if audio is on).
- Unlit: no fire, no particles, grey ash logs, and the cavity is dim but not pure black.
- No flicker (z-fighting) when stepping left and right.

## Facings and neighbours
    /setblock 8 100 0 foundry_settlements:fireplace[facing=north,lit=true]
    /setblock 11 100 0 foundry_settlements:fireplace[facing=east,lit=true]
    /setblock 14 100 0 foundry_settlements:fireplace[facing=south,lit=true]
    /setblock 17 100 0 foundry_settlements:fireplace[facing=west,lit=true]
Look at each from its open side: the hearth, flames and particles are on that side, and the three other faces are
solid stone. No hole shows in the ground under or in the blocks beside a fireplace.

## Light and placing
- `/setblock 8 100 0 foundry_settlements:fireplace[facing=north,lit=false]`: the light around it goes out.
- Place one from the item (`/give @s foundry_settlements:fireplace`): the opening faces you. Shot of the hotbar icon with HUD on.
