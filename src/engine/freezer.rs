//! TS3-icebox adapter: `/foundry icebox`. The ice pass, the requests and the chat notices run in
//! `core::icebox` (notices go through the camp's note queue); the block itself is declared in data
//! (`data/foundry_settlements/sunrise/block/ice_box.json`, template `minecraft:barrel`).

use crate::core::camp::Camp;
use crate::core::icebox;
use crate::core::World;
use mod_api::{BlockEntityTypeAddBlocksEvent, BlockEntityTypeKey, BlockKey, Registrar};
use std::sync::OnceLock;

/// The ice box block's key and the barrel's block entity type, kept from `register` for the validity hook.
static KEYS: OnceLock<([BlockKey; 3], BlockEntityTypeKey)> = OnceLock::new();

/// Keeps the keys the validity hook needs. The block is declared on the barrel template (data), but a data
/// block gets no block entity until its type accepts it: without this the ice box was a plain block with no
/// inventory (`item replace block` answered "not a container", and the box did not open).
pub fn register(r: &mut dyn Registrar) {
    let ice_box = r.block_key(icebox::ICE_BOX);
    let electric_freezer = r.block_key(crate::core::power_machines::ELECTRIC_FREEZER);
    let electric_furnace = r.block_key(crate::core::power_machines::ELECTRIC_FURNACE);
    let barrel = r.block_entity_type_key("minecraft:barrel");
    let _ = KEYS.set(([ice_box, electric_freezer, electric_furnace], barrel));
}

/// `Hooks::block_entity_type_add_blocks`: the ice box is a valid block of the vanilla barrel entity type, so the
/// barrel's entity (27 slots, the barrel screen, saved items) is created for it, as for a vanilla barrel.
pub fn add_blocks(event: &mut BlockEntityTypeAddBlocksEvent<'_>) {
    if let Some((blocks, barrel)) = KEYS.get() {
        event.modify(*barrel, blocks);
    }
}

/// One line per ice box: position, state, ice burning, ice held, internal temperature; then the
/// freezer rooms' containers.
pub fn report(camp: &Camp, w: &dyn World) -> Vec<String> {
    let mut lines = Vec::new();
    for b in &camp.freezer.boxes {
        let held = w.container(b.pos);
        let ambient = camp.container_temp(w, b.pos).unwrap_or(15.0);
        match &held {
            Some(h) => lines.push(format!("{} (ice {:.1} days)", icebox::report_line(b, h, ambient), b.days_left(h))),
            None => lines.push(format!("({} {} {}) no container here (SDK gate I0: the block has no inventory)", b.pos[0], b.pos[1], b.pos[2])),
        }
    }
    let rooms: Vec<String> = camp.rt.stockpiles.iter().filter(|p| camp.is_freezer(**p) && !camp.is_icebox(**p)).map(|p| format!("({} {} {})", p[0], p[1], p[2])).collect();
    if !rooms.is_empty() {
        lines.push(format!("freezer-room containers: {}", rooms.join(", ")));
    }
    if lines.is_empty() {
        lines.push("no ice boxes in the camp".to_owned());
    }
    lines
}
