# PC scenario: sculptures (RM5)

Scripted run on the Windows PC (peaceful, day, advance_time false, heal). Build: foundry_settlements.smod from this branch.

1. `/foundry found Test`, `/foundry recruit` twice; give them Art priority (`/foundry priority <name> art 1`).
2. `/give @s foundry_settlements:sculptors_table`; place it inside the camp radius, near a stockpile zone with a chest.
   Put 32 `minecraft:stone` and 40 `minecraft:oak_planks` in the chest.
3. Give a colonist history: let a guard fight a summoned zombie, or
   build a hut so memory has `Defended`/`Built` events (`/foundry sheet <name>` shows the log).
4. `/foundry sculpt camp small stone`, then `/foundry sculpt <name> large wood`, then `/foundry sculpt camp grand stone`.
5. Expect: an Art worker walks to the table, fetches stone, carves (dwell grows with size), places the block on open
   ground 3-7 blocks from the centre. `/foundry sculptures` lists title, description ("... depicting <name>, who <deed>"),
   quality and beauty (small normal stone = 55; good = 110).
6. Break one sculpture: the next `/foundry sculptures` no longer lists it.
7. Save and reload the world: the list is unchanged. Take screenshots of all three sizes and the table.
8. Errors: `/foundry sculpt camp huge stone` and `... gold` answer with the size/material help.
