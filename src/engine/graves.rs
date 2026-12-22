//! The engine side of corpses and graves: what a body wears and holds, the gravestone's epitaph and its text.

use super::lang;
use super::state::{self, Cargo};
use crate::core::camp::Camp;
use crate::core::corpses::{self, Gear};
use crate::core::taint::Penalties;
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

/// Puts `gear` and the `pack` on the corpse `body` of `camp`: the camp lists the gear, the returned stacks (gear
/// first) are kept under the returned cargo key. Equipment and tools, pack ones too, are tainted.
pub fn lay_out(host: &mut dyn ServerHost, camp: &mut Camp, body: u32, uuid: u128, gear: Vec<(Slot, ItemStack)>, pack: Vec<ItemStack>, penalties: Penalties) -> (u128, Cargo) {
    let owner = camp.corpses.iter().find(|c| c.id == body).map(|c| c.name.clone()).unwrap_or_default();
    let key = uuid ^ GEAR_KEY;
    let mut listed = Vec::new();
    let mut cargo = Cargo::default();
    for (slot, mut stack) in gear {
        let Some(id) = stack.item().id(&*host).map(str::to_owned) else { continue };
        let mut g = Gear::from_slot(&id, slot);
        g.tainted = super::taint::kinds(&*host, &stack).any();
        stack = super::taint::apply(&*host, stack, &owner, penalties);
        listed.push(g);
        cargo.stacks.push(stack);
    }
    cargo.stacks.extend(pack.into_iter().map(|s| super::taint::apply(&*host, s, &owner, penalties)));
    if !cargo.stacks.is_empty() {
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

pub fn open_corpse(host: &mut dyn ServerHost, event: &RightClickBlockEvent<'_>) -> Flow {
    if event.click.hand != Hand::Main || event.click.stack.is_some_and(|stack| stack.count() > 0) { return Flow::Continue; }
    let Some(player) = host.player(event.click.player) else { return Flow::Continue };
    let Some(body) = player.body(&*host) else { return Flow::Continue };
    if body.entity().is_crouching(&*host).unwrap_or(false) || body.entity().is_shift_key_down(&*host).unwrap_or(false) { return Flow::Continue; }
    let Some(level) = player.level(&*host) else { return Flow::Continue };
    let pos = event.click.pos;
    if !level.block_state(&*host, pos).is_some_and(|s| s.block().id(&*host) == Some(corpses::BLOCK)) { return Flow::Continue; }
    let target = state::try_with_state(|state| state.camps.iter().find_map(|camp| {
        let corpse = camp.corpse_at(pos)?;
        camp.admits(player.uuid()).then(|| ((camp.owner, camp.name.clone()), corpse.id))
    })).flatten();
    let Some((camp, corpse)) = target else { return Flow::Continue };
    let _ = super::screens::open_in(host, player, camp, crate::core::screens::Screen::Corpse(corpse));
    Flow::Cancel
}

/// Pure state half of checking whether `player` may use revival serum on a corpse at `pos`.
/// Uses `try_with_state` and fails closed (`None`) when `STATE` is held (re-entrancy safe).
pub(crate) fn try_plan_revive(player: u128, pos: Pos) -> Option<Result<(usize, u32, String), crate::core::Line>> {
    state::try_with_state(|state| {
        for (ci, camp) in state.camps.iter().enumerate() {
            let Some(corpse) = camp.corpse_at(pos) else { continue };
            if !camp.can(player, crate::core::permissions::Action::ManageHuts) {
                return Err(line!("message.foundry_settlements.no_manage_huts", "Your rank may not manage huts."));
            }
            return match camp.can_revive_corpse(corpse.id) {
                Ok((_, name)) => Ok((ci, corpse.id, name.to_owned())),
                Err(err) => Err(err.line()),
            };
        }
        Err(crate::core::revival::ReviveError::NoCorpse.line())
    })
}

/// `right_click_block` hook (server): use `foundry_settlements:revival_serum` on a `corpse` block.
pub fn use_serum_on_corpse(host: &mut dyn ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    if event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(stack) = event.click.stack else {
        return Flow::Continue;
    };
    if stack.item().id(&*host) != Some(crate::core::revival::SERUM_ITEM) {
        return Flow::Continue;
    }
    let Some(player) = host.player(event.click.player) else {
        return Flow::Continue;
    };
    let Some(level) = player.level(&*host) else {
        return Flow::Continue;
    };
    let pos = event.click.pos;
    if !level.block_state(&*host, pos).is_some_and(|s| s.block().id(&*host) == Some(corpses::BLOCK)) {
        return Flow::Continue;
    }
    let Some(plan) = try_plan_revive(event.click.player, pos) else {
        return Flow::Continue;
    };
    let (camp_idx, corpse_id, name) = match plan {
        Ok(p) => p,
        Err(msg) => {
            let _ = player.action_bar(host, lang::text(&msg));
            *event.cancellation_result = InteractionResult::Consume;
            return Flow::Cancel;
        }
    };
    let spawn_at = [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5];
    let Some(entity) = level.spawn_mob(host, super::COLONIST, spawn_at, SpawnReason::Command) else {
        let _ = player.action_bar(host, crate::tr!("message.foundry_settlements.recruit_spawn_failed", "The colonist couldn't be spawned here."));
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    };
    let Some(uuid) = entity.uuid(host) else {
        let _ = entity.discard(host);
        *event.cancellation_result = InteractionResult::Consume;
        return Flow::Cancel;
    };
    super::colonist_joined(host, entity);
    let _ = entity.set_custom_name(host, Some(Text::literal(name)));
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let finished = state::try_with_state(|state| {
        let Some(camp) = state.camps.get_mut(camp_idx) else {
            return Err(crate::core::revival::ReviveError::NoCorpse);
        };
        let res = camp.revive_corpse_record(corpse_id, uuid, now);
        if res.is_ok() {
            state.dirty = true;
        }
        res
    });
    match finished {
        Some(Ok((outcome, placed))) => {
            if placed && level.block_state(&*host, outcome.pos).is_some_and(|s| s.block().id(&*host) == Some(corpses::BLOCK)) {
                let air = {
                    let states = host.block_states();
                    states.metadata().and_then(|meta| meta.default_state(meta.key("minecraft:air")?).ok())
                };
                if let Some(air) = air {
                    super::damage::excuse(outcome.pos);
                    let _ = level.set_block(host, outcome.pos, air, BlockUpdateFlags::CLIENTS);
                }
            }
            if player.game_mode(&*host) != Some(GameMode::Creative) {
                if let Some(living) = player.body(&*host).and_then(|body| host.living(body.entity())) {
                    let _ = living.set_hand_item(host, event.click.hand, stack.clone().shrink(1));
                }
            }
            let notice = match outcome.side_effect {
                Some(kind) => line!(
                    "message.foundry_settlements.revived_with_effect",
                    "%s was revived, but suffers from %s.",
                    outcome.name,
                    kind.name_line()
                ),
                None => line!("message.foundry_settlements.revived", "%s was revived.", outcome.name),
            };
            let _ = player.tell(host, lang::text(&notice));
            *event.cancellation_result = InteractionResult::SuccessServer;
            Flow::Cancel
        }
        Some(Err(err)) => {
            let _ = entity.discard(host);
            let _ = player.action_bar(host, lang::text(&err.line()));
            *event.cancellation_result = InteractionResult::Consume;
            Flow::Cancel
        }
        None => {
            let _ = entity.discard(host);
            Flow::Continue
        }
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
