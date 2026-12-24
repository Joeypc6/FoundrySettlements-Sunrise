# Tutorial (#667): empty world to a defended colony

One new world, one game, op player, Peaceful, about 25 minutes. The mod build under test. Follow only what the
tutorial says; the commands marked AID only save gathering and building time. After each step expect the chat line
"Tutorial step done: ... Next: ..." within 2 seconds, and a tick on the Tutorial tab. Any step that stays open
after its action is a FAIL: quote the step, what you did and the chat.

## Setup

    /difficulty peaceful
    /gamerule minecraft:advance_time false
    /time set day
    /weather clear
    /foundry tutorial

Expect the Tutorial tab of the Colony window: chapter "First steps", step "Place a Town Hall".

AID, materials (give once):

    /give @s foundry_settlements:town_hall 1
    /give @s chest 6
    /give @s oak_log 256
    /give @s oak_planks 256
    /give @s cobblestone 256
    /give @s glass 64
    /give @s iron_ingot 64
    /give @s bread 32
    /give @s carrot 4
    /give @s paper 64
    /give @s lectern 1
    /give @s furnace 1
    /give @s coal 32
    /give @s raw_copper 16
    /give @s iron_sword 1
    /give @s leather_helmet 1
    /give @s foundry_settlements:herbal_medicine 4
    /give @s foundry_settlements:silver 4

## Chapters 1 and 2

1. Place the Town Hall on open flat ground. Expect colonists; steps follow as each text says (right-click a
   colonist, press Y, press B).
2. Stockpile zone around the chests, 16 bread into a chest, 4 Single Beds, a Dining Hall, a Farm zone.
   AID after each order: `/foundry debug complete`. Put every other given item into the stockpile chests.

## Chapter 3, Jobs

3. Order a Builder's Hut (B, Huts), AID `/foundry debug complete`, right-click it, Workers, Hire. Step "Hire a
   colonist" ticks.
4. Y, Work, click any box. "Set work priorities" ticks.
5. Y, Activity. "See who is idle" ticks and every colonist is listed with what they do.

## Chapter 4, Building

6. B, pick an Oak Fence (Defence), turn the ghost with R or the wheel, left-click. "Order a building" and "Turn a
   building" tick. AID `/foundry debug complete`.
7. Right-click the Builder's Hut, Build and repair, "Upgrade to level 2". "Upgrade a hut" ticks. AID
   `/foundry debug complete`.
8. Same tab, Repair. "Repair a hut" ticks. AID `/foundry debug complete`.
9. B, Deconstruct, click the fence. "Take something down" ticks and the fence is taken down.

## Chapter 5, Research

10. Place the lectern near the Town Hall with 8 paper in stock. "Set up a study place" ticks.
11. Y, Research, click a topic. "Read the research tree" ticks.
12. Civilian, Stamina, "Start research" (1 carrot in stock). "Start a topic" ticks.
13. Leave the colony running with paper in stock until Stamina is done (a few minutes). "See what it unlocks"
    ticks and Hospital in B, Huts is no longer locked. If it is not done after 8 minutes, quote the Research tab's
    progress, press Skip and go on; step 15 is then not testable.

## Chapter 6, Health and mood

14. Right-click a colonist, Health. "Check for wounds" ticks.
15. Order a Hospital, AID `/foundry debug complete`, right-click it, Workers, Hire. "Hire a doctor" ticks.
16. B, Furniture, Hospital Bed near the Town Hall, AID complete. "Place a hospital bed" ticks.
17. 2 Herbal Medicine in stock: "Stock medicine" ticks.
18. A colonist's Mood tab: "Sleep and mood" ticks.
19. B, Furniture, Game of Ur Board near the Town Hall, AID complete. "Give them fun" ticks within 25 seconds (the
    colony looks for games every 20 seconds).

## Chapter 7, Defence

20. Order a Guard Tower, AID complete, Workers, Hire. "Hire a guard" ticks.
21. Iron sword in stock: the guard fetches it, "Arm your guard" ticks.
22. Leather cap in stock: a colonist puts it on, "Give them armour" ticks.
23. Look at a colonist, press R: "Draft a colonist" ticks. Press R again.
24. "The first raid": press Done. Then AID `/difficulty normal`, `/foundry debug raid now 2`: the guard fights
    and the others shelter; `/foundry raids status` reports the raid. AID `/foundry raid end`,
    `/difficulty peaceful`.

## Chapter 8, Materials and power

25. 4 silver in stock: "Find new ores" ticks.
26. Furnace near the Town Hall with raw copper and coal in stock: a smith fills it; with 4 copper ingots in stock
    "Let a smith smelt" ticks.
27. AID `/give @s foundry_settlements:solar_panel_ulv 1`. Order or place a Small Solar Panel under open sky, by
    day: "Make power" ticks.
28. AID `/give @s foundry_settlements:electric_light 1` and `/give @s foundry_settlements:copper_cable_1x 8`.
    Run the 1x Copper Cable from the panel to the light: "Connect a machine" ticks.

## Chapter 9, The wider world

29. "Trade with a visitor": press Done (or accept a trade if a trader is there).
30. `/foundry factions`: "Meet the factions" ticks.
31. Y, Events: "Read the events" ticks.
32. "Hold prisoners": press Done.
33. Y, Herd: "Keep animals" ticks.

## Chapter 10 and saving

34. With Carry On, Jade, Traveler's Titles 0.7 and Frontier installed: one step per installed mod, each with Done.
    Run once with none of them: there is no chapter "The other mods" and `/foundry tutorial` ends with "Tutorial
    finished." after chapter 9. For each installed mod check its sentence (carry a downed colonist, Jade's card,
    the colony title on entering, the outlined land on the map).
35. Before the end, quit to the title screen and load the world again: the ticks and the current step are kept.
36. `/foundry tutorial skip`, `back`, `stop`, `resume` and `restart` each answer as the chapters 1 and 2 recipe
    expects; after `restart`, steps that already hold tick at once.
37. Set the game language to Deutsch, العربية and Türkçe in turn: the step titles and texts are translated, fit
    the paper window and no raw `tutorial.foundry_settlements...` key shows.

The defended colony at the end: stockpile, beds, Dining Hall, farm, a hired and armed guard, an armoured
colonist, a doctor and a hospital bed, power to a light.
