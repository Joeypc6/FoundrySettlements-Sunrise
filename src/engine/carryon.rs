//! Carry On (optional): players carry colonists, prisoners, downed strangers and corpses. The listeners only decide, wake and queue; the
//! camp rules are `core/carried.rs` and run on the level tick.
#![cfg_attr(not(feature = "carryon"), allow(dead_code))]

use super::state::State;
use crate::core::carried::{self, MayCarry, SetDown, animal_allowed, may_carry, may_carry_corpse};
use crate::core::part_spoil::HeldPart;
use crate::core::rules::CarryRules;
use crate::core::{Line, Pos, Vec3};
use mod_api::ItemStack;
#[cfg(feature = "carryon")]
use mod_api::*;

/// Ticks between two refusal messages to one player.
const SAY_EVERY: u64 = 40;

/// What the pickup event is told; a refusal without a line says nothing.
pub(crate) enum Pickup {
    /// Past Carry On's mob lists and toggles, not merely un-cancelled.
    Allow,
    /// Let Carry On's own mob lists and toggles decide.
    CarryOn,
    Refuse(Option<Line>),
}

/// A busy state refuses without a message.
pub(crate) fn ask(player: u128, uuid: u128, bypass: bool) -> Pickup {
    super::state::try_with_state(|s| decide(may_carry(&s.camps, &s.rules.carry, player, uuid, bypass))).unwrap_or(Pickup::Refuse(None))
}

fn decide(verdict: MayCarry) -> Pickup {
    let line = match verdict {
        MayCarry::Yes => return Pickup::Allow,
        MayCarry::NotYours => crate::line!("message.foundry_settlements.carry_not_yours", "You may not carry the people of this colony."),
        MayCarry::NotDowned => crate::line!("message.foundry_settlements.carry_not_downed", "Only someone who is down or bedridden can be carried."),
        MayCarry::NotCarryable => crate::line!("message.foundry_settlements.carry_not_carryable", "Travellers and traders will not be carried."),
        MayCarry::Untracked => crate::line!("message.foundry_settlements.carry_untracked", "This body cannot be carried right now."),
        MayCarry::SwitchedOff(key) => crate::line!("message.foundry_settlements.carry_off", "Carrying them is switched off (%s).", key),
    };
    Pickup::Refuse(Some(line))
}

/// The answer for a mob that is not a colonist: only a downed, corpse or tamed animal, unless any mob is on.
pub(crate) fn mob_pickup(any_mob: bool, rules: &CarryRules, a: carried::Animal) -> Pickup {
    if any_mob {
        return if animal_allowed(rules, a) { Pickup::Allow } else { Pickup::CarryOn };
    }
    if animal_allowed(rules, a) {
        return Pickup::Allow;
    }
    let switched = if a.corpse {
        Some("carry.animal_corpses")
    } else if a.downed {
        Some("carry.animals_downed")
    } else if a.tamed {
        Some("carry.animals_tamed")
    } else {
        None
    };
    match switched {
        Some(key) => decide(MayCarry::SwitchedOff(key)),
        None => Pickup::Refuse(Some(crate::line!("message.foundry_settlements.carry_not_downed_mob", "Only downed creatures can be carried."))),
    }
}

fn may_manage_animal(camps: &[crate::core::camp::Camp], owner: Option<crate::core::animals::Owner>, player: u128, bypass: bool) -> bool {
    use crate::core::animals::Owner;
    use crate::core::permissions::Action;
    bypass || match owner {
        Some(Owner::Player(id)) => id == player,
        Some(Owner::Colony(id)) => camps.iter().find(|c| c.colony_id == id).is_some_and(|c| c.permissions.can_with_bypass(player, c.owner, Action::ManageHuts, false)),
        None => false,
    }
}

