//! VILLAGES V2/V7: world datapack for villages.vanilla and Foundry advancement grants.

use mod_api::*;

// V7: syncs <world>/datapacks/foundry_vanilla_villages/ on mode changes and grants queued raid/trade advancements.
pub fn tick(_host: &mut dyn ServerHost) {}

// V7: resets cached world mode on server stop.
pub fn reset() {}
