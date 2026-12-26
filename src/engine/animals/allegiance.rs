//! Which side a creature is on, and the target and damage filters that follow from it.

use crate::core::animals::allegiance::{Relations, Side, Stance, blocks_ally_damage, clears_target, defender_clears, people as sides, relation};
use crate::core::animals::{AnimalData, Flags, MasterRef, Owner};
use crate::core::factions::FactionKind;
use crate::core::mobs::piglins::{is_piglin, turns_on};
use crate::engine::state::State;
use mod_api::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

#[derive(Default)]
pub(super) struct Snapshot {
    pub relations: Relations,
    /// The `piglin_faction` rule: piglins are faction people, not monsters.
    piglins: bool,
    /// Colonists, raiders and faction people by entity id.
    people: HashMap<u32, Side>,
    /// Tamed animal id to its master's entity id.
    masters: HashMap<u32, u32>,
}

static SNAPSHOT: RwLock<Option<Arc<Snapshot>>> = RwLock::new(None);
static NOW: AtomicU64 = AtomicU64::new(0);

pub(super) fn publish(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    NOW.store(now, Ordering::Relaxed);
    if now % crate::core::animals::trained::STEP_TICKS != 0 && snapshot().is_some() {
        return;
    }
    let relations = Relations::build(&state.camps);
    relations.mark_hostile_colonies(&mut state.camps);

    let mut people = HashMap::new();
    let mut colonists = HashMap::new();
    for (uuid, side, colonist) in sides(&state.camps) {
        let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { continue };
        people.insert(e.id().get(), side);
        if let (Side::Colony(colony), Some(colonist)) = (side, colonist) {
            colonists.insert((colony, colonist), e.id().get());
        }
    }
    for (id, faction) in crate::engine::faction_npcs::live_factions() {
        people.insert(id, Side::Faction(faction));
    }

    let mut masters = HashMap::new();
    for id in super::tame::tracked_ids() {
        let Some(animal) = host.entity(id) else { continue };
        let Some(data) = super::read(host, animal) else { continue };
        let master = match (data.master, data.owner) {
            (Some(MasterRef::Player(p)), _) | (None, Some(Owner::Player(p))) => host.player(p).and_then(|p| p.body(&*host)).map(|body| body.entity().id().get()),
            (Some(MasterRef::Colonist(c)), Some(Owner::Colony(colony))) => colonists.get(&(colony, c)).copied(),
            _ => None,
        };
        if let Some(master) = master {
            masters.insert(id, master);
        }
    }

    let next = Arc::new(Snapshot { relations, piglins: state.rules.piglin_faction, people, masters });
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = Some(next);
}

pub(super) fn snapshot() -> Option<Arc<Snapshot>> {
    SNAPSHOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn kind_of(host: &dyn Host, entity: EntityRef) -> Option<String> {
    entity.kind(host).and_then(|k| k.id(host)).map(|k| k.as_str().to_owned())
}

/// The side of `entity` as `owner`'s animals see it.
pub(super) fn side_of(host: &dyn Host, snap: &Snapshot, owner: Side, entity: EntityRef) -> Side {
    let flags = super::table::get(entity.id().get());
    if let Some(owner) = flags.owner.filter(|_| flags.tamed) {
        return Side::from(owner);
    }
    if let Some(&side) = snap.people.get(&entity.id().get()) {
        return side;
    }
    if let Some(player) = host.living(entity).and_then(|l| l.player(host)) {
        return Side::Player(player.uuid());
    }
    if snap.piglins && !flags.tamed && kind_of(host, entity).is_some_and(|k| is_piglin(&k)) {
        let prey = crate::engine::mobs::piglins::prey_of(host, entity);
        let attacking = turns_on(prey, |p| relation(&snap.relations, owner, Side::Player(p)) == Stance::Ally);
        return if attacking { Side::Monster } else { Side::Faction(FactionKind::Piglins.slot()) };
    }
    let monster = entity.kind(host).and_then(|k| k.category(host)) == Some(MobCategory::Monster);
    if monster && !flags.tamed && !flags.calm { Side::Monster } else { Side::Other }
}

/// Whose colonists and tamed animals are within `radius` blocks of `at` on every axis; `World::owners_near` adds players.
pub(crate) fn owners_near(host: &dyn Host, level: LevelRef, at: crate::core::Pos, radius: i32) -> Vec<Owner> {
    let snap = snapshot().unwrap_or_default();
    let (min, max) = (at.map(|v| f64::from(v - radius)), at.map(|v| f64::from(v + radius + 1)));
    let mut owners = Vec::new();
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        if host.living(e).is_some() {
            match side_of(host, &snap, Side::Other, e) {
                Side::Player(p) => owners.push(Owner::Player(p)),
                Side::Colony(id) => owners.push(Owner::Colony(id)),
                _ => {}
            }
        }
        std::ops::ControlFlow::Continue(())
    });
    owners
}

