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
| `ae2:inscriber` | Machine batch; presses swap between steps. Automation may take only the output, so presses and unused inputs come out by hand (`craft_pack_tests`) | Check in the game |
| `ae2:charger` | Machine batch of one item (`craft_pack_tests`) | Check in the game |
| `powah:energizing` | Machine batches of one craft with one item per slot (an item listed twice fills two slots); unused ingredients come out by hand (`craft_pack_tests`) | Check in the game |
| `advanced_ae:reaction` | No | Data adapter: fluid input |
| `ae2:transform`, `ae2:entropy` | No: made in the world, not in a machine | An in-world adapter |
| `ae2:matter_cannon` | No: an ammo table with no product | Nothing |
| Other mod types (Iron Furnaces generator, Blood Magic, Sunny Evolution) | No | Data adapter (a decoder in `mod_decode.rs`) |

None of these rows is known to need a new Sunrise API.

"By hand" means the machine's own slots (`BlockEntityRef::item_slot` and `set_item_slot`), for stacks no side
of the machine gives to automation.

## Storage mods

Iron Chests (all but the dirt chest) and Storage Drawers drawers are tagged `colony_storage`, so colonists use
them as they use a chest. A compacting drawer shows one stock in three forms; its `shared_stock` tag makes the
colony count one form. A drawer controller or slave is tagged `stock_view`: its slots are the drawers' own, so a
stockpile zone does not list it, and only drawers that stand in a stockpile zone or are colony storage count.

The runner marks the inscriber, charger and energizing orb as powered: a machine that stays silent past
its deadline reports "No power", whatever the cause.

## Recipe graph gaps (#707)

The graph is built from the server's recipe table only. A recipe viewer can also show what a client
mod draws itself (`RecipePage` / `RecipeView`, `RecipesClientHost::panel_recipes`), which the server
cannot read. Found by reading the ports' viewer and server code, not compared in a running game.

| Only the client shows | Why the server graph lacks it | Missing data |
| --- | --- | --- |
| Powah magmator fuels, coolants, solid coolants, heat sources | Viewer categories built in `Powah-Sunrise/src/viewer.rs`, not recipes | Fluid or block and the heat or FE it gives |
| AE2 P2P attunement, certus growth and crank pages | Built in `ae2-sunrise/src/jei_extra.rs` | Trigger item and result |
| Special crafting serializers (dyeing, repair, map and book copying, mod ones such as `backpack:recolor`) | The server lists the recipe without fixed ingredients or result | Inputs and result |
| Blood Magic flask results, living armour downgrades | Worked out in code from the item's contents | Result |
| Entries a client mod adds with no server recipe (in-world actions, fuel and compost tables, mob drops) | No recipe exists on the server | Everything |

No Sunrise gap is filed for these: each mod would have to publish them as server data.

Server rows that stay incomplete:

| Kind | Not known |
| --- | --- |
| `powah:energizing`, `ironfurnaces:generator_blasting` | Time (depends on rods or furnace tier) |
| `ae2:transform`, `ae2:entropy` | Time and station (in-world actions) |
| `bloodmagic:*` | LP and demon will costs are in the log note, not in `energy` |
| AE2, Advanced AE, Blood Magic, fusion | Times are the values without upgrades and with default config |
