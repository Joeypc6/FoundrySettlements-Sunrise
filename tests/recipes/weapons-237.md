# Material weapons and bows in use (#237, #497)

Scripted run 2026-12-25 (r-weapons-3, patched engine): 12 of 12 checks pass. Scripted: `tests/pc/weapons-237.ps1` (parts 1 to 3, about 5 to 9 minutes).

Operator, new superflat creative world, English. `/time set noon`, `/gamerule advance_time false`, `/gamerule spawn_mobs false`.

## 1. Steel axe on an armoured raider

1. `/difficulty easy`, `/foundry debug hitboxes on`, `/foundry debug raider barbarian melee`. Stop it with `/data merge entity @e[tag=foundry_raid_probe,limit=1] {NoAI:1b}` and give it iron armour: `/item replace entity @e[tag=foundry_raid_probe,limit=1] armor.chest with minecraft:iron_chestplate`, and the same for the head, legs and feet.
2. Hit it about ten times with `foundry_settlements:steel_axe`, on a new raider when it dies. Expected: chat lines "Hit Torso (organ: none): cut, armour ..., ... health lost". About one line in three says "bruise" instead of "cut". Some lines say "armour deflected" or "armour reduced".
3. The script compares each line with the wound on the raider's body. It saves the world and reads the raider's saved body, because no command shows a raider's wounds. Expected: a "cut" line leaves only cuts, a "bruise" line only bruises, a "deflected" line nothing.
4. By eye: the raider's flinch fits the line.

Chance: one blow in three is blunt, and iron armour turns some cuts into bruises (those lines say "reduced"). A blow leaves a cut about 30 times in 100 and a bruise about 45. The script goes on to 30 blows if it must; no cut in 30 is about 1 in 45000.

## 2. The smith arms a guard

1. `/difficulty peaceful`, `/foundry found Arms`, `/foundry recruit` four times. `/foundry learn metallurgy`, `smith`, `fletcher` and `hunt`.
2. Build and finish a hut: `/foundry build smith_hut 10 99 -10 0`, then `/foundry debug complete`. The same for `guard_hut -10 99 -10 0`. Hire one colonist as `smith`.
3. A chest at -1 100 0 with 8 `foundry_settlements:steel` and 64 sticks; `/foundry zone stockpile -1 100 0 -1 100 0`.
4. Read before: `/data get block -1 100 0` shows steel and sticks and no weapon; the second colonist's hand is empty (`/data get entity @e[type=foundry_settlements:colonist,name=<name>,limit=1] equipment.mainhand`).
5. `/foundry hire <name> guard`. Expected within 2 minutes: the guard holds a steel spear (1 steel and 2 sticks are gone) or a steel longsword (2 steel and 1 stick).

## 3. The fletcher's hut arms a hunter

1. Build and finish `hunt_hut -10 99 8 0` and `medievaloak.fletcher1 10 100 10 0`. `/foundry hire <third> craft`.
2. Turn tailoring off for all four (`/foundry priority <name> tailor 0`), or the camp sews clothes from the same stock. Add 4 leather, 8 string and 16 arrows to the chest. Read the chest and the fourth colonist's hand as above: no bow, empty hand.
3. `/foundry hire <fourth> hunt`. Expected within 2 minutes: the hunter holds a bow with the model `foundry_settlements:short_bow`; 2 leather and 4 string are gone.

Do part 3 after the guard is armed: a guard with no melee weapon takes a bow from the stock.

No sound is checked. The look of the sprites is `tests/pc/art-360-388-496.ps1`.
