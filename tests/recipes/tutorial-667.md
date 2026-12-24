# Tutorial (#667)

Not run yet. Write the result and screenshots on the issue.

Use a new world with cheats.
1. Join. Expect one chat line pointing to `/foundry tutorial`.
2. `/foundry tutorial`. Expect the colony window with only the Tutorial tab, step "Place a Town Hall", no Back button.
3. Craft or `/give @s foundry_settlements:town_hall` and place it. Within 1 s expect "Tutorial step done: Place a Town Hall. Next: Meet your colonists".
4. Right-click a colonist. Expect step 2 ticked.
5. Press Y (or use the town hall), then B. Expect steps 3 and 4 ticked.
6. Build window, Storage & zones, Stockpile zone around a chest; put 16 bread in it. Expect both steps ticked.
7. Place 4 bedrolls within 16 blocks of the town hall and let them be built; build a Dining Hall; mark a Farm zone. Expect each step ticked and "Tutorial finished" after the last.
8. `/foundry tutorial restart`. Expect every step that still holds ticked at once.
9. On the tab press Skip, Back, Skip chapter, a chapter button, Read the guide, Stop, Resume. Each does what it says; the guide page prints in chat.
10. Quit and rejoin. Expect the same step and ticks.
11. A second player on LAN: `/foundry tutorial`. Expect their own progress from the start.
12. Open a world saved before this change. Expect it to load with no error.
13. Check the colony window's side tabs at GUI scale 2 and 4: 13 tabs, none overlapping.
