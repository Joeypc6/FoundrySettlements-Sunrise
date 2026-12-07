# Research A: buildings and colony management

Foundry Settlements at `d376ca06b0af1ba78fb74c343b1591a546b102e4` against MineColonies `b7c26b766b914ee4bd94093e3c5f6b69732153ac`
(`<minecolonies-src>`, GPL-3.0). MineColonies paths below are relative to `src/main/java/com/minecolonies/`
unless they start with `resources/`. Foundry paths are relative to the repo root. Docs only; nothing was run.

Two corrections to the plan files first, because they change what is "missing":

1. **H2 is not "todo".** `src/core/modules.rs` (commit a893dd6, 653 lines, `modules_tests.rs` 369 lines) already has a settings
   system, hiring, a `RequestBoard`, and a research gate tree. MINECOLONIES-PLAN.md row H2 and FEATURES.md (no row at all) are stale.
   What exists is much thinner than MineColonies' version. Details in section 8.
2. **W1's "claiming an abandoned colony" is already coded.** `src/engine/townhall.rs:220-231` (`use_without_item`) lets a player use an
   ownerless world-gen town hall to found their colony there. It is not on the PC and not in FEATURES.

---

## 1. FEATURES 35: mod-machine buildings

**MineColonies:** nothing comparable. Its optional-mod handling is Domum Ornamentum blocks (`textureData` on blueprint blocks) and
its own `compatibility/` package; no hut swaps in a machine block by tier.

**Foundry now:** `src/core/blueprint.rs:293-307` `MOD_BLOCKS` swaps a vanilla block for a mod block from a tier up, only when the mod
is installed (`Blueprint::with_mods`, `blueprint.rs:97`; `Camp::place_order` calls it, `camp.rs:936`). 14 rows:

| Mod | Block | Hut / tier |
|---|---|---|
| Tinkers | `tconstruct:crafting_station` | smith, 2 |
| Ender IO | `enderio:stirling_generator` | operate, 3 |
| GregTech | `gregtech:steam_alloy_smelter` | operate, 4 |
| AE2 | `ae2:controller` | operate, 5 |
| Sunny Evolution | `sunnyevolution:charging_station` | operate, 5 |
| Blood Magic | `bloodmagic:altar` | doctor, 3 |
| Iron Furnaces | iron / gold / diamond furnace | smith, 3 / 4 / 5 |
| Iron Chests | iron / gold / diamond chest | any, 3 / 4 / 5 |
| Storage Drawers | `storagedrawers:oak_full_drawers_4` | haul, 2 |
| Powah | `powah:energy_cell_basic` | operate, 2 |

`acts_as` (`blueprint.rs:312`) maps Iron Furnaces, Iron Chests and the Tinkers station back to the vanilla furnace, chest and
crafting table so the hut's jobs still work. Rows 33 and 34 are Done on the PC (Iron Furnaces, Iron Chests, Storage Drawers).

**Missing for row 35:**
- Evidence only: no PC run with Powah, AE2, GT steam, Tinkers, Blood Magic, Ender IO or Sunny Evolution installed. The unit test
  only proves swap-in and fallback.
- Of the seven mods in the row, only the Operate hut and the Doctor hut use a machine for anything beyond looks. The blocks are
  decoration in the building; nothing in `core/camp.rs` makes a colonist use them. The Machine Operator job (row 26) works through
  *declared faces* (row 36), not through these blocks. Whether the swapped block should ever matter is an **owner decision**.
