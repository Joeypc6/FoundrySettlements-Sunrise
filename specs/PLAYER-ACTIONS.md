# Player actions: colonist audit

Code audit of 2026-12-24. "Done" means a colonist task covers the behaviour in code; it does not mean it was seen in the game.

| Player action | Status | Evidence in current code |
| --- | --- | --- |
| Hold the item being used | Done | `engine/world.rs::keep_hands`; `engine/citizens.rs::animate` raises the holding arm |
| Swing while mining, chopping and fighting; use pose while eating and drawing a bow | Done | `engine/citizens.rs` swings on a running break or attack task; `engine/world.rs` sends the eat cue; `engine/action_poses.rs::bow_draw_cue` |
| Show worn armour and receive its protection | Done | `engine/citizens.rs` draws it; `core/body_armour.rs::armour_roll` |
| Sneak, sprint, swim | Done | `engine/pathing.rs::walk_with_caution` (cautious, swimming, sprint); `core/pathing.rs::Grid::step` leaves water onto a bank |
| Climb ladders and vines | Done | `core/pathing.rs::Grid::climbable` |
| Break and place any block with the right tool and speed | Partly (#522) | `core/work.rs::add_block_order`, `core/dig_time.rs`; other block jobs are still job specific |
| Craft at a crafting table and stonecutter | Done | `core/craft_orders.rs`, `core/craft_permission.rs::Station` |
| Furnace, smoker, blast furnace | Done | `core/furnace_orders.rs` (`/foundry smelt`), `core/work.rs::plan_smithing`, `core/camp.rs::plan_cooking` |
| Loom | Done | `core/loom_orders.rs` |
| Smithing table and anvil | Done | `core/smith_orders.rs` |
| Brewing stand and enchanting table | Done | `core/arcana_orders.rs` |
| Mine, chop, farm, fish, shear, breed | Done | `core/work.rs::stage_profession`, `core/camp.rs::plan_farms`, `core/chores.rs` |
| Milk animals | Done | `interact` products in `data/foundry_settlements/data_maps/entity_type/animal.json`, gathered by a `Gather` job |
| Doors, gates, trapdoors, buttons and levers | Done | `core/pathing.rs::Walker::drive`, `engine/pathing.rs::set_open`, `engine/iron_doors.rs` |
| Chests and barrels | Done | `core/jobs.rs::Action::{Take,Put}`; lids move while a colonist uses them |
| Pick up and drop item entities | Done | route pickup, and Drop or Hand over on the inventory page |
| Eat any food; sleep in beds | Done | `core/camp.rs` eat and sleep actions, modded food included |
| Melee with crits, shield blocking | Done | `core/shield_camp.rs`, `engine/world.rs::attack` |
| Bows, crossbows, switching weapons | Done | `core/ranged.rs::Camp::shoot_stage` stows the ranged weapon for melee up close |
| Boats and minecarts | Done | `core/vehicle.rs`, `engine/vehicle_stock.rs` |
| Horses | Done | `core/animals/horse.rs`, `engine/animals/horse.rs` (opt-in rule) |
| Trade with villagers and wandering traders | Done | `core/village_trade.rs` |
| Throw potions, use totems | Done | `/foundry potion`; `core/camp.rs::protect_with_totem` |
| Use ender pearls (the issue says maybe) | Not built | no pearl task |

Game proofs: `tests/pc/actions-337.ps1` (lids, villager trade, modded food) and `tests/pc/legs-hands-583.ps1` (legs and swimming).