fn animal_pickup(enabled: bool, rules: &CarryRules, a: carried::Animal, may_manage: bool, bypass: bool) -> Pickup {
    if !enabled {
        return Pickup::CarryOn;
    }
    if a.tamed && !may_manage && !bypass {
        return Pickup::Refuse(Some(crate::line!("message.foundry_settlements.animal_not_yours", "That is not your animal.")));
    }
    if !a.tamed && !a.downed && !a.corpse && !rules.any_mob {
        return Pickup::Refuse(Some(crate::line!("message.foundry_settlements.animal_no_carry", "It will not let you carry it.")));
    }
    mob_pickup(rules.any_mob, rules, a)
}

/// A corpse the camps cannot follow is refused, or it would be laid a second time.
pub(crate) fn ask_corpse(player: u128, dimension: &str, pos: Pos, bypass: bool) -> Pickup {
    if dimension != super::DIMENSION {
        return decide(MayCarry::Untracked);
    }
    super::state::try_with_state(|s| decide(may_carry_corpse(&s.camps, &s.rules.carry, player, pos, bypass))).unwrap_or(Pickup::Refuse(None))
}

pub(crate) fn corpse_picked_up(state: &mut State, player: u128, pos: Pos) {
    state.dirty |= carried::corpse_picked_up(&mut state.camps, player, pos);
}

/// False when the player held no body of any camp.
pub(crate) fn corpse_released(state: &mut State, player: u128, to: SetDown, at: Pos) -> bool {
    let released = state.camps.iter_mut().any(|c| c.corpse_released(player, to, at));
    state.dirty |= released;
    released
}

/// True while an entity is in its death animation or already dead (refused by Carry On pickup).
pub(crate) fn is_dying_state(alive: Option<bool>, health: Option<f32>, death_time: i32) -> bool {
    alive == Some(false) || health.is_some_and(|h| h <= 0.0) || death_time > 0
}

#[cfg(feature = "carryon")]
fn is_dying(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    let alive = entity.is_alive(&*host);
    let health = host.living(entity).and_then(|l| l.health(&*host));
    let death_time = entity.nbt(host).map(|n| super::animals::corpse::death_time_of(&n)).unwrap_or(0);
    is_dying_state(alive, health, death_time)
}

pub(crate) fn picked_up(state: &mut State, uuid: u128) {
    for camp in &mut state.camps {
        if let Some(id) = camp.by_uuid(uuid) {
            camp.player_picked_up(id);
            state.dirty = true;
        } else if camp.guest_picked_up(uuid) {
            state.dirty = true;
        }
    }
}

/// What the camp kept for a thrown-away colonist, which now has no owner.
pub(crate) struct Spill {
    pub stacks: Vec<ItemStack>,
    pub part: Option<HeldPart>,
}

/// Hands the release to the colonist's camp. `Some` when it was thrown away.
pub(crate) fn released(state: &mut State, uuid: u128, to: SetDown, at: Vec3, now: u64) -> Option<Spill> {
    let block = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    if state.camps.iter_mut().any(|c| c.guest_set_down(uuid, to)) {
        state.dirty = true;
        return None;
    }
    let (camp, id) = state.camps.iter_mut().find_map(|c| c.by_uuid(uuid).map(|id| (c, id)))?;
    let part = camp.colonists.iter().find(|c| c.id == id).and_then(|c| c.hand.clone());
    camp.player_set_down(id, to, block, now);
    state.dirty = true;
    (to == SetDown::Discarded).then(|| Spill { stacks: state.cargo.remove(&uuid).map(|c| c.stacks).unwrap_or_default(), part })
}

#[cfg(feature = "carryon")]
static SAID: std::sync::Mutex<Vec<(u128, u64)>> = std::sync::Mutex::new(Vec::new());

#[cfg(feature = "carryon")]
fn may_say(player: u128, now: u64) -> bool {
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    said.retain(|(_, t)| now >= *t && now < *t + SAY_EVERY);
    if said.iter().any(|(p, _)| *p == player) {
        return false;
    }
    said.push((player, now));
    true
}