- `acts_as` has no entry for Powah, Ender IO, GT, AE2, Blood Magic or Sunny Evolution blocks, so a hut containing them has no
  station of the vanilla kind. If a station block is swapped out (the hut's workstation, e.g. brewing stand to altar) the job
  detection depends on `Work`'s station: `station_block` (`blueprint.rs:255`) is checked against the world. Needs a unit test
  that a doctor still finds the station at tier 3 with Blood Magic installed. I did not verify this; flagged.
- The GT steam block at Operate tier 4 and the AE2 controller at tier 5 are single blocks. Nothing in the buildings places the
  multi-block parts the mods need to work, so they are display only.

---

## 2. FEATURES 56 / H1: other huts, other styles, the stable

**MineColonies:**
- 23 style folders under `resources/blueprints/minecolonies/` (acacia, ancientathens, birch, caledonia, cavern, colonial, darkoak,
  fortress, incan, jungle, lostcity, medievalbirch, medievaldarkoak, medievaloak, medievalspruce, nordic, original, pagoda,
  sandstone, shire, spacewars, truedwarven, warped) plus `template`. Blueprint files per style: 235 (truedwarven) to 555 (original).
- Each style has a `pack.json` (`icon`, `name`, `authors`, `desc`, `mods` = structurize + minecolonies, `version` 1, `pack-format` 1) and
  category folders: `fundamentals`, `craftsmanship`, `agriculture`, `education`, `infrastructure`, `military`, `mystic`, `decorations`,
  `walls`. Hut blueprints are `<hut><level>.blueprint`, levels 1-5. Alt variants are `alt<hut><level>` (a second look for the same hut
  at the same levels; only `fundamentals` has e.g. `altbuilder1..5`, `alttownhall1..5`).
- Hut name sets differ per style. Counting distinct blueprint stems (levels collapsed): medievaloak 83, original 96, colonial 107,
  fortress 95, jungle 92, truedwarven 43, birch 53. `medievaloak` is the only style that has `altblacksmith`, `altlibrary` missing from
  medievalbirch / medievaldarkoak / medievalspruce, and so on. Many other styles lack `gatehouse`, `netherworker`, `mysticalsite`, `graveyard`.
- **`medievaloak` has no `stable` blueprint.** 11 other styles do (acacia, ancientathens, birch, colonial, fortress, jungle, nordic,
  original, sandstone, shire, spacewars), under `<style>/military/stable1..5.blueprint`.

**Foundry now:**
- `tools/import_blueprints.py` + `data/foundry_settlements/foundry_blueprints/<style>/<id><level>.json`, indexed by `styles.json`
  (source: MineColonies, `fallback: medievaloak`). The index has 23 styles. Per style: medievaloak 51 buildings; colonial 14;
  ancientathens 14; sandstone 13; shire 13; the other 18 styles 20 each.
- Those 20 are the original works' huts + townhall + residence (the WK1 hut set). The H1 huts (`NEW` in the importer, 31 ids) were added
  **only to medievaloak**: `import_blueprints.py:19-20` "adds only the huts of NEW to the output folder ... in the given styles or
  medievaloak". Result: in every non-oak style, 31 buildings fall back to medievaloak (`engine/buildings.rs:64` `styled`).
  That fallback is why plan row H1 says "other styles still on the medieval oak fallback".
- `sandstone`, `shire`, `colonial`, `ancientathens` lack even some base huts (`cook`, `farm`, `haul`, `lumber`, `mine`, `ranch`;
  sandstone and shire also `residence`), so they fall back for those too. This is the styles.json listing, not a wording guess.
- Style choice is `Camp::style`, set with `/foundry style <name>` (`engine/commands.rs:504`). No player UI picks it (no screen).
- Stable: `core/building.rs:32` has `("stable", Work::Ranch, "Stable")`, `NEW` lists `"stable": "stable"`, but no medievaloak
  blueprint exists, so a stable hut block resolves to no blueprint (`engine/huts.rs` `first_level` returns `None` and tells the player
  "No stable building in the medievaloak style").

**Missing:**
1. Run the importer's `NEW` set over the other 22 styles. About 22 x ~28 extra files. Each style's own huts (e.g. `nordic` has
   baker, kitchen, enchanter...) would replace the fallback. Needs a **budget decision**: the blueprints are already in the GPL repo, size
   is JSON text; the medievaloak H1 add took the smod to 12.5 MB (FEATURES 56), so all styles could mean ~100+ MB. Options:
   (a) all styles, (b) a curated 6-8 (medievaloak, medievalbirch, medievalspruce, medievaldarkoak, nordic, colonial, shire, original),
   (c) ship styles as optional data packs, which is what MineColonies' own `pack.json` format is designed for.
2. Stable: import `stable1..5` from one of the 11 styles that has it, remap it into medievaloak's palette (blocks from
   `military/stable*.blueprint` in e.g. `original`), or fall back to a style that has it. **Owner decision:** a medievaloak-matching
   stable would be a retextured/palette-mapped import (a MineColonies copy, permitted by the GPL decision) versus a fallback to `original`.
3. Alt variants (`alt*`), the courier/warehouse variants (`harbor*`, `wall*`, `integratedcourier`), and the 11 `restaurant`/`tavernrestaurant`
   etc. are not imported at all. They are optional extras; the row does not require them.
4. A style picker in the colony screen (see section 4).

---

## 3. FEATURES 57: fisher (engine side)

**MineColonies:** `FISHER_WORK` module in `core/colony/buildings/modules/BuildingModules.java:211` (a `WorkerBuildingModule`,
1 worker for all levels; job skills Dexterity/Focus per the nearby definitions; no per-hut setting). Its AI casts a rod at water from a
fishing spot found around the hut and uses a *fishing rod* from its inventory, with a "water pond" requirement (it needs a water
body, not the shore). I read the module list, not `EntityAIWorkFisherman` itself. Catch is vanilla fishing loot, not a fixed
cod/salmon list.

**Foundry now:**
- `core/chores.rs:129-162` finds water near the fisherman's hut and pushes `JobKey::Fish { pos }` jobs; `chores.rs:326` turns the job
  into `Stage::timed(stand, Action::Fish { water }, FISH_TICKS)`; `camp.rs:1874` executes it via `World::catch(id, water)`.
- `core/chores.rs:36` `fish_for(roll)` picks cod / salmon / pufferfish / tropical fish. Fish jobs start only while the camp holds fewer food
  items than the threshold at `chores.rs:12`.
- `engine/world.rs:940` `fn catch` is the engine side, not run on the PC.
- `modules.rs:122` `S_CATCH` is a hut setting: any / cod / salmon / tropical_fish / pufferfish, applied through `chosen_item`.
- `modules.rs` `NEEDS`: fish asks for `minecraft:string` as a "Tool" request. MineColonies' fisher needs a fishing rod; string is a
  placeholder.

**Missing:**
- PC run of the fishing loop (shore stand spot, bobber/animation if any, item reaching the stockpile).
- Fishing rod as the tool (MineColonies) instead of string as a Tool request. Check what `World::catch` actually requires before changing.
- Catch from vanilla fishing loot (`minecraft:gameplay/fishing` table: fish, junk, treasure) rather than four hardcoded fish, if 1:1 matters.
  Needs an owner call (hardcoded fish are simpler to test; loot table matches vanilla and MineColonies).
- MineColonies' fisher also has research effects tied to it (e.g. "Fisherman" unlock). See section 8.

---

## 4. MINECOLONIES-PLAN B2 Styles

**MineColonies:** a style is a Structurize blueprint pack (`pack.json` format above). A colony has a "style" (its pack); each build
tool uses it when the player picks a hut. There is no per-camp style in the engine beyond what the player chose when placing the hut
and what the town-hall style button sets. Alt variants are chosen in the build window.

**Foundry now:** `Camp::style: Option<String>` (`core/camp.rs:593`), `Workplace::style` (`camp.rs:417`); a building keeps the style it was
built in and its upgrade uses that style's next level (`camp.rs:1085-1087`, `upgrade()` at `camp.rs:1068`). `/foundry style` lists and sets.
`buildings.rs:64` `styled` falls back to `medievaloak` per building.

