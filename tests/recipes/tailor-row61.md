# Row 61 tailor PC recipe (build next117, main 47b609d8)
Day, advance_time false, peaceful, cheats. <n> = colonist from /foundry roster.
A. Order and sew
1. /foundry found Tailors ; /foundry recruit (x2)
2. setblock chest; /foundry zone stockpile <chest> <chest>
3. /item replace block <chest> container.0 with minecraft:leather 8
4. every colonist: /foundry outfit <n> worker  -> "<n> wears worker clothes now."
5. /foundry priority <n> tailor 1
6. /foundry tailor leather_parka 2 -> "Sewing order: leather_parka x2."
7. wait 1-2 min (200-tick chunks); /foundry tailor -> "No sewing orders."
8. /foundry stock -> 2 leather_parka, no leather
B. Hut window
1. /foundry learn tailor ; /foundry build tailor_hut <x y z> 0 ; /foundry debug complete
2. right-click hut block, 5th side tab "Orders and requests": "Sewing orders" header + 24 garment rows
3. left-click Sew on Wool Shirt twice -> "Wool Shirt x2"; right-click once; /foundry tailor -> "Sewing order: wool_shirt x1."
4. screenshot the tab (evidence/tailor-orders.png, F1 not hidden: window shot)
C. Picker
1. /foundry menu <n> gear -> "Outfit" header, 3 rows, one "Chosen"
2. click Choose on Soldier -> Soldier "Chosen"; screenshot evidence/outfit-picker.png
3. rejoin world (reload mode), reopen: Soldier still chosen
