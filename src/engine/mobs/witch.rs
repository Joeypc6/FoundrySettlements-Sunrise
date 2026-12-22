//! MOBS D4b: the witch's hooks around the shared seller window.

use crate::core::animals::mobrules::{TAG_HOSTILE, TAG_NEUTRAL};
use crate::core::mobs::Note;
use crate::core::mobs::witch as rules;
use crate::core::silver::{EMERALD, SILVER, from_emeralds};
use crate::core::thoughts::DAY;
use crate::engine::animals::{self, mobrules::reason_of};
use crate::engine::mobs::seller::{self, Game, Stored, Till};
use crate::engine::state::{self, Deferred, State};
use crate::engine::COLONIST;
use crate::line;
use mod_api::*;
use std::sync::OnceLock;

static COLONIST_KIND: OnceLock<EntityTypeKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = COLONIST_KIND.set(r.entity_type_key(COLONIST));
}

/// Players, the crew's fake player, and colonists, who own their arrows themselves.
pub(crate) fn by_person<K: PartialEq>(holder: Option<Holder>, kind: Option<K>, colonist: Option<K>) -> bool {
    matches!(holder, Some(Holder::Player(_))) || colonist.is_some() && kind == colonist
}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn left(_entity: u32) {}

pub fn finalize_spawn(_host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
    if event.kind == rules::KIND && rules::hostile_spawn(reason_of(event.reason)) {
        if let Err(e) = event.mob.add_tag(TAG_HOSTILE) {
            log::warn!("an event witch could not be marked hostile: {e:?}");
        }
    }
    Flow::Continue
}

pub fn damage_post(level: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
    if event.kind != rules::KIND || event.entity <= 0 || event.container.new_damage() <= 0.0 {
        return;
    }
    if level.causing().is_some_and(|c| by_person(c.holder(), c.kind(), COLONIST_KIND.get().copied())) {
        state::defer(Deferred::Mob(Note::WitchProvoked { entity: event.entity as u32 }));
    }
}

pub fn change_target(_host: &dyn Host, _event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    Flow::Continue
}

/// Seeds and restocks her; `Ok(false)` if she cannot trade, `Err` with why she will not.
pub(crate) fn serve(till: &dyn Till, host: &mut dyn ServerHost, state: &mut State, mob: EntityRef, uuid: u128, now: u64) -> Result<bool, crate::core::Line> {
    if !seller::ensure(till, host, mob, rules::KIND, uuid) {
        return Ok(false);
    }
    let Stored::Data(mut data) = till.read(host, mob) else { return Ok(false) };
    if rules::is_provoked(data.closed_until, now) {
        return Err(line!("message.foundry_settlements.mobs_witch_refused", "The witch will not trade with you."));
    }
    let day = now / DAY;
    let due = rules::restock_due(data.rolled_day, day);
    let emerald_wallet = data.currency == EMERALD;
    if !due && !emerald_wallet {
        return Ok(true);
    }
    let Some(def) = till.def(host, rules::KIND) else { return Ok(false) };
    let convert = emerald_wallet && def.currency == SILVER;
    if convert {
        data.currency = def.currency.clone();
        data.purse = from_emeralds(data.purse);
        data.rev = data.rev.wrapping_add(1);
    }
    // A witch saved before she bought anything takes the current list.
    let relist = due && data.buys != def.buys;
    if relist {
        data.buys = def.buys;
    }
    if (convert || relist) && host.transaction(|h, tx| till.write(h, tx, mob, &data)).is_err() {
        return Ok(false);
    }
    if !due {
        return Ok(true);
    }
    let (stock, purse) = rules::roll(&def.stock, def.purse, uuid, day);
    Ok(seller::restock(till, host, state, mob, uuid, stock, purse, rules::stamp(day)))
}

/// Right-click with an empty hand on a neutral witch.
pub fn interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let HostSide::Server(host) = host else { return None };
    let host: &mut dyn ServerHost = *host;
    if event.kind != rules::KIND || event.hand != Hand::Main || event.stack.is_some_and(|s| s.count() > 0) {
        return None;
    }
    let player = host.players().acting_player()?;
    if player.game_mode(&*host) == Some(GameMode::Spectator) {
        return None;
    }
    let witch = host.entity(u32::try_from(event.entity).ok()?)?;
    let data = animals::mob_rule(&*host, rules::KIND);
    let tags = witch.tags(&*host);
    let has = |tag: &str| tags.as_ref().is_some_and(|t| t.contains(tag));
    let (hostile, neutral) = (rules::hostile_tagged(has), has(TAG_NEUTRAL));
    let uuid = witch.uuid(host)?;
    let now = player.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    let Some(served) = state::try_with_state(|state| {
        let trading = state.rules.witch_trader && rules::trades(data.as_ref(), state.rules.mobs.get(rules::KIND), hostile, neutral);
        trading.then(|| serve(&Game, host, state, witch, uuid, now))
    }) else {
        return Some(InteractionResult::Pass);
    };
    match served? {
        Ok(true) => seller::open(host, player, witch).then_some(InteractionResult::Success),
        Ok(false) => None,
        Err(why) => {
            Game.tell(host, player.uuid(), &why);
            Some(InteractionResult::Success)
        }
    }
}

/// Closes a hurt witch's trade for a day; her open windows close at the next recheck.
pub(crate) fn shut(till: &dyn Till, host: &mut dyn ServerHost, mob: EntityRef, uuid: u128, now: u64) -> bool {
    if !seller::ensure(till, host, mob, rules::KIND, uuid) {
        return false;
    }
    let Stored::Data(mut data) = till.read(host, mob) else { return false };
    rules::provoke(&mut data, now);
    host.transaction(|h, tx| till.write(h, tx, mob, &data)).is_ok()
}

pub fn note(host: &mut dyn ServerHost, _state: &mut State, note: &Note) {
    let Note::WitchProvoked { entity } = *note else { return };
    let Some(witch) = host.entity(entity).filter(|e| e.is_alive(&*host) == Some(true)) else { return };
    // A raid witch never trades, so nothing is saved on her.
    if witch.tags(&*host).is_some_and(|t| rules::hostile_tagged(|tag| t.contains(tag))) {
        return;
    }
    let Some(uuid) = witch.uuid(host) else { return };
    let now = host.level(crate::engine::DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
    if !shut(&Game, host, witch, uuid, now) {
        log::warn!("witch {uuid:032x} was hurt but her trade could not be closed");
    }
}

pub fn reset() {}

/// Probe for `reentry_tests`: the damage hook only queues.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    state::defer(Deferred::Mob(Note::WitchProvoked { entity: id }));
}

#[cfg(test)]
#[path = "witch_tests.rs"]
mod tests;
