//! Which side a creature is on. Filled by R1.

use crate::core::animals::allegiance::{relation, Relations, Side, Stance};
use crate::core::animals::{AnimalData, Flags, MasterRef, Owner};
use crate::core::camp::Camp;
use mod_api::*;
use std::sync::{Arc, RwLock};

static RELATIONS: RwLock<Option<Arc<Relations>>> = RwLock::new(None);

pub fn publish(camps: &[Camp]) {
    let snapshot = Arc::new(Relations::build(camps));
    *RELATIONS.write().unwrap_or_else(|e| e.into_inner()) = Some(snapshot);
}

pub(super) fn snapshot() -> Option<Arc<Relations>> {
    RELATIONS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// R1.
pub fn change_target(_host: &dyn Host, _event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    Flow::Continue
}

fn blocks_player_damage(relations: Option<&Relations>, flags: Flags, data: Option<&AnimalData>, player: Option<u128>) -> bool {
    let (Some(data), Some(player)) = (data, player) else { return false };
    let Some(owner) = data.owner else { return false };
    if !flags.tamed || flags.corpse || data.corpse.is_some() || flags.owner != Some(owner) {
        return false;
    }
    data.master == Some(MasterRef::Player(player))
        || owner == Owner::Player(player)
        || relations.is_some_and(|r| relation(r, Side::from(owner), Side::Player(player)) == Stance::Ally)
}

pub fn incoming(level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    let Some(causing) = level.causing() else { return Flow::Continue };
    if event.source.causing <= 0 || causing.id() != event.source.causing as u32 {
        return Flow::Continue;
    }
    let animal_id = causing.id();
    let flags = super::table::get(animal_id);
    if !flags.tamed {
        return Flow::Continue;
    }
    let player = match level.victim().and_then(|v| v.holder()) {
        Some(Holder::Player(uuid)) => Some(uuid),
        _ => None,
    };
    if player.is_none() {
        return Flow::Continue;
    }
    let data = super::SAVED.get().and_then(|key| {
        key.get_existing_in(level, Holder::Entity(animal_id), |v| v.cloned()).ok().flatten()
    }).and_then(|data| {
        let Some(Tag::ByteArray(bytes)) = data.get(&JavaString::from("json")) else { return None };
        ::serde_json::from_slice::<AnimalData>(bytes).ok()
    });
    let relations = snapshot();
    if blocks_player_damage(relations.as_deref(), flags, data.as_ref(), player) { Flow::Cancel } else { Flow::Continue }
}

/// R1.
pub fn reset() {
    *RELATIONS.write().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::permissions::Rank;

    #[test]
    fn player_damage_requires_live_confirmed_animal_and_allied_player() {
        let mut camp = Camp::new(1, "camp", [0, 0, 0]);
        camp.colony_id = 7;
        camp.permissions.set_rank(2, Rank::Friend);
        camp.permissions.set_rank(3, Rank::Hostile);
        let relations = Relations::build(&[camp]);
        let data = AnimalData { owner: Some(Owner::Colony(7)), ..Default::default() };
        let flags = Flags { tamed: true, owner: data.owner, ..Default::default() };
        assert!(blocks_player_damage(Some(&relations), flags, Some(&data), Some(2)));
        assert!(!blocks_player_damage(Some(&relations), flags, Some(&data), Some(3)));
        assert!(!blocks_player_damage(Some(&relations), flags, Some(&data), None));
        assert!(!blocks_player_damage(Some(&relations), flags, None, Some(2)));
        assert!(!blocks_player_damage(Some(&relations), Flags { owner: Some(Owner::Colony(8)), ..flags }, Some(&data), Some(2)));
        assert!(!blocks_player_damage(None, flags, Some(&data), Some(2)));
    }

    #[test]
    fn player_owned_animal_protects_owner_and_master_without_snapshot() {
        let data = AnimalData { owner: Some(Owner::Player(10)), master: Some(MasterRef::Player(11)), ..Default::default() };
        let flags = Flags { tamed: true, owner: data.owner, ..Default::default() };
        assert!(blocks_player_damage(None, flags, Some(&data), Some(10)));
        assert!(blocks_player_damage(None, flags, Some(&data), Some(11)));
        assert!(!blocks_player_damage(None, flags, Some(&data), Some(12)));
    }
}
