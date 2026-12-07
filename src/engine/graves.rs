//! The engine side of corpses and graves: what a body wears and holds, the gravestone's epitaph and its text.

use super::lang;
use super::state::{self, Cargo};
use crate::core::camp::Camp;
use crate::core::corpses::{self, Gear};
use crate::core::{Pos, Slot};
use crate::line;
use mod_api::*;
use std::collections::HashMap;

/// Mixed into the dead colonist's UUID: the cargo key under which its corpse keeps its stacks.
const GEAR_KEY: u128 = 0x666f_756e_6472_795f_636f_7270_7365_0000;

/// Mixed into the colonist's UUID: the base cargo key of what an infected colonist wore (one entry per slot, in the low bits).
const INFECTED_KEY: u128 = 0x666f_756e_6472_795f_696e_6665_6374_0000;

const SLOTS: [(Slot, EquipmentSlot); 6] = [
    (Slot::Head, EquipmentSlot::Head),
    (Slot::Chest, EquipmentSlot::Chest),
    (Slot::Legs, EquipmentSlot::Legs),
    (Slot::Feet, EquipmentSlot::Feet),
    (Slot::MainHand, EquipmentSlot::MainHand),
    (Slot::OffHand, EquipmentSlot::OffHand),
];

/// Keeps what an infected colonist wore and held in `cargo` (untainted, one entry per slot) and returns the base key
/// for [`unstow`]; `None` when there was nothing.
pub fn stow(cargo: &mut HashMap<u128, Cargo>, uuid: u128, gear: Vec<(Slot, ItemStack)>) -> Option<u128> {
    let base = (uuid ^ INFECTED_KEY) & !0xF;
    let mut any = false;
    for (slot, stack) in gear {
        cargo.entry(base | slot as u128).or_default().add(stack);
        any = true;
    }
    any.then_some(base)
}

/// Takes back what [`stow`] kept under `base`, with the slot each piece was in.
pub fn unstow(cargo: &mut HashMap<u128, Cargo>, base: u128) -> Vec<(Slot, ItemStack)> {
    let mut out = Vec::new();
    for (slot, _) in SLOTS {
        if let Some(kept) = cargo.remove(&(base | slot as u128)) {
            out.extend(kept.stacks.into_iter().map(|s| (slot, s)));
        }
    }
    out
}

/// Puts `gear` back on `entity`, each piece in its slot.
pub fn wear(host: &mut dyn ServerHost, entity: EntityRef, gear: Vec<(Slot, ItemStack)>) {
    let Some(living) = host.living(entity) else { return };
    for (slot, stack) in gear {
        let Some((_, e)) = SLOTS.iter().find(|(s, _)| *s == slot) else { continue };
        if let Err(err) = living.set_equipment(host, *e, Some(stack)) {
            log::warn!("Foundry Settlements: a cured colonist's {slot:?} gear could not be put back: {err:?}");
        }
    }
}

/// What `entity` wears and holds (read-only, so it is safe inside the death hook).
pub fn equipment(host: &mut dyn ServerHost, entity: EntityRef) -> Vec<(Slot, ItemStack)> {
    let Some(living) = host.living(entity) else { return Vec::new() };
    let host: &dyn Host = &*host;
    SLOTS.iter().filter_map(|(slot, e)| living.with_equipment(host, *e, |v| v.project()).flatten().map(|s| (*slot, s))).collect()
}

/// Puts `gear` on the corpse `body` of `camp`: the camp lists it, the returned stacks are kept under
/// the returned cargo key. Tainted apparel is named so, as the garments are.
pub fn lay_out(host: &mut dyn ServerHost, camp: &mut Camp, body: u32, uuid: u128, gear: Vec<(Slot, ItemStack)>) -> (u128, Cargo) {
    let key = uuid ^ GEAR_KEY;
    let mut listed = Vec::new();
    let mut cargo = Cargo::default();
    for (slot, mut stack) in gear {
        let Some(id) = stack.item().id(&*host).map(str::to_owned) else { continue };
        let g = Gear::from_slot(&id, slot);
        if g.tainted {
            let name = id.rsplit(':').next().unwrap_or(&id).replace('_', " ");
            let _ = stack.set_custom_name(&*host, Some(&Text::literal(format!("tainted {name}"))));
            stack = super::stack_quality::with_taint(&*host, stack);
        }
        listed.push(g);
        cargo.stacks.push(stack);
    }
    if !listed.is_empty() {
        camp.set_corpse_gear(body, key, listed);
    }
    (key, cargo)
}

