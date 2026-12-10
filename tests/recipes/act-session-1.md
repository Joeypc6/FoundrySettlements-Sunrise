# Foundry ACT PC session 1

## Setup

Use a new flat world with cheats. Record the Foundry build commit and GUI scale. In Creative, build a flat pad, run `/foundry found ActSession`, recruit twice with `/foundry recruit`, and use `/foundry roster` to identify A and B. Substitute their actual names in the commands. Begin in daylight and use an enclosed test area when spawning a hostile mob.

## Run now on main

1. **Build window (#563, PR #571).** Press **B** at GUI scales **2** and **3**. Switch categories and scroll a populated category. Confirm the parchment categories and icon grid remain readable, the selected category and tile clicks match, and Cancel and Deconstruct stay reachable. Capture `build-scale-2.png` and `build-scale-3.png`.
   At each scale, hover a multi-material tile and a locked tile (#564, PR #589). Check every material icon and available/required count, both lock requirements when applicable, and scrolling on an overflowing tooltip. Capture `build-hover-scale-2.png` and `build-hover-scale-3.png`.
2. **Equipment (#340, PR #581).** Stand beside A and use `/item replace entity @e[type=foundry_settlements:colonist,sort=nearest,limit=1] weapon.offhand with minecraft:shield` and the same command with `armor.head with minecraft:carved_pumpkin`. Open A's Inventory page and count six equipment rows and 15 numbered cargo slots. Check the shield and pumpkin on the model. Save/reload, then unload/reload the chunk and check both again.
3. **Swings (#518, PR #585).** Give A a clear mining or woodcutting task and watch a completed hit. Then draft A while aiming at the colonist using the configured Draft key and right-click an enclosed hostile mob with an empty hand. Check that both actions swing visibly and the arm returns to idle. Undraft after the fight.
4. **Loose pickup (#528, PR #584).** Put a loose stack beside A's ordinary hauling route and leave at least one cargo slot free. Check that A collects it while passing. Repeat with full cargo, a freshly dropped player item, and an item in a second player's claim. These must stay on the ground during the pass. Deliberate drops are pending.
5. **Hands (#582, PR #588).** Run `/foundry body set A right_arm missing`, give A a one-handed tool or sword, and check that it appears in the left hand. Offer bow and arrows and confirm no bow is chosen for the one-handed colonist. Run `/foundry body set A left_arm missing` and confirm A can still walk but won’t take a tool or melee job. Run `/foundry body heal A` to restore eligibility. Item removal after limb loss is pending.
6. **Sprint (#583, PR #586).** Draft A and order a move across a long flat path by right-clicking a block with an empty hand. During the sprint run `/foundry body set A left_leg missing`. Check that A stops sprinting and walks. Run `/foundry body heal A`, then repeat the move and check sprinting resumes. After adding a leg injury that leaves A able to walk, check the visible limp during movement and normal gait after healing (PR #593).

## Run when the required changes land

- **Healing herb (#414, PR #562).** Run `/give @s foundry_settlements:healing_herb_seeds 8`. Plant on hydrated farmland in a warm, well-lit plot and check that the stages are distinct and readable. Harvest at age 7 in Survival and confirm herbal medicine and seeds drop. Check a freezing plot remains unchanged while the warm control advances.
- **Sneaking and swimming (#519, PR pending).** Send A along a one-block ledge with a drop on one side. Check for slower crouched movement and no sideways drift off the ledge. Then send A through a pool with one blocked shore and one reachable bank. Check the swim pose, surfacing, and exit on the reachable bank.
- **Horse trip (#532, PR pending).** On the build with the default-off riding rule, enable it using the rule name documented in its PR. Provide a saddled, free colony-owned horse and an eligible colonist with at least one working leg or two working hands. Send the colonist more than 32 blocks and check approach, mount, travel, and dismount. Repeat with cancellation, danger, and a blocked route. A later rider must be able to reserve the horse.

Record each case as pass, fail, or waiting, with the build commit and shared screenshots. Restore injuries with `/foundry body heal A` and release any drafted colonists before ending the session.
