# Crafting: mod recipe support (#713)

Checked offline or read from the code; nothing here is verified in the game yet.

| Recipe type | Batch in a machine | Needs |
| --- | --- | --- |
| Vanilla smelting, blasting, smoking | Yes | |
| `ae2:inscriber` | Yes, presses swap between steps (`craft_pack_tests`) | Live check of the inscriber's slots; time and energy are set in AE2 code, so a dead inscriber is not reported as "No power" |
| `ae2:charger` | No | Slot machine adapter (not in `SLOT_MACHINES`) |
| `powah:energizing` | One craft at a time | The orb matches by occupied slot and empties every slot: the runner must refuse any input count above 1 |
| `advanced_ae:reaction` | No | Fluid handling and a slot machine adapter |
| `ae2:transform`, `ae2:entropy` | No | In-world actions, not a machine |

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
