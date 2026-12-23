# Crafting: mod recipe support (#713)

Checked offline or read from the code; nothing here is verified in the game yet. Game test:
`tests/recipes/crafting-713.md`.

| Recipe type | How a colony makes it | Still needs |
| --- | --- | --- |
| `minecraft:crafting` | By hand at a crafting table; reusable tools are fetched and put back | |
| `minecraft:stonecutting` | By hand at a stonecutter | |
| `minecraft:smelting`, `blasting`, `smoking` | Machine batch with fuel | |
| `minecraft:campfire_cooking` | Not by recipe jobs | Adapter: a campfire has no container slots |
| `minecraft:smithing_transform`, `smithing_trim` | Not by recipe jobs; netherite upgrades use the smithing order (#525), which keeps components | Adapter that keeps components |
| `minecraft:brewing` | Not by recipe jobs | Adapter for the brewing stand and potion contents |
| `ae2:inscriber` | Machine batch; presses swap between steps (`craft_pack_tests`) | Live check of the slot sides |
| `ae2:charger` | Machine batch (`craft_pack_tests`) | Live check of the slot |
| `powah:energizing` | Machine batch, one run with one item per slot, once the amounts are decoded | Splitting larger orders into single batches |
| `advanced_ae:reaction` | No | Data adapter: fluid input |
| `ae2:transform`, `ae2:entropy` | No: made in the world, not in a machine | An in-world adapter |
| `ae2:matter_cannon` | No: an ammo table with no product | Nothing |
| Other mod types (Iron Furnaces generator, Blood Magic, Sunny Evolution) | No | Data adapter (a decoder in `mod_decode.rs`) |

None of these rows is known to need a new Sunrise API.

AE2 sets the inscriber's and charger's time and energy in code, so the runner marks both as powered: a
machine that stays silent past its deadline reports "No power".
