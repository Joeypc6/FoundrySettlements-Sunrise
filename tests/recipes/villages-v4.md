# VILLAGES V4: adoption, hiring, and caravans (FEATURES rows 192, 193, specs/VILLAGES.md sections 3.3, 3.5, 4)

One game, 15 minutes at most, op player, Sunrise 846e8b1944 (requires V2 seam + V3 conversion merged alongside V4). Evidence (chat lines quoted raw, screenshots) as `evidence/villages-v4-*.png`.

Setup before PAD: `/time set day`, `/gamerule advance_time false`, `/difficulty peaceful`, `/gamemode creative`, cheats on, heal the player.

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

Any fill that fails (for example "too many blocks") is a setup FAIL: stop and report it. Run all steps below on the pad near `0 100 0`.

## 1. Empty camp adopts a settler stray, survives unloading, and hires free

    /foundry camp found TestHall
    /summon minecraft:villager 3 100 0 {CustomName:"Bob",VillagerData:{profession:"minecraft:librarian",level:3,type:"minecraft:plains"}}

1. Wait 2 seconds (one `SCAN` pass):
   - Expect chat: `Bob has settled at TestHall and would join you: /foundry hire.`
   - `/execute if entity @e[type=minecraft:villager]` fails.
   - `/foundry guests` lists `Bob` with `Settler { skill: Research, level: 6 }`.
2. Open `/foundry trade` while the camp still has **zero** colonists:
   - Expect: the drawn trade window opens and shows a row `Settler: Bob Research` with a `Hire` button. Capture `evidence/villages-v4-trade-settler.png`.
3. Test never-leave while unloaded:
   - `/tp @s 500 100 500`
   - Wait 2 minutes (more than 60 `SCAN` passes).
   - `/tp @s 0 100 0`
   - `/foundry guests` still lists `Bob`.
4. Run `/foundry hire`:
   - Expect: `Bob` joins `TestHall` for `0` emeralds (camp now has 1 colonist with Research level 6).

## 2. Wandering trader becomes a Bulk caravan lead, second joins as escort

    /summon minecraft:wandering_trader 4 100 0

1. Wait 2 seconds:
   - Expect chat: `A caravan of ... came to TestHall: ..., a Bulk goods. Use /foundry trade to talk to them.`
   - `/foundry trade` opens the drawn trade window showing the Bulk goods offers. Capture `evidence/villages-v4-trader-caravan.png`.
2. Summon a second wandering trader while the caravan is present:
   - `/summon minecraft:wandering_trader 6 100 0`
   - Wait 2 seconds.
   - Expect chat: `... the trader has come to TestHall.`
   - `/foundry guests` lists the new escort.

## 3. Exotic caravan sells Globe Banner Pattern and an Enchanted Book

    /setblock 2 100 0 minecraft:chest
    /data merge block 2 100 0 {Items:[{Slot:0b,id:"minecraft:emerald",count:64}]}
    /foundry stockpile 2 100 0

Dismiss the existing caravan (or wait/found a second camp), then:

    /foundry caravan exotic

1. Wait for the exotic caravan to arrive, walk beside the trader, and run `/foundry trade`:
   - Expect: a `Globe Banner Pattern` row (~16 emeralds) and an `Enchanted Book (<enchant> <level>)` row (~32 emeralds). Capture `evidence/villages-v4-exotic-book.png`.
2. Buy the enchanted book in the trade window, close the window, and wait 2 seconds for the stockpile move.
3. Inspect the chest at `2 100 0` (`/data get block 2 100 0 Items`):
   - Expect: a `minecraft:enchanted_book` stack with a `minecraft:stored_enchantments` component matching the enchantment shown in the trade window. Capture `evidence/villages-v4-book-chest.png`.
