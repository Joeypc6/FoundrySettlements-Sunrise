# Window overhaul (row UX1)

Status: not run.

World: peaceful, day, `advance_time` off, a settlement with a town hall, a few colonists, two huts and some stock.
Run each step at GUI scale 2 and at the largest the window allows.

1. Press a town hall block. The rail beside the page shows Home, People, Build, Stores, Research and World; the open one stands
   out and has a gold edge. Hover each: the tooltip names the group and its tabs.
2. Press World. The header shows its tabs; press Factions, Caravans, Quests and (with a powered Signal Console) Comms. Then
   Build and Areas, Stores and Trade: each opens at once.
3. On Home, press a card (Beds, Food, Power). It opens the page the card is about.
4. Open a colonist. Press through Summary, Health, Mind, Work and Gear; each shows cards and bars without shortened text that a
   tooltip does not complete.
5. On a hut's page switch a setting. The switch changes in place and the list does not jump to the top.
6. On an empty list (Orders without a bill, Caravans without a caravan) an icon and a line say what to do next.
7. Join as a player with the Friend rank, or lower a rank's rights under Home > Permissions. Controls beyond the rank are grey and
   their tooltip names the missing right; pressing them changes nothing.
8. Switch the game to Arabic, Turkish and German and open the town hall and a colonist again.

Expected: no text outside the page, none on top of another, no missing-texture icons, no errors in the log.
