# Crafting: recipe support (#706, #713)

Checked by unit tests and read from the code. In the game, the `ae2:logic_processor` chain was verified
(run s-craft-4, cd83d3be); `tests/pc/crafting.ps1` holds the game checks, `tests/recipes/crafting-713.md`
the mod recipes by hand.

## Craft orders

- A player's order gathers what it lacks: it waits while miners, lumberjacks, farmers and collectors bring the
  raw materials, then makes the item. The colony's own wants (builds, tools, food) only use what is stored.
  Ores are mined only while "skip ores" is off and only if a colony pickaxe takes them, a mine shaft counts
  for cobblestone only, a furnace's contents count only while it has fuel and someone unloads it, and nothing
  is gathered from animals. An order whose raw material cannot be had says which one.
- Planning takes a few milliseconds of a tick at most. An order it cannot finish at once shows "Working out"
  in the order list (Stop cancels it) and its player has the answer in chat within five seconds. A waiting
  order is planned again when stock, zones, workplaces, priorities, furnaces or recipes change, else once a
  minute.
- Fuel is chosen and held with the order's other materials: coal, charcoal, logs, planks, volatile oil, blaze
  rods, dried kelp blocks, coal blocks, lava buckets (the bucket comes back) and mod fuels that burn at least as
  long as coal.
- A craft order cannot name a potion: colony stock counts items by id, and every potion is `minecraft:potion`.
  Potions are ordered with `/foundry brew`, which brews at a brewing stand and has missing glass bottles and
  blaze powder crafted like a player's order, gathering included.

| Recipe type | How a colony makes it | Still needs |
| --- | --- | --- |
| `minecraft:crafting` | By hand at a crafting table; reusable tools are fetched and put back | |
| `minecraft:stonecutting` | By hand at a stonecutter | |
| `minecraft:smelting`, `blasting`, `smoking` | Machine batch in a furnace, blast furnace or smoker; smelting also in any Iron Furnaces furnace | Iron Furnaces: check in the game |
| `minecraft:campfire_cooking` | Up to four foods laid on a lit campfire or soul campfire and picked up as they pop off | Check in the game |
| `minecraft:smithing_transform` | By hand at a smithing table; the template is used up, the gear keeps its enchantments and wear | Check in the game |
| `minecraft:smithing_trim` | No: the result depends on the gear | |
| `minecraft:brewing` | Potion orders only, see above | |
| `ae2:inscriber` | Machine batch; presses swap between steps. Automation may take only the output, so presses and unused inputs come out by hand (`craft_pack_tests`) | Check in the game |
| `ae2:charger` | Machine batch of one item (`craft_pack_tests`) | Check in the game |
| `powah:energizing` | Machine batches of one craft with one item per slot (an item listed twice fills two slots); unused ingredients come out by hand (`craft_pack_tests`) | Check in the game |
| `advanced_ae:reaction` | No | Data adapter: fluid input |
| `ae2:transform`, `ae2:entropy` | No: made in the world, not in a machine | An in-world adapter |
| `ae2:matter_cannon` | No: an ammo table with no product | Nothing |
| Other mod types (Blood Magic, Sunny Evolution, Ender IO) | No | A machine row where one block with item slots does it; see Machines |
| Iron Furnaces' generator | No: it makes energy, no item | Nothing |

None of these rows is known to need a new Sunrise API.

"By hand" means the machine's own slots (`BlockEntityRef::item_slot` and `set_item_slot`), for stacks no side
of the machine gives to automation.

## Machines

The slot machines are data, one row a block, in `data/<namespace>/foundry_machines/*.json`; a pack or mod adds a
machine with a file of its own. A row names the block and its recipe type, the input, output and fuel slots,
`power`, and where needed `burn` (fuel ticks per recipe tick), `one_craft`, `one_per_slot` and `max_items`. A
campfire recipe type needs no slots. A file with a row that is missing a slot list, has an unknown field or takes a
recipe type done by hand (crafting, stonecutting, smithing, brewing) is refused whole, with a log line. A slot the
block does not have is logged once; that row never loads.

A later row for the same block replaces the earlier one. Files apply in resource-id order, which is by file name
and then by namespace (`ae2`, `ironfurnaces`, `powah`, `vanilla` are ours). To replace a shipped row, give your
file the same id as ours in your data pack, or a name that sorts after it (`zz_mypack.json`).

Blocks of one recipe type stand in for each other: the type's own block first, then the nearest. The row of the
block chosen gives the fuel, burn, power and load limits. A machine that refuses a batch, or leaves it untouched
past its time, is left alone for a minute and another is tried; a powered one keeps what it was given.

Other mods' machines have no building rule, an exception to #696 decided for the owner: colonists use them wherever
the player placed them, at full speed.

```json
[{"block": "examplemod:kiln", "recipe": "examplemod:firing", "input": [0], "output": [1], "power": true}]
```

A recipe type the colony does not know is read by the common field names: `ingredient` or `input` (one slot),
`ingredients` or `inputs` (one entry a slot, with `count`), `result`, `results`, `output` or `outputs` (`id` or
`item`, `count`, `chance`), `time` and `energy`. Orders need every output to be certain. A recipe with a field named
for a fluid or a catalyst is not read. Limits:

- One block per machine. Multiblocks (the Sunny Evolution fusion core and its injectors) cannot be a row.
- In-world recipes (`ae2:transform`, `ae2:entropy`) stay unmade.
- Fluids are not read or filled.
- A machine that takes its input when work starts and runs longer than twice its recipe's `time` plus 200 ticks
  is given up as emptied (`time` is 200 where the recipe says none). Ender IO's machines take their input at the
  start and state no time, so no rows ship for them.
- An Iron Furnaces furnace switched to factory or generator mode refuses a batch; another furnace takes it.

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
