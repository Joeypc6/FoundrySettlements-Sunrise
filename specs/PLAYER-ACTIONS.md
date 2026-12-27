# Player actions: colonist audit

Code audit of 2026-12-24. "Done" means a colonist task covers the behaviour in code; it does not mean it was seen in the game.

| Player action | Status | Evidence in current code |
| --- | --- | --- |
| Hold the item being used | Done | `engine/world.rs::keep_hands`; `engine/citizens.rs::animate` raises the holding arm |
| Swing while mining, chopping and fighting; use pose while eating and drawing a bow | Done | `engine/citizens.rs` swings on a running break or attack task; `engine/world.rs` sends the eat cue; `engine/action_poses.rs::bow_draw_cue` |
| Show worn armour and receive its protection | Done | `engine/citizens.rs` draws it; `core/body_armour.rs::armour_roll` |
| Sneak, sprint, swim | Done | `engine/pathing.rs::walk_with_caution` (crouches and goes slower beside a drop past the safe fall, or lava, fire or deep water below; not when fleeing, fighting, drafted, swimming, climbing or riding, nor builders at their building, escaping prisoners or downed colonists); sprint and swimming there too; `core/pathing.rs::Grid::step` leaves water onto a bank |
| Climb ladders and vines | Done | `core/pathing.rs::Grid::climbable` |
| Break and place any block with the right tool and speed | Done (#522) | `/foundry order break` and `place`; `core/work.rs::add_block_order`, `core/dig_time.rs` |
| Craft at a crafting table and stonecutter | Done | `core/craft_orders.rs`, `core/craft_permission.rs::Station`; a plain station is looked for within 16 blocks of the camp centre |
| Furnace, smoker, blast furnace | Done | `core/furnace_orders.rs` (`/foundry smelt`), `core/work.rs::plan_smithing`, `core/camp.rs::plan_cooking` |
| Loom | Done | `core/loom_orders.rs` |
| Smithing table and anvil | Done | `core/smith_orders.rs` |
| Brewing stand and enchanting table | Done | `core/arcana_orders.rs` |
| Mine, chop, farm, fish, shear, breed | Done | `core/work.rs::stage_profession`, `core/camp.rs::plan_farms`, `core/chores.rs` |
| Milk animals | Done | `interact` products in `data/foundry_settlements/data_maps/entity_type/animal.json`, gathered by a `Gather` job |
| Doors, gates, trapdoors, buttons and levers | Done | `core/pathing.rs::Walker::drive`, `engine/pathing.rs::set_open`, `engine/iron_doors.rs` |
| Chests and barrels | Done | `core/jobs.rs::Action::{Take,Put}`; barrel lids move while a colonist uses them (`engine/lids.rs`), chest and shulker lids do not: Sunrise 206002f7 never sends a mod's block event for them |
| Pick up and drop item entities | Done | route pickup, and Drop or Hand over on the inventory page |
| Eat any food; sleep in beds | Done | `core/camp.rs` eat and sleep actions, modded food included |
| Melee with crits, shield blocking | Done | `core/shield_camp.rs`, `engine/world.rs::attack` |
| Bows, crossbows, switching weapons | Done | `core/ranged.rs::Camp::shoot_stage` stows the ranged weapon for melee up close |
| Boats and minecarts | Done | `core/vehicle.rs`, `engine/vehicle_stock.rs` |
| Horses | Done | `core/animals/horse.rs`, `engine/animals/horse.rs` (opt-in rule) |
| Trade with villagers and wandering traders | Done | `core/village_trade.rs` |
| Throw potions, use totems | Done, but see the splash gap | `/foundry potion`; `core/camp.rs::protect_with_totem`. A splash potion affects no colonist on Sunrise 206002f7 (its splash passes over every mod mob); a lingering one does |
| Use ender pearls (the issue says maybe) | Not built | no pearl task |

Game proofs (patched engine 206002f7):

- `tests/pc/actions-337.ps1`: lids, villager trade, modded food (with `FOUNDRY_MODDED_FOOD`, run t-actions-food3); `FOUNDRY_PART=moves`: crouching on a bridge, ladder, doors, button, lever, gate, horse, boat; `FOUNDRY_PART=deeds`: shield, crossbow, eating, potions, totem, breeding.
- `tests/pc/tools-522.ps1`: block orders.
- `tests/pc/legs-hands-583.ps1`: sprint, limping, swimming (s-legs-1).
- `tests/pc/actions-stations-337.ps1`: the nine crafting stations (s-stations-4).
- `tests/pc/actions-rest-337.ps1`: trapdoor, vines, minecart, worn armour, bow, crossbow to sword and back, crit, Drop, Hand over, barrel (s-rest-15).

Sheets `docs/evidence/337-*.jpg`, result lines `docs/evidence/337-runs.txt`. No script can see swing and use poses or hear sounds: a person has to check those in a running client.
