# PC recipe: rows the merged Sunrise APIs unblock


Setup for every case below: superflat or a flat platform, `time set day`, `gamerule advance_time false`,
`difficulty peaceful`, cheats on, heal the player.

## Row 101: crawling, now a real pose and a real low box (sunrise#8291)

Run `recipes\crawl.md` (a) to (f). Its "Known gap" note at the end no longer applies. Add:

1. Standing colonist: from 2 blocks away look at a point 1.5 blocks above its feet: `looking_at` is the colonist.
2. Downed (after (a), within 10 s): the same point now hits nothing (or the block behind); a point 0.3 above its feet
   hits the colonist. F3+B screenshot: the outline is 0.6 high. `evidence\crawl-box-down.png`
3. Crawling (b): the outline stays 0.6 high while it moves, and the crawl animation is not tilted twice (the citizen
   model draws the pose; the villager body stays hidden). `evidence\crawl-box-moving.png`
4. In bed: the colonist lies in the bed as before (sleeping pose, not swimming).
5. Peg leg (e): the 1.5 point hits the colonist again and the outline is full height. `evidence\crawl-box-up.png`
6. Reload (f): quit and reload while A is down; within 15 s the outline is low again.
7. LAN guest (the dedicated-server case: a client that has only what the server sent): in `lan` fashion, join with the
   second client while A is down; F3+B on the guest shows the 0.6 outline, and the guest's `looking_at` follows
   steps 1 and 2. `evidence\crawl-box-guest.png`

Still a gap (expected, not a FAIL): a crawler's path may include a one-block rise it cannot climb; it gives up after
~15 s and retries.

## Row 57: fisher, catches from the real loot table with luck (sunrise#8289)

1. `foundry found Fish`; `foundry recruit`; call the colonist A (`foundry roster`).
2. A pond next to the camp centre (x y z): `fill ~5 ~-1 ~-3 ~11 ~-1 ~3 minecraft:water`.
3. A stockpile with rods: `setblock ~-3 ~ ~ minecraft:chest`; `item replace block ~-3 ~ ~ container.0 with
   minecraft:fishing_rod`; `foundry zone stockpile <the chest pos> <the chest pos>`.
4. `foundry hire A fish` (else `foundry priority A fish 1`); `foundry skill set A fish 4` if the skill word is taken.
5. Table check (no fisher needed): `loot give @s loot foundry_settlements:gameplay/fishing` five times: each gives one
   item (fish mostly; junk; sometimes treasure). No "unknown loot table" error.
6. Wait 3-4 min: `foundry info A` and the chest (`data get block <pos> Items`) show catches (cod, salmon, ... and now
   possibly junk with damage or a potion, treasure with enchantments). Screenshot A casting: `evidence\fisher-cast.png`.
7. FAIL if A's status says "no fishing table", or the log has a refusal for it.

PASS = row 57 has PC evidence for `World::fish`.

## Row 77: body parts stay out of frames and droppers (sunrise#8293)

1. Item frame, put refused: `summon minecraft:item_frame ~ ~1 ~2 {Facing:2b,Fixed:0b}` on a wall block;
   `item replace entity @s weapon.mainhand with foundry_settlements:part_heart`; right-click the frame.
   Expect: `data get entity @e[type=minecraft:item_frame,limit=1,sort=nearest] Item` finds nothing, the heart is still
   in hand, action bar "Body parts do not go in containers: ...". `evidence\part-frame.png`
2. Framed item still turns with a part in hand: put a stick in the frame, hold the heart again, right-click: the stick
   rotates (`ItemRotation` 1).
3. Dropper into a chest: `setblock ~3 ~ ~ minecraft:dropper[facing=east]`; `setblock ~4 ~ ~ minecraft:chest`;
   `item replace block ~3 ~ ~ container.0 with foundry_settlements:part_heart`;
   `setblock ~3 ~1 ~ minecraft:redstone_block`. Expect: the dropper still has the heart, the chest is empty, nothing
   dropped on the ground. Control: same with `minecraft:stone` (remove the redstone block first): it moves to the chest.
4. Composter: vanilla cannot compost a body part, so there is nothing to see in game; the veto is unit-tested
   (`hoppers_droppers_and_composters_refuse_only_body_parts`).

## Gore setting (sunrise#8288)

Green on the fabd6828 base (runs 8012 / 8013). One screenshot pair on the new base is enough: a placed part and a
blood decal with the option on, then off.

## Still waiting (no change, do not test as new)

- Row 73 biome temperature at a position and snow: sunrise#7757 (open). Foundry keeps its altitude lapse.
- A refused open of a loot chest on colony land still rolls its loot and angers piglins: sunrise#8292 (open).
