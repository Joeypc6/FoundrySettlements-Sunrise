# Sculpture hardness and drawer controllers (#235, #713)

Not run yet. Write the result on the issue.

1. `/foundry sculpt <colonist> small stone` and `/foundry sculpt <colonist> small jade` (give the materials),
   wait for both to be placed, time a stone pickaxe on each: jade breaks in about half the time. A plasteel one
   takes about 2.8 times as long. No jumping of the crack overlay.
2. The drop keeps its material name.
3. Put a drawer controller and two adjacent drawers holding 64 iron ingots each in one stockpile zone, then
   `/foundry menu stock`: iron shows 128, not 256.
