//! The animal's own window. Filled by U2.

use crate::core::animals::tame as core_tame;
use crate::core::animals::ui_animal::{self, AnimalLive};
use crate::core::animals::{AnimalClick, AnimalData, Note, Order, Owner, train};
use crate::core::camp::Camp;
use crate::core::mobs::MobClick;
use crate::core::permissions::{Action, op_bypasses};
use crate::core::screens::{Click, Live, Screen};
use crate::engine::screens::CampKey;
use crate::engine::state::{State, confirm_herd_slaughter, try_with_state, with_state};
use mod_api::*;
use std::time::{Duration, Instant};

const STICK: &str = "minecraft:stick";

fn loaded(host: &dyn ServerHost, uuid: u128) -> Option<EntityRef> {
    let entity = host.level(crate::engine::DIMENSION)?.entity_by_uuid(host, EntityUuid(uuid))?;
    (entity.is_alive(host) == Some(true)).then_some(entity)
}

fn kind_of(host: &dyn Host, entity: EntityRef) -> String {
    entity.kind(host).and_then(|k| k.id(host)).map(|n| n.as_str().to_owned()).unwrap_or_default()
}

/// The operator bypass without locking the state, which the caller may already hold.
fn operator(host: &dyn ServerHost, state: &State, player: u128) -> bool {
    let Some(p) = host.player(player) else { return false };
    let level = i32::from(p.permission_level(host).unwrap_or(0));
    op_bypasses(level, state.rules.op_bypass_level, p.game_mode(host) == Some(GameMode::Creative))
}

/// Whether a plain click mounts the animal, so only the stick opens its window.
fn rideable(host: &dyn Host, entity: EntityRef, kind: &str) -> bool {
    if core_tame::needs_vanilla_tame_flag(kind) || matches!(kind, "minecraft:skeleton_horse" | "minecraft:zombie_horse") {
        return true;
    }
    let slot = match kind {
        "minecraft:pig" | "minecraft:strider" => EquipmentSlot::Saddle,
        "minecraft:happy_ghast" => EquipmentSlot::Body,
        _ => return false,
    };
    host.living(entity).and_then(|l| l.with_equipment(host, slot, |s| s.project()).flatten()).is_some_and(|s| s.count() > 0)
}

/// A vanilla pet keeps vanilla's empty-hand sit toggle; its window opens with the stick.
fn vanilla_sits(host: &dyn Host, entity: EntityRef, data: &AnimalData) -> bool {
    matches!(data.owner, Some(Owner::Player(_))) && host.living(entity).and_then(|l| l.is_tamed(host)) == Some(true) && host.mob(entity).is_some()
        && matches!(kind_of(host, entity).as_str(), "minecraft:wolf" | "minecraft:cat" | "minecraft:parrot")
}

/// U2.
pub fn interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    if event.hand != Hand::Main {
        return None;
    }
    let HostSide::Server(host) = host else { return None };
    let host: &mut dyn ServerHost = *host;
    if !super::tame::snapshot_settings().animals {
        return None;
    }
    let held = event.stack.filter(|s| s.count() > 0).and_then(|s| s.item().id(&*host).map(str::to_owned));
    let stick = held.as_deref() == Some(STICK);
    if held.is_some() && !stick {
        return None;
    }
    let player = host.players().acting_player()?;
    if player.entity().is_shift_key_down(&*host) == Some(true) || player.entity().is_crouching(&*host) == Some(true) {
        return None;
    }
    let entity = host.entity(u32::try_from(event.entity).ok()?)?;
    let flags = super::tame::live_flags(&*host, entity);
    if !flags.tamed || flags.downed || flags.corpse {
        return None;
    }
    if !stick && rideable(&*host, entity, event.kind) {
        return None;
    }
    let data = super::read(host, entity)?;
    if !stick && vanilla_sits(&*host, entity, &data) {
        return None;
    }
    let uuid = entity.uuid(host)?;
    crate::engine::screens::open_animal(host, player, uuid, &data).then_some(InteractionResult::SuccessServer)
}

/// U2.
pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {
}