/// A right-click on a grave tells the player who lies there. Only a message: when the state is held it
/// is skipped.
pub fn read_epitaph(host: &mut dyn ServerHost, player: u128, pos: Pos) {
    let Some(p) = host.player(player) else { return };
    let Some(level) = p.level(&*host) else { return };
    let grave = level.block_state(&*host, pos).is_some_and(|s| matches!(s.block().id(&*host), Some(corpses::NAMED_GRAVE | corpses::GRAVE)));
    if !grave {
        return;
    }
    if let Some(Some(text)) = state::try_with_state(|state| epitaph(state, pos)) {
        let _ = p.action_bar(host, lang::text(&text));
    }
}

/// "Here lies <name>, died on day <n>" for the grave at `pos`.
pub fn epitaph(state: &state::State, pos: Pos) -> Option<crate::core::Line> {
    let burial = state.camps.iter().find_map(|c| c.burial_at(pos))?;
    let [name, day] = burial.epitaph();
    Some(crate::line!("message.foundry_settlements.grave_epitaph", "%s. %s", name, day))
}

/// The recessed plate on the stone's front (north before turning), in blocks: width, height, centre height, depth.
const PLATE: [f32; 4] = [10.0 / 16.0, 5.0 / 16.0, 17.5 / 16.0, 8.0 / 16.0];

/// What the gravestone's block entity holds.
pub fn stone_data(name: &str, day: u64) -> Compound {
    Compound::from([(JavaString::from("name"), Tag::String(JavaString::from(name))), (JavaString::from("day"), Tag::Long(day as i64))])
}

pub fn stone_of(data: &Compound) -> Option<(String, u64)> {
    let (Some(Tag::String(name)), Some(Tag::Long(day))) = (data.get(&JavaString::from("name")), data.get(&JavaString::from("day"))) else { return None };
    Some((name.to_string_lossy(), (*day).max(0) as u64))
}

/// Writes the name and day of death on the gravestone just laid at `pos`.
pub fn inscribe(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, name: &str, day: u64) {
    let written = host.block_entity(level, pos).map(|e| e.merge_data(host, stone_data(name, day)));
    if !matches!(written, Some(Ok(_))) {
        log::warn!("foundry: gravestone text at {pos:?}: {written:?}");
    }
}

/// The stone's block entity: the client gets the text and draws it on the plate (touches no state).
pub struct Stone;

#[mod_api::sunrise_part]
impl BlockPart for Stone {}

#[mod_api::sunrise_part]
impl BlockEntityPart for Stone {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        stone_of(event.entity.nbt()).map(|(name, day)| stone_data(&name, day))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some((name, day)) = stone_of(event.entity.nbt()) else { return };
        let facing = host.block_states().metadata().and_then(|meta| event.state.property(&*meta, "facing").ok().flatten().map(|v| v.to_string()));
        let turn = match facing.as_deref() {
            Some("east") => 90.0,
            Some("south") => 180.0,
            Some("west") => 270.0,
            _ => 0.0,
        };
        let draw = &mut *event.draw;
        let lines = [Text::literal(name), lang::text(&line!("ui.foundry_settlements.grave_day", "Day %s", day))];
        let widest = lines.iter().map(|l| draw.text_width(l)).fold(1.0, f32::max);
        // Two 10-pixel lines fill the plate's height; a long name shrinks both to fit its width.
        let scale = (PLATE[1] / 20.0).min(PLATE[0] * 0.95 / widest);
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], -turn, [0.5; 3]);
        draw.translate([0.5, PLATE[2], PLATE[3] - 0.003]);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
        draw.scale([scale, -scale, scale]);
        for (k, line) in lines.iter().enumerate() {
            let width = draw.text_width(line);
            if let Err(e) = draw.text(line, [-width / 2.0, 10.0 * k as f32 - 9.0], 0x202020, false, None) {
                log::debug!("foundry: gravestone text: {e:?}");
            }
        }
        draw.pop();
    }
}

pub fn register(r: &mut dyn Registrar) {
    let kind = r.block_entity_type("named_grave").blocks(&["named_grave"]).build();
    if let Err(e) = r.block_entity_part(&kind, Stone) {
        log::warn!("foundry: gravestone block entity: {e:?}");
    }
}
