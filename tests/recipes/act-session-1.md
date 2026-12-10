# Foundry ACT PC session 1

## Setup

Use a new flat world with cheats. Record the Foundry build commit and GUI scale. In Creative, build a flat pad, run `/foundry found ActSession`, recruit twice with `/foundry recruit`, and use `/foundry roster` to identify A and B. Substitute their actual names in the commands. Begin in daylight and use an enclosed test area when spawning a hostile mob.

## Done in the first PC session

- The Build window opened at GUI scales 2 and 3. Category and tile clicks worked.
- Normal hover cards opened and showed the expected available/required counts.
- The equipped shield and carved pumpkin appeared on the colonist model.

## Next PC session

1. **Build window follow-up (#563 and #564, PR #607).** Press **B** at GUI scales **2**, **3**, and **4**. Scroll a multi-row category. Check full English and German tile names, Cancel and Deconstruct, and the locked tile card. Confirm the padded hover card clears the top row, opens inward at the right edge, and lists available/required counts in that order. Check the Build palette for modded blocks and zones, and open Placed to find any existing vanilla order. Capture the grid and card at each scale.
   Enter placement and aim at a door, chest, or other usable block. Right-click and verify placement ends, the ghost clears, and the click opens no interface or door and places or uses no item. Enter placement again, press Escape to open pause, then resume. Check that the ghost, HUD, and controls agree on the placement state, that nothing was placed, and that right-click safely clears any remaining placement mode.
2. **Equipment persistence (#340, PR #581).** Give A a shield in `weapon.offhand` and a carved pumpkin in `armor.head` with `/item replace entity`. Open Inventory and count six equipment rows and 15 numbered cargo slots. Save/reload, then unload/reload the chunk and verify that both equipped items still show.
3. **Swings (#518, PR #585).** Give A a clear mining or woodcutting task and watch a completed hit. Then draft A while aiming at the colonist using the configured Draft key and right-click an enclosed hostile mob with an empty hand. Check that both actions swing visibly and the arm returns to idle. Undraft after the fight.
4. **Loose pickup (#528, PR #584).** Put a loose stack beside A's ordinary hauling route and leave at least one cargo slot free. Check that A collects it while passing. Repeat with full cargo, a freshly dropped player item, and an item in a second player's claim. These must stay on the ground during the pass. For deliberate drops (PR #606), put two identical stacks in A's cargo. As a manager within reach, open Inventory and click Drop items once. Check that exactly one stack leaves cargo and appears with its name or components intact. After the view refreshes, a new click may drop the second stack. Repeat as a player without manage permission and verify there is no drop action.
5. **Hands (#582, PR #588).** Run `/foundry body set A right_arm missing`, give A a one-handed tool or sword, and check that it appears in the left hand. Offer bow and arrows and confirm no bow is chosen for the one-handed colonist. Run `/foundry body set A left_arm missing` and confirm A can still walk but won’t take a tool or melee job. Run `/foundry body heal A` to restore eligibility. Item removal after limb loss is pending.
6. **Sprint (#583, PR #586).** Draft A and order a move across a long flat path by right-clicking a block with an empty hand. During the sprint run `/foundry body set A left_leg missing`. Check that A stops sprinting and walks. Run `/foundry body heal A`, then repeat the move and check sprinting resumes. After adding a leg injury that leaves A able to walk, check the visible limp during movement and normal gait after healing (PR #593).
7. **Healing herb (#414, PR #562).** Run `/give @s foundry_settlements:healing_herb_seeds 8`. Plant on hydrated farmland in a warm, well-lit plot and check that the stages are distinct and readable. Harvest at age 7 in Survival and confirm herbal medicine and seeds drop. Check a freezing plot remains unchanged while the warm control advances.
8. **Bow and ammunition (#343, PR #602).** Heal A and place a bow in the main hand and arrows in the offhand with `/item replace entity`. Draft A and target an enclosed hostile mob. Check that A draws before the first arrow fires and that firing consumes one arrow. Repeat with arrows in cargo. During a fresh draw, remove one arm with the body command and check that no shot fires. Heal A and confirm the next shot needs a fresh draw.
9. **Sneaking and swimming (#519, PR #603).** Send A along a one-block ledge with a drop on one side. Check for slower crouched movement and no sideways drift off the ledge. Then send A through a pool with one blocked shore and one reachable bank. Check the swim pose, surfacing, and exit on the reachable bank. Cancel the route and check that the model returns to its normal pose.
10. **Worn clothing (#200, PR #599).** Use `/foundry dress A clear`, then dress A with `wool_shirt`, `wool_trousers`, and `wool_hat` using `/foundry dress A <item>`. Inspect front and back while A stands and walks. Clear the outfit and repeat with the leather equivalents. Compare the item icons with the corresponding garments and capture one image per outfit.

## Run when the required changes land

- **Horse trip (#532, PR pending).** On the build with the default-off riding rule, enable it using the rule name documented in its PR. Provide a saddled, free colony-owned horse and an eligible colonist with at least one working leg or two working hands. Send the colonist more than 32 blocks and check approach, mount, travel, and dismount. Repeat with cancellation, danger, and a blocked route. A later rider must be able to reserve the horse.

Record each case as pass, fail, or waiting, with the build commit and shared screenshots. Restore injuries with `/foundry body heal A` and release any drafted colonists before ending the session.