fn provoked(snap: &Snapshot, animal: u32, target: u32) -> bool {
    let now = NOW.load(Ordering::Relaxed);
    super::trained::ordered(animal) == Some(target)
        || crate::engine::mobs::predator::hunting(animal) == Some(target)
        || [Some(animal), snap.masters.get(&animal).copied()]
            .into_iter()
            .flatten()
            .any(|victim| super::trained::hurt_by(victim, now) == Some(target))
}

/// Whether a tamed animal of `owner` must not hold `target`.
pub(super) fn drops_target(host: &dyn Host, snap: &Snapshot, owner: Owner, animal: u32, target: EntityRef) -> bool {
    clears_target(&snap.relations, owner, side_of(host, snap, Side::from(owner), target), provoked(snap, animal, target.id().get()))
}

pub fn change_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    let Some(target) = event.new_target.map(|t| t.entity()) else { return Flow::Continue };
    let Some(snap) = snapshot() else { return Flow::Continue };
    let mob = event.mob.entity();
    let flags = super::table::get(mob.id().get());
    let clear = if flags.tamed {
        super::given_wolf::blocks_hunt(host, flags, mob, target)
            || flags.owner.is_some_and(|owner| drops_target(host, &snap, owner, mob.id().get(), target))
    } else {
        let victim = super::table::get(target.id().get());
        victim.owner.filter(|_| victim.tamed).is_some_and(|owner| {
            let Some((kind, pos)) = kind_of(host, mob).zip(target.position(host)) else { return false };
            defender_clears(&snap.relations, &kind, owner, pos.map(|v| v.floor() as i32))
        })
    };
    if clear {
        *event.new_target = None;
    }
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
    if event.source.causing <= 0 || event.source.causing == event.entity {
        return Flow::Continue;
    }
    let animal = event.source.causing as u32;
    let flags = super::table::get(animal);
    let Some(owner) = flags.owner.filter(|_| flags.tamed && !flags.corpse) else { return Flow::Continue };
    let snap = snapshot();
    let blocked = match level.victim().and_then(|v| v.holder()) {
        Some(Holder::Player(player)) => {
            let data = super::SAVED
                .get()
                .and_then(|key| key.get_existing_in(level, Holder::Entity(animal), |v| v.cloned()).ok().flatten())
                .and_then(|data| {
                    let Some(Tag::ByteArray(bytes)) = data.get(&JavaString::from("json")) else { return None };
                    ::serde_json::from_slice::<AnimalData>(bytes).ok()
                });
            blocks_player_damage(snap.as_ref().map(|s| &s.relations), flags, data.as_ref(), Some(player))
        }
        Some(Holder::Entity(victim)) => snap.is_some_and(|snap| {
            let other = super::table::get(victim);
            let side = other.owner.filter(|_| other.tamed).map(Side::from).or_else(|| snap.people.get(&victim).copied());
            blocks_ally_damage(&snap.relations, owner, side)
        }),
        _ => false,
    };
    if blocked { Flow::Cancel } else { Flow::Continue }
}

pub fn reset() {
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = None;
    NOW.store(0, Ordering::Relaxed);
}

/// Probe for `reentry_tests`: what the hooks read takes no state lock.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    let _ = provoked(&Snapshot::default(), id, id.wrapping_add(1));
    let _ = snapshot();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::camp::Camp;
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