#[cfg(feature = "carryon")]
fn pickup(_: &crate::Mod, host: &mut dyn ServerHost, event: &mut carryon::api::EntityPickupEvent) -> Flow {
    if is_dying(host, event.entity) {
        return Flow::Cancel;
    }
    if event.kind != super::COLONIST {
        let flags = super::animals::table::get(event.entity.id().get());
        let corpse = flags.corpse || event.entity.tags(&*host).is_some_and(|t| t.contains(crate::core::animals::TAG_CORPSE));
        let downed = flags.downed || event.entity.tags(&*host).is_some_and(|t| t.contains(crate::core::animals::TAG_DOWNED));
        let tamed = !corpse && (flags.tamed || crate::api::is_tamed(&*host, event.entity));
        let a = carried::Animal { downed, corpse, tamed };
        let category = event.entity.kind(&*host).and_then(|k| k.category(&*host));
        let animal = super::animals::def(&*host, &event.kind).is_some() || matches!(category, Some(MobCategory::Creature | MobCategory::Ambient | MobCategory::Axolotls | MobCategory::UndergroundWaterCreature | MobCategory::WaterCreature | MobCategory::WaterAmbient));
        let owner = flags.owner.or_else(|| host.living(event.entity).and_then(|l| l.owner(&*host)).map(crate::core::animals::Owner::Player));
        let bypass = super::townhall::op_bypass(&*host, event.player);
        let answer = super::state::try_with_state(|s| {
            if animal || tamed || downed || corpse {
                animal_pickup(s.rules.animals, &s.rules.carry, a, may_manage_animal(&s.camps, owner, event.player, bypass), bypass)
            } else {
                mob_pickup(s.rules.carry.any_mob, &s.rules.carry, a)
            }
        }).unwrap_or(Pickup::Refuse(None));
        return match answer {
            Pickup::Allow => {
                event.allow = true;
                Flow::Continue
            }
            Pickup::CarryOn => Flow::Continue,
            Pickup::Refuse(line) => {
                let now = event.entity.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
                refuse(host, event.player, line, now)
            }
        };
    }
    let bypass = super::townhall::op_bypass(&*host, event.player);
    let answer = match event.entity.uuid(host) {
        Some(uuid) => ask(event.player, uuid, bypass),
        None => Pickup::Refuse(None),
    };
    match answer {
        Pickup::Allow => {
            event.allow = true;
            Flow::Continue
        }
        Pickup::CarryOn => Flow::Continue,
        Pickup::Refuse(line) => {
            let now = event.entity.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
            refuse(host, event.player, line, now)
        }
    }
}

#[cfg(feature = "carryon")]
fn refuse(host: &mut dyn ServerHost, player: u128, line: Option<Line>, now: u64) -> Flow {
    if let Some(line) = line.filter(|_| may_say(player, now)) {
        if let Some(player) = host.player(player) {
            let _ = player.tell(host, super::lang::text(&line));
        }
    }
    Flow::Cancel
}

#[cfg(feature = "carryon")]
fn block_pickup(_: &crate::Mod, host: &mut dyn ServerHost, event: &mut carryon::api::BlockPickupEvent) -> Flow {
    if event.block != crate::core::corpses::BLOCK {
        return Flow::Continue;
    }
    let bypass = super::townhall::op_bypass(&*host, event.player);
    match ask_corpse(event.player, &event.dimension, event.pos, bypass) {
        Pickup::Allow => {
            event.allow = true;
            Flow::Continue
        }
        Pickup::CarryOn => Flow::Continue,
        Pickup::Refuse(line) => {
            let now = host.level(&event.dimension).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
            refuse(host, event.player, line, now)
        }
    }
}

#[cfg(feature = "carryon")]
fn block_capture(_: &crate::Mod, _: &mut dyn ServerHost, event: &mut carryon::api::BlockCaptureEvent) {
    if event.block == crate::core::corpses::BLOCK {
        super::state::defer(super::state::Deferred::CorpseCapture { player: event.player, pos: event.pos });
    }
}

