# Quarry and mining site choice (#688, #686)

Manual steps not run yet. Write the result and screenshots on the issue.

Creative, cheats on, new flat-enough world with soil/stone below.
1. `/foundry found Test`, then `/foundry recruit` twice. Expected: two colonists join.
2. `/give @s foundry_settlements:hut_quarry`, place it on open colony ground (place a town hall first if the game asks). Expected: a build order for the simple quarry, with a preview reaching in front of the hut.
3. `/foundry debug complete`. Expected: hut, fence, lights and chest stand; one colonist is hired at once.
4. Open the hut block's window, hire the second colonist. Expected: a Quarry section with Layer 1/24, Dug 0%, Blocks left 6144 (256 x 24), Pause, Less deep, Deeper.
5. Make a stockpile: `/foundry zone stockpile <from> <to>` around a chest holding 64 ladders, 8 oak fence gates, 8 oak fences, 2 iron pickaxes, 2 iron shovels, food.
6. Wait in daytime. Expected: gates appear in the fence gaps; both miners take layer 1 from the far side; a ladder stands on the hut-side wall before each new layer; nobody gets stuck (watch both climb out at night); dirt and cobblestone reach the stockpile; **check that colonists shut the gates behind them** and that animals do not get through.
7. Press Less deep (steps of 4, down to 1 layer) until the layer count is no more than the layers already dug. Expected: "Dug out.", the message "The quarry is dug out (x y z)" once, and Close the quarry.
8. Press Close the quarry. Expected: once both miners are out, fences replace the gates and both miners are free.
9. In a second quarry, `/setblock` water in the layer being dug. Expected: digging goes around it, one message with its position, the same line in the window.
10. For #686: in a colony with no mine or quarry and a stone shortage, answer the request with Pick a place. Expected: the window offers Mine and the three quarries; finish one mine with `/foundry debug complete`, a miner is hired.

## Scripted run

`tests/pc/mine-687-688.ps1` runs after its mine part: a `medievaloak.quarry1` with two miners, both seen in the pit with worn tools, gates shut, Less deep down to 4 of 24 layers, one water source dug around and reported, "dug out" once the water is removed, Close the quarry from the window, fences in place of the gates and both miners out.
By eye: the quarry window screenshots. Still by hand: placing the hut block (step 2), animals and climbing out of a deep pit at night (step 6, the script's pit is four layers deep), lava. The script checks no sound.

It does not fit one run: set `MINE687688_PART` to 1 for the mine (#686, #687) or 2 for the quarry (#688, a fresh world).
