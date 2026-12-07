# Factions U1: Factions window (FEATURES row 100)

One game, 10 minutes at most, op player. All GUI coordinates below are window-relative `[x, y]` in GUI pixels (from the window's top-left corner).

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

Any fill that fails is a setup FAIL. Do NOT found a camp until step 2.

## 1. Campless path (before founding a colony)

1. Run `/foundry factions` before founding any camp.
2. PASS: the drawn book window (`374 x 243`, no chest slots) opens showing:
   - Left page: `"Factions"`, `"Evolution 0.00 - Rough"`, breakdown (`Time`, `Colony`, `Industry`, `Fighting`), and 9 faction rows with NO goodwill numbers.
   - Right page: selected faction banner (`16x16`), name, leader, type + tech tier, `"Found a colony to track goodwill."`, beliefs, `[Recent] [Relations] [Known]` buttons, and `[Close]` / disabled `[Gift]`.
3. Click `Relations` at `[275, 102]`: 8 other factions with their static relations (`Hostile`/`Neutral`/`Ally`).
4. Click `Close` at `[223, 222]`: window closes.

## 2. Opening from Town Hall and `/foundry factions list`

1. Found a camp on the pad: `/foundry found Oaks`, `/foundry evolution set 650`.
2. Run `/foundry factions list`: quote the 9 text lines (keeps script compatibility).
3. Open the Town Hall window (`/foundry menu`): verify the 5th link button `"Factions"` is visible above `"Recent events"` (at most 3 event lines, clearing `"Close"`).
4. Click `"Factions"` at `[367, 136]` (Town Hall window `468 x 243`, button rect `[303, 128, 129, 17]`).
5. PASS: opens the Factions book window (`374 x 243`) with `"Evolution 0.65 - Veteran"`, all 9 factions with goodwill numbers in status colour, and the goodwill bar with `-75 / 0 / 75` marks.

## 3. Panes, tooltips, and Gift button

1. Hover the evolution bar at `[99, 63]`: tooltip shows Veteran unlocks and `"Next tier: Elite at 0.80"`. Take a window screenshot.
2. Give yourself emeralds: `/give @s minecraft:emerald 16`.
3. With row 0 (Civil Settlement) selected, click `Gift` at `[327, 222]` (rect `[305, 214, 44, 16]`).
4. PASS: chat says `"<name> took your gift: +.. goodwill."`, the 16-emerald stack is removed from inventory, goodwill rises, and the `Recent` pane shows `"Day <n>  +<pts>  sent a gift"`. Take a screenshot of the `Recent` pane.
5. Click `Relations` at `[275, 102]` (rect `[253, 94, 44, 16]`): screenshot the `Relations` pane.
6. Click `Known` at `[327, 102]` (rect `[305, 94, 44, 16]`): shows `"No known colonies yet."` (until S2). Screenshot the `Known` pane.
7. Click row 3 (Pirates, permanent enemy) at `[99, 152]` (rect `[25, 148, 148, 9]`):
   - Hover the goodwill bar at `[275, 74]` or the disabled `Gift` button at `[327, 222]`: tooltip says `"Never changes their mind."`.
   - Clicking `Gift` at `[327, 222]` does nothing.
8. Click `Back` at `[223, 222]` (rect `[201, 214, 44, 16]`): returns to the Town Hall overview.
