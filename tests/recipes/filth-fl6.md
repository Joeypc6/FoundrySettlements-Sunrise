# FILTH FL6: Sterile Tiles (PC verification recipe)

## PAD: run this at the start of EVERY game, after the usual day/peaceful/advance_time/heal setup

The test world is not flat. Pale moss carpets keep colonists busy ("Pick up pale_moss_carpet"), and lava in a cave
lights world fires ("vine at -49 43 46, cause Lava"). Clear a 65x65 pad around 0 100 0:

    /tp @s 0 100 0
    /fill -32 100 -32 32 106 32 minecraft:air
    /fill -32 107 -32 32 113 32 minecraft:air
    /fill -32 114 -32 32 120 32 minecraft:air
    /fill -32 98 -32 32 99 32 minecraft:stone
    /kill @e[type=minecraft:item]
    /gamerule minecraft:spawn_mobs false
    /weather clear

Any fill that fails (for example "too many blocks") is a setup FAIL: stop and report it. Found the camp only AFTER
the pad is done, on it, near 0 100 0. Everything below takes place on the pad. Where a recipe says "y=100", the
ground top is 99.

## Known SDK gap (do not fail the run on crafting gate)
In Sunrise SDK pin `846e8b1944d5bfce2578a65685952165eb133aee`, `prepare_item_craft` uses `contract = "replace"` (`crates/sunrise-mod-vocab/src/hooks/prepare_item_craft.rs:7-22`), whose generated dispatcher returns early when `result.is_some()` (`crates/sunrise-mod-api-gen/src/dispatch.rs:2281-2284`) and cannot inspect or clear `result`. Therefore `Hooks::prepare_item_craft` is unwired and the vanilla crafting recipe is currently ungated in-game; the research gate logic (`sterile_tile_craft_allowed` / `gate_sterile_tile_craft`) is covered by unit tests.

## Steps

1. Run PAD above. Then found a camp and check the research node:

       /foundry found SterileTest
       /foundry research

   Confirm `Sterile Tiles` (`foundry/sterile_tiles`) appears in the Foundry branch (parent Medicine, requires Masonry, cost 32 quartz).

2. Grant the research:

       /foundry grant sterile_tiles
       /foundry research

   Confirm `Sterile Tiles` is marked done.

3. Test the shaped crafting recipe (`[" Q ", "QCQ", " Q "]` -> 8 tiles) and confirm it does not clash with vanilla quartz bricks:

       /setblock 2 100 0 minecraft:crafting_table
       /give @s minecraft:quartz_block 8
       /give @s minecraft:clay_ball 2

   Open the crafting table at `2 100 0`, place 4 quartz blocks in the cardinal slots (N/S/E/W) and 1 clay ball in the centre, and take the result: expect 8 `Sterile Tile` (`foundry_settlements:sterile_tile`). Place 4 quartz blocks in a 2x2 square: expect vanilla `Quartz Bricks` (unchanged).

4. Test block look, sterile room cleanliness (+0.6 -> "Sterile"), and self-drop:

       /foundry build cook_hut 8 100 8 0
       /foundry debug complete

   Wait 5 s for the room scan, then replace the cook hut's 3x3 interior floor with sterile tiles (adjust coordinates if the cook hut's interior floor differs, using `/foundry rooms` to confirm):

       /fill 9 99 9 11 99 11 foundry_settlements:sterile_tile

   Stand inside the cook hut on the sterile tile floor and run:

       /foundry filth
       /foundry rooms

   Expect room cleanliness `+0.60` (or `0.6`) and label `Sterile`. Take a screenshot `filth-fl6-sterile-room.png` showing the clean white tile floor.

5. Switch to survival, give a pickaxe, and break one sterile tile:

       /gamemode survival
       /give @s minecraft:iron_pickaxe 1

   Break one `foundry_settlements:sterile_tile` block: expect it to drop 1 `foundry_settlements:sterile_tile`.

PASS: Research node present and grantable; crafting recipe yields 8 sterile tiles without clashing with vanilla quartz bricks; tiled room reads `Sterile` (+0.6); texture is a clean white tile; block drops itself when mined with a pickaxe.