/// The live half of the animal window.
pub(crate) fn populate(host: &mut dyn ServerHost, state: &State, camp_id: &CampKey, viewer: u128, uuid: u128, live: &mut Live) {
    let Some(entity) = loaded(&*host, uuid) else { return };
    let Some(data) = super::read(host, entity) else { return };
    let kind = kind_of(&*host, entity);
    let def = super::def(&*host, &kind).unwrap_or_default();
    let living = host.living(entity);
    let settings = super::tame::snapshot_settings();
    let armed = |pending: &std::collections::HashMap<(CampKey, u128, u128), Instant>| {
        pending.get(&(camp_id.clone(), viewer, uuid)).is_some_and(|at| at.elapsed() < Duration::from_secs(5))
    };
    live.animal = Some(AnimalLive {
        uuid,
        name: entity.name(&*host).filter(|s| !s.is_empty()).unwrap_or_else(|| crate::core::short(&kind).replace('_', " ")),
        baby: living.and_then(|l| l.baby(&*host)) == Some(true),
        downed: super::tame::live_flags(&*host, entity).downed,
        health: living.and_then(|l| Some((l.health(&*host)?, l.max_health(&*host)?))),
        now: host.level(crate::engine::DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64,
        hunger_on: settings.hunger,
        training_on: settings.training,
        op: operator(&*host, state, viewer),
        slaughter_armed: armed(&state.herd_slaughter_confirm),
        release_armed: armed(&state.animal_release_confirm),
        kind,
        def,
        data,
    });
}

fn find_camp<'a>(state: &'a mut State, camp_id: &CampKey) -> Option<&'a mut Camp> {
    state.camps.iter_mut().find(|c| c.owner == camp_id.0 && c.name == camp_id.1)
}

/// Writes the entity's data and mirrors it into the herd row.
fn store(host: &mut dyn ServerHost, entity: EntityRef, uuid: u128, data: &AnimalData) -> bool {
    if !super::write(host, entity, data) {
        return false;
    }
    if let Some(Owner::Colony(cid)) = data.owner {
        with_state(|s| {
            if let Some(row) = s.camps.iter_mut().find(|c| c.colony_id == cid).and_then(|c| c.herd.iter_mut().find(|a| a.uuid == uuid)) {
                row.data = data.clone();
                s.dirty = true;
            }
        });
    }
    true
}

