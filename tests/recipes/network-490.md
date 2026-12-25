# Colony network (#490, #485, #486, #488, #489)

Not run yet. Write the result and screenshots on the issue.

## Hub and terminals

Script: `tests/pc/network-490.ps1`, run by the maintainer's game driver on a flat world at 1280x720, GUI scale 2, at most
10 minutes a run. Every `NETWORK490 ... PASS` line is needed in both runs.

| Run | Driver options | Steps |
| --- | --- | --- |
| 1 | `-ExtraSmods <ae2.smod>` | 1-8 and 10 |
| 2 | `$env:FOUNDRY_AE2 = 'off'` | the refusal and terminal replies of 9 |

For step 6 it takes the seven cobblestone from the AE2 terminal's first slot and puts them back at each hut, and takes
them out once at the end. Judge the `62-*` and `100-guide-*` shots by eye. Not covered by the script: step 9's build list,
creative search and "the hub is still there" (those need the same world reopened without AE2). "Cables under roads"
is run by the same script with `$env:FOUNDRY_PART` set, see below.

By hand:

Profile: Foundry and AE2 15.4.21. New superflat creative world with cheats. Pick X Y Z: Y is the first air layer, Z and X any spot.
1. `/time set day`, `/gamerule advance_time false`, `/difficulty peaceful`, `/ae2 channelmode infinite`, `/tp @s X Y Z`, `/foundry found NetTest`, `/foundry grant networked_colony`.
2. Each line followed by `/foundry debug complete`: `/foundry build medievaloak.networkhub1 X Y Z 0`; `/foundry build medievaloak.build1 <X-24> Y Z 0`; `/foundry build medievaloak.cook1 <X+24> Y Z 0`; `/foundry build medievaloak.lumber1 X Y <Z+24> 0`. Expected: four huts, the hub with controller, drive, acceptor and a terminal.
3. `/setblock <X+8> Y <Z-8> minecraft:chest`; `/foundry zone stockpile <X+7> Y <Z-9> <X+9> Y <Z-7>`; put 3 `foundry_settlements:building_terminal` in the chest.
4. `/foundry recruit`, then `/foundry hire <name> build`. Expected: within minutes one terminal stands in each of the three huts, on the floor. Screenshot each and note its position.
5. Under each of the four terminals: `/setblock <tx> <Y-1> <tz> foundry_settlements:infrastructure_cable` (hub: X+1 <Y-1> Z+1). Join those four at height Y-2 with `/fill ... foundry_settlements:infrastructure_cable` lines.
6. `/setblock X <Y-1> <Z+1> ae2:creative_energy_cell`; put an `ae2:item_storage_cell_1k` into the drive at <X-1> Y <Z+1>. Right-click each of the three hut terminals. Expected: the AE2 terminal opens; an item put in at one hut shows at the other two. Screenshot and keep the log.
7. Break a cable of the run to one hut and right-click its terminal. Expected within seconds: "The colony network is offline: ..."; the others still open. Put the cable back: it opens again.
8. `/ae2 channelmode default`, right-click all three. Expected: all still open and list the drive's items. Then `/ae2 channelmode infinite`.
9. Same world without AE2: the Network Hub is not in the build list or creative search; `/foundry build medievaloak.networkhub1 ...` answers that it needs AE2; right-clicking a placed terminal answers "This terminal needs AE2."; the hub is still there.
10. `/foundry guide network` in en_us and de_de: all pages read, including the channels text. Screenshot.

## Cables under roads and colonists on the network

Profile: Foundry and AE2 15.4.21. First do the hub steps's PC steps 1-4 (hub, three huts, a terminal in each, one builder).
Script: `tests/pc/network-490.ps1` with `$env:FOUNDRY_PART = 'roads'` (steps 1-5) or `'work'` (steps 6-9) and
`-ExtraSmods <ae2.smod>`. It puts dirt under the floor, gives the builder a pickaxe for the stone floor under the
terminals, uses 64 planks in step 6 and counts the step 5 line from the moment cable is in the chest.

1. Lay a road past the huts at ground level: `/fill <X-24> <Y-1> <Z+8> <X+24> <Y-1> <Z+8> minecraft:dirt_path`, plus a gravel stretch: `/fill <X> <Y-1> <Z+8> <X+4> <Y-1> <Z+8> minecraft:gravel`.
2. Put 4 stacks of `foundry_settlements:infrastructure_cable` in the stockpile chest. Expected: the builder lays cable; nothing visible changes on the surface; the gravel does not fall.
3. When the builder is idle: `/execute if block <x> <Y-2> <Z+8> foundry_settlements:infrastructure_cable` for points along the road, and under each terminal (`<tx> <Y-1> <tz>`). Expected: passes.
4. Skip the hub steps's step 5 (no hand-placed cables). Do the hub steps's step 6 (power and a storage cell). Expected: every hut terminal opens and shows the same items.
5. Empty the chest of cable before the run finishes (second world or a longer road). Expected: one message "The builders need infrastructure cable to wire the roads."; work resumes after refilling.
6. Put 32 oak planks in the network only, order a small building from a networked builder's hut. Expected: the builder takes planks at the hut terminal; no hauler delivers.
7. Let a lumberjack or miner with a networked hut finish a load. Expected: the items appear in the terminal; the Stock page lists them once, "Network: N".
8. While a builder walks to the terminal for an item, take that item out yourself. Expected: the builder waits for it; nothing appears from nowhere.
9. Cut the hub's power. Expected: within a few seconds colonists use chests again and nothing is lost; restore power and items are still there.
10. `/foundry guide network` in en_us and de_de: all 9 lines read.

## Terminal in the build order

Script: `tests/pc/network-490.ps1` with `$env:FOUNDRY_PART` set and `-ExtraSmods <ae2.smod>`, one run each.

- `order`: under a hub a new hut's bill lists one terminal; a builder places everything else and waits for it; added, it is
  placed, the order completes, and the terminal cabled by hand shows the hub's stock.
- `older`: huts built before the hub get their terminal from the builder; a hut in a restricted zone says why on its page,
  and gets it once the zone is removed.
- `upgrade`: a builder upgrades a hut with a terminal; it keeps exactly one, and no terminal item is lost or doubled.