#[cfg(feature = "carryon")]
fn block_release(_: &crate::Mod, _: &mut dyn ServerHost, event: &mut carryon::api::BlockReleasedEvent) {
    if event.block != crate::core::corpses::BLOCK {
        return;
    }
    let to = set_down_of(event.release, &event.dimension);
    super::state::defer(super::state::Deferred::CorpseRelease { player: event.player, to, dimension: event.dimension.clone(), at: event.pos });
}

#[cfg(feature = "carryon")]
fn set_down_of(release: carryon::api::Release, dimension: &str) -> SetDown {
    use carryon::api::Release;
    match release {
        Release::Discarded => SetDown::Discarded,
        _ if dimension != super::DIMENSION => SetDown::OtherDimension,
        Release::Placed { clicked, .. } => SetDown::Bed(clicked),
        _ => SetDown::Elsewhere,
    }
}

#[cfg(feature = "carryon")]
fn capture(_: &crate::Mod, host: &mut dyn ServerHost, event: &mut carryon::api::EntityCaptureEvent) {
    if event.kind != super::COLONIST {
        let flags = super::animals::table::get(event.entity.id().get());
        let lying = flags.corpse
            || flags.downed
            || event.entity.tags(&*host).is_some_and(|t| t.contains(crate::core::animals::TAG_CORPSE) || t.contains(crate::core::animals::TAG_DOWNED));
        if lying {
            super::animals::corpse::clear_death_spin(host, event.entity);
        }
        return;
    }
    // Before the data is saved, or it keeps the sleeping position and the bed stays occupied.
    if let Some(living) = host.living(event.entity) {
        let _ = living.stop_sleeping(host);
    }
    if let Some(uuid) = event.entity.uuid(host) {
        super::state::defer(super::state::Deferred::CarryCapture { uuid });
    }
}

#[cfg(feature = "carryon")]
fn release(_: &crate::Mod, host: &mut dyn ServerHost, event: &mut carryon::api::EntityReleasedEvent) {
    if event.kind != super::COLONIST {
        let Some(entity) = event.entity else { return };
        let flags = super::animals::table::get(entity.id().get());
        let corpse = flags.corpse || entity.tags(&*host).is_some_and(|t| t.contains(crate::core::animals::TAG_CORPSE));
        let downed = flags.downed || entity.tags(&*host).is_some_and(|t| t.contains(crate::core::animals::TAG_DOWNED));
        if corpse || downed {
            let yaw = host.player(event.player).and_then(|p| p.body(&*host)).and_then(|body| body.entity().rotation(&*host)).map(|[y, _]| y);
            super::animals::corpse::settle_placed_corpse(host, entity, &event.kind, event.pos, yaw, corpse);
        }
        return;
    }
    let Some(uuid) = event.uuid else { return };
    // Protection is by entity id and this entity is new: cover a colonist until the tick.
    let colonist = super::state::try_with_state(|s| s.camps.iter().any(|c| c.by_uuid(uuid).is_some())).unwrap_or(true);
    if let Some(e) = event.entity.filter(|_| colonist) {
        super::set_protected(e.id().get() as i32, true);
    }
    let to = set_down_of(event.release, &event.dimension);
    super::state::defer(super::state::Deferred::CarryRelease { uuid, to, dimension: event.dimension.clone(), at: event.pos });
}

#[cfg(feature = "carryon")]
pub fn register(r: &mut dyn Registrar) {
    let results = [
        r.add_listener(0, pickup),
        r.add_listener(0, capture),
        r.add_listener(0, release),
        r.add_listener(0, block_pickup),
        r.add_listener(0, block_capture),
        r.add_listener(0, block_release),
    ];
    for e in results.into_iter().filter_map(Result::err) {
        log::error!("Foundry Settlements: a Carry On listener was refused: {e}");
    }
}

#[cfg(not(feature = "carryon"))]
pub fn register(_r: &mut dyn mod_api::Registrar) {}

#[cfg(test)]
#[path = "carryon_tests.rs"]
mod tests;
