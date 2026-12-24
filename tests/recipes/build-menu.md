# Build menu PC run (#296, B1-B8)

Status: not run. Record each step as pass, fail or waiting, with the build commit, GUI scale and screenshot.

## Scripted run

`pc-driver.ps1 -Tree <tree> -Scenario tests\pc\build-menu-296.ps1`; every `BUILDMENU` line says PASS. It opens the window with **B**, draws a stockpile, places a bed turned once (the built bed faces east), proves the turned work spot of a station by blocking it, finishes the station by hand with exactly one item, cancels only the third order, lets colonists build the bed and deconstructs it. By eye: all `look-*` shots, at GUI scales 2, 3 and 4. No sound is checked. Still by hand: German, hover counts, the mouse wheel, Shift-click placing two, the **Needs** text, moving an order's priority and the hut-block refusal.

## Setup

New flat world with cheats, daylight, peaceful. On a flat pad:

```mcfunction
/time set day
/gamerule advance_time false
/difficulty peaceful
/foundry found BuildMenu
/foundry recruit
/foundry recruit
/setblock ~3 ~ ~ minecraft:chest
/give @s minecraft:oak_planks 64
/give @s minecraft:oak_log 16
/give @s minecraft:stick 32
/give @s minecraft:white_wool 16
/give @s minecraft:cobblestone 32
/give @s minecraft:iron_ingot 16
/foundry config ghost_contribute true
```

Keep the given items in your inventory until step 5. Use Survival for steps 5 to 8 (`/gamemode survival`).

## Steps

1. **Window (B1).** Press **B** inside the claim. Check the tabs, hover a tile and check have/need counts. Repeat in German. Screenshot `01-window`.
2. **Stockpile (B5).** Storage & zones, **Stockpile zone**. Left-click one corner beside the chest and the opposite corner, clicking higher ground for the second: the outline stays on the first level. Screenshot `02-stockpile` with the outline before the second click and after. Open the chest and store half of each material.
3. **Bed (B2, B3).** Furniture, pick a bed. Rotate with **R** and with the wheel; screenshot two facings (`03-bed-ghost`). Left-click to place. Check the order message.
4. **Station (B4).** Production, pick an unlocked station. Rotate and check the amber work spot turns with it. Put a block on the spot and check the ghost turns red; remove it and Shift-click to place two (`04-work-spot`), then right-click to end placement.
5. **Help by hand (B7).** Holding the needed item, right-click one unfinished ghost block: it is placed and exactly one item is used. Right-click another with an empty hand: the needed item is named and nothing changes. Screenshot `05-contribution`. If colonists finish first, pause them with `/foundry priority <name> builder 0` before placing.
6. **Colonists build (B6).** Restore builder priority. Wait for the other orders while carrying nothing to the sites. Screenshot `06-built`. Empty the chest, place one more bed and check the **Needs** text, then restock and check it resumes.
7. **Cancel and priority (B8).** Place two orders with builders paused. On **Placed**, move one up, check the order of rows, then **Cancel** one. Check its ghost disappears and any delivered materials are back in stock (`07-placed`).
8. **Deconstruct (B8).** Pick **Deconstruct**, click the finished bed, check the removal order and the returned materials. Click the town hall or a hut block and check the refusal. **Esc** ends the tool (`08-deconstruct`).
9. **Guide.** Run `/foundry guide building` and follow the Next link to **Managing builds**; repeat in German (`09-guide`).
