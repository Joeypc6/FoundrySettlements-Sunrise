# Part hits, raider bodies, damage types (#93, #218)

Not run yet. Write the result and screenshots on the issue.

Operator, flat test world, one colony with a colonist "Ada".

1. `/foundry debug hitboxes` (toggles). Give Ada only an iron helmet; stand within 16 blocks of Ada and a cow. Expected: part outlines on both, Ada's head outline in the armoured colour.
2. Punch Ada's left arm. Expected: chat line "Hit Left arm (organ: none): ..., armour ..., ... health lost"; a mark where you hit that fades in about 5 s; the body sheet shows the wound on that arm.
3. `/foundry body hit Ada frostbite 10 left_hand`, then `/foundry body hit Ada bomb 60 left_arm`. Expected: "frostbite" on the hand or a finger; the arm gone or its wound "cracked".
4. `/foundry debug raider barbarian melee`. Hit its legs with a stick several times. Expected: chat lines naming legs and feet; it limps when it walks, then lies down; it does not die from the body alone while its health is above zero (outside a raid a fatal wound ends it after the bleed-out time).
5. Save and reload with a hurt raider standing. Expected: it still limps.
6. Set a raider on fire with lava briefly, or drop it 8 blocks. Expected: overlay line, burn or bruise wounds.
7. Shoot a raider with a burning arrow (flame bow). Expected: the overlay line names the struck part.
8. Arm a colonist with `foundry_settlements:short_bow` against a target about 30 blocks away. Expected: some arrows pass over it, fewer at 8 blocks.
9. At a faction colony, hit a resident's legs. Expected: they limp, then lie down; their look otherwise unchanged.
10. Run a raid on a 24+ colonist camp and watch TPS (`/tick query`). Expected: 20.