**Missing:**
- A menu to choose the style (a "Style" icon on the camp or orders page cycling the 23). Only the command exists.
- A style preview (each `pack.json` has an `icon` PNG: `medievaloak.png`, etc.). Not imported.
- Per-hut style override at place time (MineColonies lets each build pick a style).
- The `desc`/`authors` from `pack.json` (credit in NOTICE and an in-game description). Authors are in each `pack.json`
  (`Carlansor` for medievaloak, `Luna`, `John Reiher` for nordic). GPL credit lines need these; not in `styles.json` today.
- Fallback must be per building, which it already is. Keep.

---

## 5. B3 Construction

**MineColonies:**
- `core/colony/workorders/`: `WorkOrderBuilding` (hut build/upgrade/repair/remove), `WorkOrderDecoration`, `WorkOrderMiner`,
  `WorkOrderPlantationField`; `AbstractWorkOrder` fields (`AbstractWorkOrder.java:49-168`): id, priority, claimedBy (builder position),
  `claimedByBuilding`, structure pack/path, translation key, workOrderType, location, rotation, mirrored, currentLevel, targetLevel,
  `amountOfResources`, `stage` (`BuildingProgressStage`), iterator type, cleared, requested, bounding box.
- Builder AI `core/entity/ai/workers/builder/EntityAIStructureBuilder.java` + `util/BuildingProgressStage.java`:
  stages `CLEAR, BUILD_SOLID, CLEAR_WATER, CLEAR_NON_SOLIDS, DECORATE, SPAWN, REMOVE, REMOVE_WATER, WEAK_SOLID` (the structure is built
  in layers: clear, then solid blocks, then non-solid, then decorations, then entity spawns).
- Iterator modes from Structurize via `BuilderModeSetting` (hut setting, unlocked by a research effect `BUILDER_MODE`).
- Resources: `BuildingResourcesModule` and the builder's requests (section 8); a builder requests the bill's items through the
  request system, a worker `amountOfResources` of the bill.
- Placement checks in `core/placementhandlers/main/SurvivalHandler.java:104-127`: a hut must be in colony chunks where the player has
  `MANAGE_HUTS`; `ColonyManager.isFarEnoughFromColonies` (`core/colony/ColonyManager.java:311`) uses
  `max(minColonyDistance, initialColonySize) << 4` blocks (config: minColonyDistance 8, initialColonySize 4, maxColonySize 20).
  There is **no plot concept** in MineColonies: huts can't overlap by block placement rules (Structurize checks), but a lower level
  doesn't reserve its upgrade's footprint. T2 (plots) is Foundry's own idea (user decision 2026-12-06).
- Build speed is a research effect (`BLOCK_PLACE_SPEED` levels 0.1, 0.25, 0.5, 1, 2; `BLOCK_BREAK_SPEED` same) and builder skill.

**Foundry now:** `core/camp.rs` `BuildOrder` (`camp.rs:177-215`, `plot()` at 193, `reserve` for the plot), `place_order` (935-1000), `upgrade`
(1068), `order_report` (2734), builders work per-part from the converted bill (`camp.rs:1363`). T2: `reserve` = union of every level's bounds,
`overlaps` refuses overlapping plots except the workplace's own upgrade. Row 30: tiers 1-5 via next-tier blueprints. Row B3 in plan:
"code + unit test; PC check pending".

**Missing:**
1. Layered build order (clear / solid / non-solid / decorate). Foundry builds part-by-part from the bill; `camp.rs:216`
   `if self.blueprint.style.is_some() && attempt > 0` shows some retry handling but not a staged iterator. Check `BuildOrder` for ordering;
   I did not read the placing order. A solid-first ordering would stop torches, doors and ladders being placed before their supports.
2. Priority between orders (`AbstractWorkOrder.priority`), which MineColonies exposes in the work-order list. Foundry's `urgent: bool` exists
   (`camp.rs` `BuildOrder.urgent`), but no priority integer and no UI to set it.
3. Remove / repair orders (MineColonies: `WorkOrderBuilding` types BUILD, UPGRADE, REPAIR, REMOVE). Foundry has build/upgrade only.
   Decoration orders (`WorkOrderDecoration`) = RM4's placing of requested decor.
4. Builder claiming per order (`claimedBy`) is implemented as `BuildOrder.builders: Vec<..>` (multiple builders per order); MineColonies is
   one builder per order. Keep Foundry's, mention in decisions.
