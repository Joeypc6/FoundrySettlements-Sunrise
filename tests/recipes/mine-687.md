# Mine building (#687, #515, #686)

Manual steps not run yet. Write the result and screenshots on the issue.

1. New creative world: `/time set day`, `/gamerule advance_time false`, `/difficulty peaceful`. Expected: no mobs, daytime.
2. `/foundry found Test`, then `/foundry recruit` three times. Expected: three colonists.
3. Place two chests and mark them: `/foundry zone stockpile <from> <to>`. Put in: 64 ladders, 64 torches, 256 oak planks, 2 iron pickaxes, 2 iron shovels, 64 bread, plus what the Mine tile's tooltip asks for.
4. Press B, pick the Mine hut, place it on flat ground with solid soil behind it. Expected: the builder builds it.
5. Open the mine hut's window, Workers tab, hire one colonist. Expected: they stand behind the hut and dig down; every cell gets a ladder as soon as it is dug.
6. Watch level 1 (6 blocks down). Expected: three tunnels, 3 wide and 3 high, a plank frame every 4 sections, a torch every 6; the home page shows "Level 1 ... of 36" rising; the miner always climbs out to unload; dirt and stone appear in the hut chest and are carried to the stockpile.
7. Upgrade the hut to level 2 (`/foundry workplaces` gives its number, then `/foundry upgrade <number>`). Expected: the home page offers Work in order, Level 1 and Level 2; click "Work here" on Level 2: the shaft goes 6 lower, new tunnels start before level 1 is finished, and its ore reaches the stock. The ladder stays in the same column after the upgrade, outside the grown building.
8. Pour water two blocks past a tunnel end. Expected: one chat line with the coordinates, a red line in the window, the other tunnels go on.
9. Save and quit while a tunnel is half dug, reload. Expected: digging goes on where it stopped, no items gained or lost.
10. `/foundry guide mine_building`. Expected: five lines, translated in de_de, ar_sa, tr_tr.

## Scripted run

`tests/pc/mine-687-688.ps1` (scenario mode, no extra mods) covers #686 to #688: a cobblestone shortage readies the request, the offered Mine is picked and placed from its window, level 1 is lit, the upgrade, level 2 chosen in the hut window, lit six blocks lower on the same ladder column with coal from it in a chest; then the small quarry (`quarry-688.md`).
By eye: the window screenshots, the red water line and the guide lines. Still by hand: save and reload (step 9), the other languages, water at a tunnel end (step 8). The script checks no sound.

It does not fit one run: set `MINE687688_PART` to 1 for the mine (#686, #687) or 2 for the quarry (#688, a fresh world).
