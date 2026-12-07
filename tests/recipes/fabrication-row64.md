# Row 64 fabrication PC recipe (build next118, main cd91f8b9)
Day, advance_time false, peaceful, cheats.
1. Camp with stockpile zone + chest; chest: 12 stick, 4 leather, 8 iron_ingot, some golden_apple.
2. /give @s foundry_settlements:fabrication_bench ; place within 16 blocks of the town hall (+-4 y). Screenshot the block: evidence/fabrication-bench.png
3. /foundry priority <name> smith 1
4. Click the bench: window shot evidence/fabrication-window.png (Peg Leg orderable; Bionic Arm greyed "Needs the Bionics research first"). Order one Peg Leg (or /foundry fabricate peg_leg 1).
5. Colonist fetches, works (<=40 s), stores a peg leg. Check stock: 6 sticks + 1 leather used, 1 peg leg.
6. /foundry fabricate simple_prosthetic_arm -> refused. /foundry grant prosthetics ; /foundry skill set <name> smith 5 ; repeat -> ordered; ~90 s; 4 iron + 2 leather used.
7. Install: 2nd colonist + bed: /foundry body set <patient> left_leg missing ; /foundry skill set <doctor> doctor 6 ; order peg leg on left leg via /foundry menu <patient> operations ; check body sheet + model (shot evidence/peg-leg-installed.png).
8. Break the bench with a pickaxe: it drops itself.