5. A PC run of upgrade rebuild-in-place (B3's pending check).
6. Distance rule between colonies: Foundry `claims::founding` (`core/claims.rs:75`) with `MAX_SITES` (per owner). Compare numbers to
   MineColonies' defaults above; needs a **decision** whether to adopt `minColonyDistance 8 chunks / initialColonySize 4`.

---

## 6. M1 Menus: work-order list and town hall overview

**MineColonies windows** (`core/client/gui/`):
- Town hall (`townhall/`, 14 classes): `WindowMainPage` (overview), `WindowCitizenPage`, `WindowInfoPage`, `WindowStatsPage`,
  `WindowPermissionsPage`, `WindowSettings`, `WindowAlliancePage`, `WindowTownHallMercenary`, plus name entry, reactivate, delete-abandoned,
  `WindowTownHallColonyManage`, `WindowTownHallCantCreateColony`.
- Hut window skeletons: `AbstractBuildingMainWindow`, `AbstractModuleWindow`, `AbstractWindowWorkerModuleBuilding`, `WindowHireWorker`,
  `WindowAssignCitizen`, `WindowHutAllInventory`, `WindowBuildBuilding`, `WindowResourceList`, `WindowRequestDetail`, `WindowResearchTree`,
  `WindowClipBoard` (the **work-order list**: the clipboard item opens it; lists orders with priority up/down, claim/delete),
  `WindowSupplies`.
- Module windows (`modules/building/`): `WorkOrderModuleWindow` (the work-order list inside the town hall's builder tab), `WindowHutRequestTaskModule`,
  `SettingsModuleWindow`, `DOCraftingWindow`, `WindowListRecipes`, `WindowBuilderResModule`, `WindowStatsModule`, `MinimumStockModuleWindow`,
  `WarehouseOptionsModuleWindow`, `WindowHutMinerModule`, `WindowSelectRequest`, `UniversityModuleWindow`, `EntityListModuleWindow`,
  `FarmFieldsModuleWindow`, `PlantationFieldsModuleWindow`, `RestaurantMenuModuleWindow`, `GraveyardManagementWindow`, `ConnectionModuleWindow`,
  `ExpeditionLogModuleWindow`, `EnchanterStationModuleWindow`, `ItemListModuleWindow`, `ToolModuleWindow`.

**Foundry now:** the Colony screen has Camp, Colonist, Stock, Research, Orders, Prison, Trade, Requests, Hut(wp) pages
(`core/screens.rs:15-30`, built from `camp_page`, `orders_page` (356), `hut_page` (578), `requests_page` (564), `research_page` (310)
as chest-style item grids). `core/hall.rs` `HallView` (122) / `HutView` (145) feeds the town-hall UI; `HutAct` upgrades / hires / fires.

**Missing:**
- A **work-order list** with priorities: `orders_page` lists orders but there is no up/down priority, per-order cancel, or "claim by builder N"
  view. Source: `WindowClipBoard.java`, `WorkOrderModuleWindow.java`, `AbstractWorkOrder` (id, priority, type, level, claimedBy).
- A **town hall overview page** (`WindowMainPage` + `WindowInfoPage`): colony name, citizen count/cap, happiness, buildings count by type,
  active work-order count, last raid, research in progress. `camp_page` has a roster/summary; confirm contents against `WindowMainPage`.
- Permissions page (ranks: owner, officer, friend, neutral, hostile with per-action flags): Foundry has only `owner + members`
  (`claims.rs:35`). Decide how far to take it (**owner decision**; MineColonies' permission set is `Action` enum, I did not enumerate it).
- Alliances, mercenaries, colony management (delete/reactivate): skip unless asked.
- Hut statistics module (`BuildingStatisticsModule`, `BarracksStatisticsModule`), worker productivity per hut: not present.
- Hut "inventory" view (`WindowHutAllInventory`): what the hut holds; `hut_page` shows requests but not contents.

---

## 7. T2 Plots

**MineColonies:** no plots. See section 5. Hut blocks claim a colony chunk; plot fields exist only for **farm fields**
(`FarmFieldPlotResizeMessage`, `WindowField`, `PlantationFieldsModule`): a field is a rectangle of the farmer or plantation hut.

**Foundry now:** done (`camp.rs:177-200, 941-1000`). A hut's plot is the bounding box of its largest level; orders whose plots overlap are
refused. Unit-tested (98f1af2).

**Missing:**
- Plots for **farm and plantation fields** if the farm hut is meant to run fields like MineColonies (Foundry's farm work uses
  `farm` zones; check whether fields are a zone concept). Plantation fields (MineColonies `BuildingPlantation` with 9+ field types,
  research-unlocked: jungle, sea, exotic, nether). Decision: out of scope unless the owner says fields are wanted.
- Plot overlay on the ground (outline) when placing a hut block: MineColonies shows the blueprint preview via the build tool; Foundry has
  `core/preview.rs` and `engine/preview.rs` (a preview exists for orders). Check the plot box is shown; not verified.

---

## 8. H2 hut functions: modules, hiring, requests and delivery, research tree

### 8a. MineColonies hut modules

`core/colony/buildings/modules/BuildingModules.java` (635 lines) registers each hut's modules by id. Module classes in that folder:
`AbstractAssignedCitizenModule`, `AbstractCraftingBuildingModule`, `AbstractDOCraftingBuildingModule`, `AnimalHerdingModule`,
`BarracksStatisticsModule`, `BedHandlingModule`, `BuildingExtensionsModule`, `BuildingResourcesModule`, `BuildingStatisticsModule`,
`ChildrenBuildingModule`, `ColonyConnectionModule`, `CourierAssignmentModule`, `CraftingWorkerBuildingModule`, `DeliverymanAssignmentModule`,
`EnchanterStationsModule`, `EntityListModule`, `ExpeditionLogModule`, `FurnaceUserModule`, `GraveyardManagementModule`,
`GuardBuildingModule`, `HomeBuildingModule`, `HospitalAssignmentModule`, `ItemListModule`, `LivingBuildingModule`,
`LumberjackAssignmentModule`, `MinerBuildingModule`, `MinerLevelManagementModule`, `MinimumStockModule`, `NoPrivateCrafterWorkerModule`,
`QuarryModule`, `RestaurantMenuModule`, `SettingsModule`, `SimpleCraftingModule`, `StableCavalryBuildingModule`,
`TavernBuildingModule`, `TavernLivingBuildingModule`, `WarehouseModule`, `WarehouseRequestQueueModule`, `WorkAtHomeBuildingModule`,
`WorkerBuildingModule`; plus `settings/` (setting types: `BoolSetting`, `IntSetting`, `StringSetting`, `BlockSetting`, `BuilderModeSetting`,
`CrafterRecipeSetting`, `DynamicTreesSetting`, `BeekeeperCollectionSetting`, `GuardFollowModeSetting`, `GuardPatrolModeSetting`,
`GuardTaskSetting`, `RecipeSetting`, `StringSettingWithDesc`).

**Worker counts** (the `WorkerBuildingModule(job, primarySkill, secondarySkill, canBeHired, maxWorkers(building))` lambda,
`BuildingModules.java`): almost every hut is `(b) -> 1`: **one worker at every level** (builder, farmer, miner, lumberjack, cook,
baker, blacksmith, crusher, sawmill, fisher, herders, plantation, florist, beekeeper, composter, alchemist, concretemixer, dyer, fletcher,
glassblower, mechanic, stonemason, smeltery, etc.). The exceptions:

| Module | Max workers | Source line |
|---|---|---|
| Student (university) | `2 * level` | BuildingModules.java:411 |
| Pupil (school) | `2 * level` | :406 |
| Researcher (university) | `level` | :421 |
| Barracks guards (knight, ranger, druid, marksman, huscarl) | `level` each | :550-562 |
| Archery trainees | `level` | :539 |
| Gatehouse knight / ranger | 2 each | :581, 584 |
| Cavalry (stable) | `level` | :566 |
| Marksman / Huscarl (guard tower) | 1 each | :576-578 |
| Guard tower itself | sized in `GuardBuildingModule` (not read) | |
| Residence/Tavern | citizens housed by level (`HomeBuildingModule`; not read) | |

**Foundry now:** `core/blueprint.rs:325` `workers(tier) = tier + 1` for every hut; `modules.rs:285` `max_workers` overrides tavern
(0), graveyard + netherworker (1), warehouse (`level` clamped). So a level 1 baker hires 2, a level 5 baker 6. MineColonies hires 1 at any
level. This is a *deliberate Foundry design* (more workers per level, row 30) but diverges from "1:1". **Owner decision:** keep `tier+1`
(Foundry's colony needs more throughput at 12-48 colonists), or use the table above (1 worker per hut except those listed)?

### 8b. Hiring

MineColonies: `WorkerBuildingModule` has a `HiringMode` (DEFAULT/AUTO/MANUAL: `ICommonBuilding` module `setHiringMode`), a "hire from
this building" window (`WindowHireWorker`, `WindowAssignCitizen`) listing citizens by job skill, a "forced hire" that takes a citizen
off their old job, and `canBeHired` per module (the student, researcher, etc. are hireable). Auto hiring picks the best-skilled
unemployed citizen.

Foundry: `modules.rs:455 assign`, `unassign`, `auto_hire` (hiring setting manual/auto), `hall::HutAct hire/fire`, `hut_page` rows 2-4.
`Colonist.hired`/`workplace` fields. Matches the common case. **Missing:** hire-from-another-hut ("forced"), a candidate list sorted by the
*primary + secondary skill pair* (MineColonies uses two skills per job; Foundry uses `c.skill(work)`), "can be hired" per module, and
vacancy notice on the hut icon.

### 8c. Settings

MineColonies `SettingsModule` per hut: `BoolSetting`, `IntSetting`, `StringSetting`, `BlockSetting` etc., from named keys in
`AbstractBuilding` (e.g. `BREEDING`, `USE_SHEARS`, ...) displayed by `SettingsModuleWindow`.
Foundry `modules.rs:112-166`: `SettingDef { key, options[] }`, ONLY cycling options: `enabled`, `hiring`, `recipes`, `catch`, `crop`,
`breed`, `stance`. Guards' `stance` (patrol/hold) approximates `GuardPatrolModeSetting` + `GuardFollowModeSetting` +
`GuardTaskSetting` (three settings in MineColonies: patrol / follow / task).

**Missing:** an int setting (e.g. min stock amount), a block/item-list setting (e.g. `ItemListModule` for fuel, compostable, sapling, ore,
flower: 5 lists at BuildingModules.java:73-102, 149), a per-hut recipe list (`CrafterRecipeSetting`, the `craft_settings` modules,
`RecipeSetting`), farm `crop` to a field list (`FarmFieldsModule`).

### 8d. Requests and delivery (the system the owner asked about)

**MineColonies request system** (`api/colony/requestsystem/` + `core/colony/requestsystem/`):

| Concept | Where |
|---|---|
| Request object | `request/IRequest` (id token, `RequestState`, requester, requested object, result, parent, children, deliveries) |
| Requestable payloads | `requestable/`: `Stack` (exact item), `StackList`, `Tool` (tool type + min/max level), `Food`, `Burnable`, `MinimumStack`, `RequestTag`, `crafting/PrivateCrafting`, `crafting/PublicCrafting`, `deliveryman/Delivery`, `deliveryman/Pickup` |
| States | `RequestState`: CREATED, REPORTED, ASSIGNING, ASSIGNED, IN_PROGRESS, RESOLVED, FOLLOWUP_IN_PROGRESS, COMPLETED, OVERRULED, CANCELLED, RECEIVED, FINALIZING, FAILED (13) |
| Requester | `requester/IRequester` (a building or citizen; has a location) |
| Resolver | `resolver/IRequestResolver`: `canResolveRequest`, `attemptResolveRequest` (returns child requests), `resolveRequest`, `onAssignedRequestBeingCancelled/Cancelled`, `getPriority` |
| Manager | `manager/IRequestManager` (colony-wide), data via `IDataStoreManager`, assigning via `AssigningStrategy` |

Resolver priorities (`api/util/constant/RSConstants.java:11-16`; the manager tries resolvers high to low):

| Resolver | Priority |
|---|---|
| `BuildingRequestResolver` (take from other huts' inventories) | 200 |
| `WarehouseRequestResolver` (take from a warehouse) | 150 |
| Crafting resolvers (`PrivateWorkerCrafting*`, `PublicWorkerCrafting*`: a crafter hut that knows the recipe) | 125 |
| default resolver | 100 |
| `StandardRetryingRequestResolver` (retry) | 50 (`MAX_RETRIES = 3`, `RETRY_DELAY = 1200` ticks) |
| `StandardPlayerRequestResolver` (the player is asked; the last resort) | 0 |
| `DeliveryRequestResolver`, `PickupRequestResolver`, `DeliverymenRequestResolver` | deliveryman resolvers for the `Delivery`/`Pickup` payloads |

Flow: a citizen or hut creates a request (e.g. 16 logs); the manager offers it to resolvers. `BuildingRequestResolver.attemptResolveForBuilding`
(core/.../resolvers/BuildingRequestResolver.java) checks other huts' inventories (`InventoryUtils.hasBuildingEnoughElseCount`), subtracts
`building.reservedStacksExcluding(request)`, and either resolves, or creates a *child request* for the remainder. When resolved, the
resolver adds deliveries and sets `RESOLVED`; a `Delivery` request is created for a **courier** (`DeliveryRequestResolver` requires a
warehouse) which carries stacks to the requester; after delivery the state goes RECEIVED/COMPLETED. Requests the colony cannot resolve
reach the player resolver (shown in the hut's request window and in the Request GUI; the player can fulfil from inventory or cancel).

**Foundry now** (`core/modules.rs`):
- `RequestBoard { items }` with `raise(from, kind, item, qty, reason, now)`, `fulfil(id, qty)`, `cancel`, `list(Scope)`, `claim(hauler, fits)`,
  `release(hauler)`, `snoozed`, `forget`, `prune`. Status: Open, Claimed(hauler), Fulfilled, Cancelled. `MAX_OPEN = 200`,
  `SNOOZE = 2400` ticks, `KEEP_CLOSED = 24000`.
- Sources: `RequestSource::Hut(wp)` or `Colonist(id)`. Kinds: Item, Tool, Food, Decor. Reason: Lacks, Wants(what), Note.
- `NEEDS` (`modules.rs:279-300`): 17 rows, e.g. cook needs wheat (4/level), smith iron_ingot + coal (4 each), craft oak_log 8, etc. A hut with an
  input below `per * tier` raises a request for the shortfall every 100 ticks (`EVERY`), checked against stockpiles (`tick()`).
- UI: `requests_page` (colony list), the hut page's row 5; left-click = hand in from the *stockpile?* (`screens.rs:408` calls
  `board.fulfil(id, u32::MAX, now)` directly: it marks fulfilled without moving items, i.e. it is a manual acknowledge, not a delivery).
- Delivery by haulers: `RequestBoard::claim` exists, **no code outside `modules.rs`/its tests calls it** (grep for `board.claim` and
  `board.raise` outside modules.rs returned only the tests). So haulers do not deliver board requests. The existing logistics are the
  older stock-target `wants` (`Camp::wants`) and courier job between sites (rows 40).

**Missing (large):**
1. Delivery loop: a hauler/courier claims a request, takes items from a stockpile (or other hut's chest), walks to the hut, deposits,
   marks `Fulfilled` only when the items actually arrive. Needs jobs (`core/jobs.rs`), Camp reserved stock, and the engine container API.
2. Resolver chain: warehouse stock (priority 150), another hut's spare items (200), crafting at a crafter hut that "knows" the recipe (125),
   retry (50, 3 x 1200 ticks), then the player (0). Foundry has only "stockpile or player".
3. Child requests (dependency): an unmet request spawns child requests (a baker needs bread dough needs wheat); `IRequest.children`, `parent`.
4. Request tags and typed payloads (`Tool` with a min tool level, `Food`, `Burnable`, `StackList`, `RequestTag`) rather than a single item id string.
5. Builder bills as requests (builders request each missing bill item through the system). Foundry's builders read the stockpile directly.
6. Min-stock module (`MinimumStockModule`, `MIN_STOCK`) = Foundry's `Camp::wants` targets, partly there.
7. Tests for the full life-cycle (raise, claim, deliver, partial delivery, hauler death, hut destroyed, restart of the game).
8. FEATURES row for H2 (none exists; add Partial with the evidence above).

### 8e. Research tree (MineColonies' data)

MineColonies has **no research JSON files in the repo**. They are generated at datagen from
`core/generation/defaults/DefaultResearchProvider.java` (2044 lines) via `api/research/AbstractResearchProvider.java`. A copy can be
done by transcribing that class's calls (or by running its datagen; the generated `data/minecolonies/researches/**.json` is not checked in).

Structure (all from `DefaultResearchProvider.java`):
- **Branches** (lines 54-60): `civilian` (sort 50), `combat` (100), `technology` (150), `unlockable` (200, hidden, time multiplier 0, type
  `UNLOCKABLES`). Branch time multiplier 1.0 for the first three.
- **217 `new Research(...)` nodes**: civilian 68 (lines 217-777), combat 68 (778-1334), technology 77 (1335-1996), unlockables 4 (1997-2044).
- **106 `new ResearchEffect(...)`** definitions (lines ~63-203): each has an id, a translated name and `setLevels(double[])`. Examples:
  `ARCHER_ARMOR {0.05,0.1,0.25,0.5,1}`, `ARCHER_DAMAGE {0.5,1,1.5,2,4}`, `BLOCK_BREAK_SPEED` / `BLOCK_PLACE_SPEED {0.1,0.25,0.5,1,2}`,
  `CITIZEN_CAP {CITIZEN_LIMIT_DEFAULT, OUTPOST, HAMLET, VILLAGE, MAX}`, `CITIZEN_INV_SLOTS {9,18,27}`, `FARMING {0.1,0.25,0.5,0.75,2}`,
  `GROWTH {0.05,0.1,0.25,0.5,1}`, `HAPPINESS {0.05,0.1,0.15,0.2,0.5}`, `HEALTH_BOOST {2,4,6,8,10,20}`, `LEVELING {0.05,0.1,0.25,0.5,1}`,
  `MORE_ORES {0.1,0.25,0.5,1,2}`, `REGENERATION {0.1,0.25,0.5,1,2}`, `SATURATION {0.1,0.15,0.2,0.25,0.3}`, `TEACHING`, `TOOL_DURABILITY
  {0.05,0.1,0.25,0.5,0.9}`, `WALKING {0.05,...,0.25}`, `WORK_LONGER {1,2}`; unlock effects with no levels (`RAILS`, `VINES`,
  `WORKING_IN_RAIN`, `SOFT_SHOES`, `RECIPE_MODE`, `BUILDER_MODE`, plantation unlocks, sifter meshes); **building unlock effects**
  (`ModBuildings.<x>.get().getBuildingBlock()`, levels `{5}`), e.g. stonemason, stone smeltery ("Brick Yard"), nether worker, alchemist, stable,
  hospital, etc., generated per hut block.
- **A node** (`Research` builder, `AbstractResearchProvider.java:265-536`): id `minecolonies:<branch>/<name>`, branch, `setParentResearch`,
  `setTranslatedName`, `setTranslatedSubtitle`, `setIcon`, `setSortOrder`, `setOnlyChild`, `setNoReset`, `setAutostart`, `setInstant`,
  `setHidden`, `addBuildingRequirement(building id, level)`, `addResearchRequirement(id)`, `addItemCost(item|list|tag, count)`,
  `addEffect(effect id, level)`.
- Typical shape (civilian regeneration chain, lines 220-255): `stamina` (cost 1 carrot, effect: unlocks hospital) -> `bandaid` (needs
  library level 2, 1 golden carrot, REGENERATION 1) -> `healingcream` (library 3, 8 golden carrots, REGENERATION 2) -> `bandages` (library 4,
  16, REGENERATION 3) -> `compress` (library 5, 32, REGENERATION 4) -> `cast` (64 golden carrots, REGENERATION 5). Cost rises 1, 8, 16, 32, 64.
- **Time:** `ResearchConstants.BASE_RESEARCH_TIME = 60*60/25/2 = 72` progress units; branch time =
  `72 * branchMultiplier * 2^(depth-1)` (`GlobalResearchBranch.java:85`), "hours" shown = `time * 25 / 3600` (so depth 1 = 0.5 hour, depth 2 =
  1 hour, depth 3 = 2 hours, depth 6 = 16 hours). Progress advances `research.research()` once per colony tick of the **university** hut
  (`BuildingUniversity.onColonyTick`, `core/colony/buildings/workerbuildings/BuildingUniversity.java:130-156`): for each research in progress, up to
  one per assigned researcher (`module.getAssignedCitizen().size()`); i.e. **researchers at the university = parallel researches in progress**.
  University researcher count = building level (`BuildingModules.java:421`). Completion applies effects to all citizens
  (`citizen.applyResearchEffects()`) and may autostart the next.
- **Gates:** requirements are building levels (above) or other researches; costs are items. Research creative-completion is a config
  (`researchCreativeCompletion`).

**Foundry now** (`core/modules.rs:496-596`, `core/camp.rs:448`): 8 topics with a points cost (Masonry 40, Metallurgy 60, Husbandry 40,
Medicine 50, Logistics 40, Tactics 50, Community 80, Township 160) and an effect text; `TREE` of 8 `Node`s with `requires`,
`opens` (building ids), a level gate (Masonry: tier 3), and `university: bool` (needs a staffed university). `study_blocked`, `can_study`,
`steer`, `study_gain = base + university level`, `gate(building, level)` enforced at order time (`camp.rs:954`, `hall.rs:255`).
Points come from colonists researching (`camp.rs:2007`). `research_page` shows it.

**Missing (very large; this is the biggest gap in the theme):**
- 217 nodes in 4 branches vs 8 flat topics, no per-node item costs, no depth-based time, no parallel researches limited by researchers.
- 106 effects with leveled strengths (cap, speed, damage, armour, happiness, regeneration, XP, tool durability, ...) applied to all colonists.
  Foundry's topics have 1-line effects.
- Building unlocks per hut (Foundry's `opens` list covers 20-odd huts across 8 topics; MineColonies unlocks per-hut effects with individual nodes).
- A tree UI: `WindowResearchTree` (branches, parent/child lines, icons `resources/assets/minecolonies/textures/icons/research/*.png`, cost popup).
  Foundry's `research_page` is one chest page, 8 icons.
- Research costs paid in items; Foundry's cost is "points".
- **Owner decision:** how to take the data: (a) transcribe all 217 + 106 into a `research.json` data file via a script reading
  `DefaultResearchProvider.java` (the plan's default, GPL-compatible; needs a parser or an hour of datagen run) and make the effects real
  where Foundry has the system, mark the rest "not available" (guard stats need Foundry's combat; plantations need plantation fields);
  (b) a trimmed tree of about 30 nodes that map to Foundry systems today.

---

## 9. W1 Abandoned colonies

**MineColonies:**
- World-gen: custom structure type `core/structures/EmptyColonyStructure.java` (jigsaw-like: `start_pool`, `start_jigsaw_name`, `size` 0-10,
  `start_height`, `project_start_to_heightmap`, `max_distance_from_center` 1-128, `allow_cave`). Registered in
  `core/structures/MineColoniesStructures.java`. Data in `resources/data/minecolonies/worldgen/*` (imported by Foundry).
- Stories: `core/event/ColonyStoryListener.java` (`abandoned_name`, `abandoned` story types) loads names and stories per biome tag from
  `data/minecolonies/colony/` (datagen: `core/generation/defaults/DefaultStoriesProvider.java`, e.g. wet/plains names `Clearwater`, `Riverdale`,
  `Lakeside`, `Brookside`, `Willow Creek`, `Serenity Springs`; cold: `Silvervale`, `Frostfield`, `Misty Hollow`, `Frostwood`; desert:
  `Goldenridge`, `Ashford`). Used to name a structure's town hall and write signs/books.
- Colony abandonment: `core/colony/permissions/Permissions.java` has `fullyAbandoned` (all permissions open to anyone when the owner is
  gone: `checkFullyAbandoned`, `setOwnerAbandoned`, `TAG_FULLY_ABANDONED`), and `ColonyPackageManager` counts `lastContactInHours`;
  `ColonyManager.getColoniesAbandonedSince(hours)` selects colonies for the "abandoned" list. A reactivate window
  (`WindowTownHallColonyReactivate`) lets a player take over a colony after the owner has been inactive; delete window for abandoned ones.

**Foundry now:** the worldgen data import (`tools/import_worldgen.py`, 16 structures, 5 structure sets, 47 pools, 38 processor lists,
20 biome tags, 326 templates). Claim by use: `engine/townhall.rs:215-231` (a town hall with no owner is founded by the user, same rules as
placing one). `core/claims.rs` `founding` and `MAX_SITES`.

**Missing:**
- PC checks (`/locate structure`, `/place structure`, actual natural generation frequency), not run.
- Story names and signs per biome (the `colony/` story json is in `resources/data/minecolonies/colony/` as a directory; I listed it,
  files not enumerated). Foundry's abandoned town hall says "belongs to" with no name (plan note); naming it from the biome-tag story list would be 1:1.
- Abandonment of **player** colonies after inactivity (`lastContactInHours`) and a take-over rule (MineColonies: `fullyAbandoned` lets anyone act
  there; reactivation window). Foundry has no inactivity timer. **Owner decision** whether wanted; it matters for servers.
- The raider side of the abandoned structures (barbarian/amazon/desert camps, pirate ships, spawners as vanilla mobs) is imported as data
  only; raids on colonies (`enablecolonyraids`, config `averagenumberofnightsbetweenraids 14`, `minimumnumberofnightsbetweenraids 10`,
  `maxRaiders 80`, `raidersbreakblocks`) are outside theme A.

---

## 10. RM4 Decor by request: request board UI and flow

**MineColonies:** nothing for decor. The request system asks for items; wants-style requests don't exist. RM4 is Foundry's own (the colony sim-inspired,
plan row RM4: "nothing auto-placed: colonists ASK ... shown in the colony requests / town hall screen and as a chat line; the player fulfils
it; fulfilled requests give a small mood bump").

**Foundry now:**
- Board accepts `RequestKind::Decor` with `Reason::Wants(what)` from `RequestSource::Colonist(id)` (`modules.rs:35-44, 66-84`);
  unit test `decor_requests_from_a_colonist_use_the_same_board` (`modules_tests.rs:58`).
- `requests_page` shows them with an icon (`screens.rs:547 request_icon`) and the asker line (`asker`, 533); click = hand in, right click = withdraw.
- `core/sculpture.rs` (RM5) makes sculptures; `core/beauty.rs` (RM3) gives beauty values; `core/rooms.rs` (RM1) room stats and roles.

**Missing (nothing wires RM4 together):**
1. **Trigger:** no code calls `board.raise` with `Decor`/`Wants` (grep: only tests). A rule is needed: a colonist asks when their bedroom /
   dining / rec room impressiveness (RM1 stats, `rooms.rs`) is below a threshold, or they want an upgrade (better bed, carpet, plant pot,
   sculpture). Needs RM2's impressiveness table (FEATURES 69, Todo) for thresholds. Add per-colonist cooldown so asks don't spam (reuse
   `SNOOZE`) and a cap per colonist.
2. **Chat line** when raised ("Ada wants a sculpture in her bedroom").
3. **Fulfil flow:** "gives the item, or orders an artist/builder to make and place it". Today left click only *marks fulfilled*; it moves nothing.
   Flow needed: (a) player holds the item and clicks, board takes it from the player and a colonist places it (or the player places it
   themselves and the next room scan sees it, then the request closes by checking the room's contents, which is more robust); (b) an "order it made"
   button creating a sculpt/craft job (RM5 `/foundry sculpt`, `Work::Art` Decorate jobs in `core/chores.rs:270`) and a place job.
4. **Mood bump on fulfil:** none (no thought entry). Add via `mind.rs`/mood API a "got what I wanted" thought, +small, decays.
5. **Board visibility:** the request list shows on `Screen::Requests`, but no town hall overview badge (open request count) and no Jade line for
   a colonist's open ask. Decide the surface (**owner decision**: town hall page only or also a floating icon over the colonist like
   MineColonies' interaction bubbles; those exist in MineColonies as `WindowInteraction` + citizen interaction icons: `core/client/gui/WindowInteraction.java`).
6. **Close on its own:** if the room later changes so the need is gone (the colonist moved, sculpture placed by someone else), the request
   should cancel itself on the next rescan (`sync_requests` does this for hut asks; add the same for colonist asks).
7. Tests: trigger thresholds, no re-ask while snoozed, fulfil by detecting the placed block, cancel on room change, save/load of the board.

---

## 11. Owner decisions in one list

1. Worker counts: Foundry `tier+1` per hut (current) or MineColonies' 1 per hut except the table in 8a?
2. Styles: import the H1 huts into all 22 other styles (size ~ +100 MB), a curated few, or optional data packs?
3. Stable: palette-map a stable from another style into medievaloak, or fall back to a style that has one?
4. Fisher: fishing rod as the tool and vanilla fishing loot, or keep string + four fixed fish?
5. Research: full 217-node/106-effect transcription with item costs, or a trimmed ~30-node tree tied to Foundry systems?
6. Permissions: stay at owner + members, or MineColonies' ranks and per-action flags?
7. Colony abandonment by inactivity and take-over: wanted or not?
8. RM4: threshold source (needs RM2's table), floating ask icon vs town hall page only, how items are handed over.
9. Colony distance rules: adopt `minColonyDistance 8` / `initialColonySize 4` chunks?
10. Mod-machine blocks (row 35): decoration only, or give them a job role?

## 12. What I did not read

I did not read the builder AI (`EntityAIStructureBuilder`) beyond the stage enum, the fisher AI, `GuardBuildingModule` worker formulas,
`Permissions` action flags, the colony stories data files, or Foundry's `camp.rs` builder ordering. Statements about them are marked as such.
No code was run; every number above is read from the cited file.
