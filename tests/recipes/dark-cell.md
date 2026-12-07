# Dark cell (prisoner mood in a dark cell): pocket-seal recipe

Row: prison dark-cell mood. The mod reads light at the cot position +1 y. It is lit when light is at least 8 (CELL_LIT_MIN), where light = max(block light, sky light - darken).
Base: start from the existing `prison-light` mode in the PC test script. It builds prison1 at 20 100 -10, makes a captive, finds the cot and removes the lanterns.

The earlier runs (1650, 1640) failed because the cell was never sealed. Sky light and the door kept the cot lit, and one run read light at the door instead of above the cot.

The test world uses day, peaceful, advance_time false and heal, so sky light is 15. That is why the pocket must be sealed on all sides.

Steps:
1. Run prison-light up to "PL cot: x,y,z". Call the cot position C and the reading spot P = C + (0,1,0).
2. Seal a pocket around P. Fill the cube from (Px-1, Py-1, Pz-1) to (Px+1, Py+1, Pz+1) with minecraft:stone, but keep P itself and the cot cell C as they are: `fill` the cube with stone using `replace minecraft:air`, then `setblock` P to air. The cot stays, since only air is replaced. Then remove every lantern, torch and glowstone found within 8 blocks.
3. Read the light at P with `Ctl light Px Py Pz Px Py Pz`. PASS if block < 8 and sky = 0.
4. Note the captive's mood from `foundry prisoners` (mood_dark_start). Run `wait 300` four times, which is 1200 ticks, because a single wait over 60 s times out. Read the mood again.
5. Put a torch back inside the pocket next to P, at P + (1,0,0) after setting that block to air. Read the light at P: it should be at least 8. Wait 1200 ticks and read the mood (mood_lit).
6. Checks:
   - sealed_dark: block < 8 and sky 0 at P
   - lit_after_torch: light at P at least 8
   - mood_drop: mood in the dark is at least 15 below mood when lit, or falls by at least 15 over the dark window
   - shot of the sealed pocket from outside
7. Quit the game. The cap is 10 minutes.

Report the raw `Ctl light` and `foundry prisoners` lines.
