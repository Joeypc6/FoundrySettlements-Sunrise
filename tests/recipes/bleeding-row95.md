# Row 95 bleeding + coagulation PC recipe (build next121, main 2e728a6b)
Day, advance_time false, peaceful, cheats. Camp with 2 colonists A (patient), B (doctor). First: /foundry priority <each> doctor 0 (nobody tends).
(a) small cut clots on its own
1. /foundry body heal A ; /foundry body hit A cut 3 left_leg
2. /foundry body list A -> ~14.4%/day, "bleeding". Body tab (/foundry menu A body) "Left leg: cut / Bleeding" -> window shot evidence/bleeding-cut.png
3. /foundry body age A 1 -> ~7.4%/day, "clotting"
4. /foundry body age A 3 ; list -> 0.0%/day, "untended, clotted", blood ~99%. Window shot evidence/clotted-cut.png
(b) stump needs a doctor
1. /foundry body heal A ; /foundry body hit A cut 100 left_hand
2. list -> ~38.4%/day, "Cut stump 2.0 hp, untended, bleeding"
3. /foundry body age A 24 -> blood ~62%, Moderate; rate and 2.0 hp unchanged
4. /foundry body age A 16 -> blood ~36%, Extreme, A downed (do NOT age further; death ~22 h later)
5. /foundry priority B doctor 1 ; wait for B to tend (200-tick polls, <=4 min) ; list -> "tended", 0.0%/day; blood rising on a later poll. Window shot evidence/stump-tended.png
Report each expected line as PASS/FAIL with the raw line.