/// A click of the animal window or the hut Animals page, checked again against the loaded animal; says what to show next.
pub(crate) fn click(host: &mut dyn ServerHost, player: PlayerRef, viewer: u128, camp_id: &CampKey, screen: Screen, click: &Click) -> Option<Screen> {
    let uuid = match click {
        Click::Mob(MobClick::PackLoad { uuid } | MobClick::PackUnload { uuid, .. }) => *uuid,
        Click::Animal(
            AnimalClick::Slaughter { uuid }
            | AnimalClick::Release { uuid }
            | AnimalClick::GiveToColony { uuid }
            | AnimalClick::SetOrder { uuid, .. }
            | AnimalClick::SetMaster { uuid, .. }
            | AnimalClick::ToggleTraining { uuid, .. },
        ) => *uuid,
        _ => return Some(screen),
    };
    if matches!(screen, Screen::Animal(shown) if shown != uuid) {
        return Some(screen);
    }
    let Some(entity) = loaded(&*host, uuid) else { return Some(screen) };
    let Some(mut data) = super::read(host, entity) else { return Some(screen) };
    let op = try_with_state(|s| operator(&*host, s, viewer)).unwrap_or(false);
    let allowed = with_state(|s| {
        let campless = Camp::new(0, "", [0, 0, 0]);
        let camp = find_camp(s, camp_id).map_or(&campless, |c| &*c);
        ui_animal::access(camp, viewer, op, &data)
    });
    if allowed != Some(true) {
        return Some(screen);
    }
    match click {
        Click::Mob(MobClick::PackLoad { .. }) => {
            let _ = crate::engine::mobs::pack::handle_load(host, player, uuid);
        }
        Click::Mob(MobClick::PackUnload { slot, .. }) => {
            let _ = crate::engine::mobs::pack::handle_unload(host, player, uuid, *slot);
        }
        Click::Animal(AnimalClick::SetOrder { order, .. }) => {
            data.order = *order;
            if store(host, entity, uuid, &data) {
                super::tame::apply_order(host, entity, &data);
                if *order == Order::Follow {
                    if let Some(mob) = host.mob(entity) {
                        let _ = mob.set_in_sitting_pose(host, false);
                    }
                }
            }
        }
        Click::Animal(AnimalClick::SetMaster { master, .. }) => {
            let valid = matches!(data.owner, Some(Owner::Colony(_))) && with_state(|s| find_camp(s, camp_id).is_some_and(|c| ui_animal::may_master(c, viewer, *master)));
            if valid {
                data.master = *master;
                store(host, entity, uuid, &data);
            }
        }
        Click::Animal(AnimalClick::ToggleTraining { trainable, .. }) => {
            let def = super::def(&*host, &kind_of(&*host, entity)).unwrap_or_default();
            let want = !data.train_want[trainable.index()];
            let valid = matches!(data.owner, Some(Owner::Colony(_))) && super::tame::snapshot_settings().training && (!want || train::can_learn(&def, &data, *trainable));
            if valid {
                data.train_want[trainable.index()] = want;
                store(host, entity, uuid, &data);
            }
        }
        Click::Animal(AnimalClick::Slaughter { .. }) => {
            with_state(|s| {
                let Some(row) = find_camp(s, camp_id).filter(|c| data.owner == Some(Owner::Colony(c.colony_id))).and_then(|c| c.herd.iter().find(|a| a.uuid == uuid)) else { return };
                if !row.marks.slaughter && data.bonded.is_some() && !confirm_herd_slaughter(&mut s.herd_slaughter_confirm, camp_id, viewer, uuid, Instant::now()) {
                    return;
                }
                s.herd_slaughter_confirm.remove(&(camp_id.clone(), viewer, uuid));
                if let Some(row) = find_camp(s, camp_id).and_then(|c| c.herd.iter_mut().find(|a| a.uuid == uuid)) {
                    row.data = data.clone();
                    row.marks.slaughter = !row.marks.slaughter;
                    s.dirty = true;
                }
            });
        }
        Click::Animal(AnimalClick::Release { .. }) => {
            let confirmed = with_state(|s| confirm_herd_slaughter(&mut s.animal_release_confirm, camp_id, viewer, uuid, Instant::now()));
            if confirmed && super::tame::release(host, entity) && matches!(screen, Screen::Animal(_)) {
                return None;
            }
        }
        Click::Animal(AnimalClick::GiveToColony { .. }) => {
            give(host, viewer, camp_id, entity, uuid, &mut data, op);
        }
        _ => {}
    }
    Some(screen)
}

fn give(host: &mut dyn ServerHost, viewer: u128, camp_id: &CampKey, entity: EntityRef, uuid: u128, data: &mut AnimalData, op: bool) {
    let colony = with_state(|s| find_camp(s, camp_id).filter(|c| ui_animal::may_give(c, viewer, op, data)).map(|c| c.colony_id));
    let Some(colony) = colony else { return };
    core_tame::apply_give_to_colony(data, colony);
    if !super::write(host, entity, data) {
        return;
    }
    if let Some(mob) = host.mob(entity) {
        let _ = mob.clear_restriction(host);
        if mob.is_in_sitting_pose(&*host) == Some(true) {
            let _ = mob.set_in_sitting_pose(host, false);
        }
    }
    // No mod API clears a pet's vanilla owner; Sunrise reads an empty `Owner` as none.
    let mut nbt = Compound::new();
    nbt.insert(JavaString::from("Owner"), Tag::String(JavaString::from("")));
    nbt.insert(JavaString::from("Sitting"), Tag::Byte(0));
    let _ = entity.merge_nbt(host, nbt);
    super::table::set_tamed(host, entity, Some(Owner::Colony(colony)));
    with_state(|s| super::tame::note(host, s, &Note::Tamed { uuid, player: viewer }));
}

/// The camp rights an animal window is opened with: a colony animal's managers, a player animal's owner.
pub(crate) fn may_open(host: &dyn ServerHost, state: &State, camp: Option<&Camp>, viewer: u128, data: &AnimalData) -> bool {
    let op = operator(host, state, viewer);
    match data.owner {
        Some(Owner::Colony(_)) => camp.is_some_and(|c| op || c.can(viewer, Action::ManageHuts)),
        Some(Owner::Player(owner)) => op || owner == viewer,
        None => false,
    }
}
