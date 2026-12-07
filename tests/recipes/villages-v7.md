# VILLAGES V7: world datapack toggle, Foundry advancements, bell recipe, and guide page (FEATURES rows 194, 198; specs/VILLAGES.md 1.4 & 4)

One game, 15 minutes at most, op player, Sunrise 846e8b1944 (fresh world, default config). Evidence (chat lines quoted raw, screenshots) as `evidence/villages-v7-*.png`.

Setup before PAD: `/time set day`, `/gamerule advance_time false`, `/difficulty normal`, `/gamemode creative`, cheats on, heal the player.

## PAD: run this at the start of EVERY game, after the usual day/advance_time/heal setup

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

## 1. Guide page (`villages`, 5 lines)

    /foundry guide
    /foundry guide villages

1. Expect: `/foundry guide` contents lists "Villages and settlers" (clickable link).
2. Expect: `/foundry guide villages` shows the title, 5 body lines (no raw lang keys, no the colony sim names), and Back / Contents navigation.
3. Capture `evidence/villages-v7-guide.png`.

## 2. Bell recipe

    /give @s minecraft:stick 1
    /give @s minecraft:gold_ingot 5
    /setblock 2 100 0 minecraft:crafting_table

1. Open the crafting table and arrange ` S ` / `GGG` / `G G` (stick top-center, gold ingots across middle and bottom corners).
2. Expect: output is `minecraft:bell` (count 1). Craft it, place it, and ring it.
3. Capture `evidence/villages-v7-bell.png`.

## 3. "What a Deal!" advancement on trade (not on hire)

Set up a colony with a stockpile chest containing 64 emeralds and summon a caravan:

    /foundry debug camp
    /setblock 4 100 0 minecraft:chest
    /data merge block 4 100 0 {Items:[{Slot:0b,id:"minecraft:emerald",count:64}]}
    /foundry zone stockpile 3 100 -1 5 101 1
    /foundry caravan bulk

1. Revoke any existing trade advancement first: `/advancement revoke @s only minecraft:adventure/trade`.
2. If a hireable guest is listed in `/foundry trade`, hire them first and verify `/advancement revoke @s only minecraft:adventure/trade` reports nothing to revoke (or no toast appeared).
3. Open `/foundry trade` and buy one offer from the caravan.
4. Expect: "What a Deal!" (`minecraft:adventure/trade`) advancement toast appears.
5. Capture `evidence/villages-v7-trade-adv.png`.

## 4. "Hero of the Village" advancement on raid victory

    /advancement revoke @s only minecraft:adventure/hero_of_the_village
    /foundry raid

1. Defeat the raiders (kill them until the raid ends in victory).
2. Expect: "Hero of the Village" (`minecraft:adventure/hero_of_the_village`) advancement toast appears.
3. Capture `evidence/villages-v7-hero-adv.png`.

## 5. `villages.vanilla` world datapack toggle

1. With default config (`villages.vanilla false`):
   - `/locate structure #minecraft:village` fails (no vanilla villages).
   - Confirm `<world>/datapacks/foundry_vanilla_villages/` does NOT exist.
2. Run `/foundry config villages.vanilla true`.
   - Expect op chat message: "Vanilla villages are on. Reopen the world; only new chunks get villages."
   - Confirm `<world>/datapacks/foundry_vanilla_villages/pack.mcmeta` and `<world>/datapacks/foundry_vanilla_villages/data/minecraft/worldgen/structure_set/villages.json` exist.
3. Save, quit to title, and reopen the world.
   - `/locate structure #minecraft:village` succeeds (proves Sunrise enables the new world pack above Foundry's hidden pack).
   - Capture `evidence/villages-v7-vanilla-on.png`.
4. Run `/foundry config villages.vanilla false`.
   - Expect op chat message: "Vanilla villages are off. Reopen the world to apply it to new chunks."
   - Confirm `<world>/datapacks/foundry_vanilla_villages/` was removed.
5. Save, quit to title, and reopen the world.
   - `/locate structure #minecraft:village` fails again.

## Pass / Gap criteria

- PASS: sections 1-5 all pass, no raw lang keys, no the colony sim names, bell crafts, both advancements toast on their Foundry triggers (never on `Act::Hire`), and the world datapack toggles village generation across reopen.
- If `/locate structure #minecraft:village` still fails after step 5.3 even though `<world>/datapacks/foundry_vanilla_villages/` exists with `min_format: 121`, record it as a Sunrise gap (auto-enabling a newly written world datapack).
