//! RAIDS R1: the raider entity types (data: `sunrise/entity_type`) in the world: spawned with
//! their stats and gear ([`crate::core::raiders`]), their goals, their experience, and the
//! `living_conversion_pre` and `finalize_spawn` vetoes that keep the zombie and skeleton templates'
//! own spawn rules off them (RAIDS 9).
//!
//! Nothing here reads the colony state: the join hook fires inside spawns the level tick makes.

use crate::core::raid_camp;
use crate::core::raiders::{self, Hand, Loadout, Piece};
use crate::core::raids::{self, Role, Spawn};
use crate::core::{Pos, beauty, garments};
use mod_api::*;
use std::collections::BTreeSet;
use std::sync::Mutex;

/// Marks a raider the debug command spawned: its drops are the PC probe's.
pub const PROBE_TAG: &str = "foundry_raid_probe";
/// Marks a raider spawned by a world-gen camp spawner (RAIDS R9): base stats/gear, `CampWalkAI`, no raid ties.
pub const CAMP_TAG: &str = "foundry_camp_raider";

/// Raiders loaded now, by entity id (for the look sync).
static LOADED: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
/// Raiders just born from a world-gen spawner in `finalize_spawn`, waiting for `entity_join_level`.
static SPAWNER_BORN: Mutex<Vec<(&'static str, [f64; 3])>> = Mutex::new(Vec::new());
const SPAWNER_BORN_CAP: usize = 64;

/// The raiders whose type file copies the skeleton; the rest copy the zombie.
const SKELETONS: [&str; 9] = [
    "foundry_settlements:archerbarbarian",
    "foundry_settlements:archerpirate",
    "foundry_settlements:archermummy",
    "foundry_settlements:pharao",
    "foundry_settlements:norsemenarcher",
    "foundry_settlements:amazon",
    "foundry_settlements:amazonchief",
    crate::core::mobs::constructs::ARC_MARKSMAN,
    crate::core::mobs::constructs::SIEGE_BOMBARD,
];

fn template(kind: &str) -> &'static str {
    if SKELETONS.contains(&kind) { "minecraft:skeleton" } else { "minecraft:zombie" }
}

pub(crate) fn declare_entity_attributes(r: &mut dyn EntityAttributesRegistrar) {
    // A type only its JSON file defines has no attribute row, so armour and the marker range cannot be written.
    for (kind, ..) in raids::RAIDERS {
        // A refusal fails the mod's load by itself.
        let _ = r.declare_entity_attributes(kind, template(kind), Vec::new());
    }
    let _ = r.declare_entity_attributes(crate::core::turned::ENTITY, "minecraft:skeleton", Vec::new());
}

pub fn register(r: &mut dyn Registrar) {
    declare_entity_attributes(r);
    super::raider_render::register(r);
    super::raider_body::register(r);
    super::gear::register(r);
}

/// Spawns one raider (or a vanilla extra) with what its raid gives it, and its rider; their UUIDs in
/// that order, none where the game refuses (peaceful).
pub fn spawn(host: &mut dyn ServerHost, level: LevelRef, raider: &Spawn) -> Vec<u128> {
    let Some(entity) = level.spawn_mob(host, raider.kind, raider.at, SpawnReason::Event) else { return Vec::new() };
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_persistence_required(host);
    }
    equip(host, entity, raider);
    behave(host, entity, raider.kind);
    super::mobs::illagers::hunt_colonists(host, entity, raider.kind);
    let Some(uuid) = entity.uuid(host) else { return Vec::new() };
    let mut spawned = vec![uuid];
    // A ravager's rider spawns with it and mounts.
    if let Some(rider) = raider.rider {
        let rider = Spawn { kind: rider, rider: None, elite: false, ..raider.clone() };
        if let Some(&uuid) = spawn(host, level, &rider).first() {
            spawned.push(uuid);
            if let Some(rider) = level.entity_by_uuid(host, EntityUuid(uuid)) {
                if let Err(e) = rider.start_riding(host, entity, true) {
                    log::warn!("foundry: a raider could not mount: {e:?}");
                }
            }
        }
    }
    spawned
}

/// A persistent defender with camp gear that strolls around `at`, on no raid roster.
pub fn spawn_camp(host: &mut dyn ServerHost, level: LevelRef, kind: &'static str, at: [i32; 3]) -> Option<u128> {
    let pos = [f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5];
    let &uuid = spawn(host, level, &raid_camp::camp_spawn(kind, pos)).first()?;
    let entity = level.entity_by_uuid(&*host, EntityUuid(uuid))?;
    let _ = entity.add_tag(host, CAMP_TAG);
    strip_vanilla_stroll(host, entity);
    super::raider_goals::register_camp(entity.id().get(), at);
    Some(uuid)
}

/// Roots a camp defender on its post: no walking (the stats are saved with the entity) and no knockback.
pub fn hold_post(host: &mut dyn ServerHost, level: LevelRef, uuid: u128) {
    let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) else { return };
    if let Some(living) = host.living(entity) {
        for (attribute, value) in [("minecraft:movement_speed", 0.0), ("minecraft:knockback_resistance", 1.0)] {
            if !living.set_attribute_base(host, attribute, value) {
                log::warn!("foundry: a posted defender has no {attribute}");
            }
        }
    }
    super::raider_goals::forget(entity.id().get());
}

/// Stats, gear, spawn protection and (for raid chiefs) the locator-bar marker.
fn equip(host: &mut dyn ServerHost, entity: EntityRef, raider: &Spawn) {
    equip_inner(host, entity, raider, true);
}

fn equip_inner(host: &mut dyn ServerHost, entity: EntityRef, raider: &Spawn, mark_chief: bool) {
    let Some(living) = host.living(entity) else { return };
    let Some(stats) = raiders::stats(raider.kind, raider.level, raider.diff_mod, raider.elite) else { return };
    for (attribute, value) in [
        ("minecraft:max_health", stats.health),
        ("minecraft:armor", stats.armour),
        ("minecraft:attack_damage", stats.damage),
        ("minecraft:movement_speed", stats.speed),
        ("minecraft:follow_range", stats.follow_range),
    ] {
        if !living.set_attribute_base(host, attribute, value) {
            log::warn!("foundry: {} has no {attribute}", raider.kind);
        }
    }
    let _ = living.set_health(host, stats.health as f32);
    // The captain's set: either of the two, by where it appeared.
    let second = (raider.at[0].floor() as i64 ^ raider.at[2].floor() as i64) & 1 == 1;
    if raids::raider(raider.kind).is_none() {
        // Vanilla units keep their own gear.
        protect(host, living, mark_chief && raider.elite && raids::member(raider.kind).is_some_and(|r| r.1 == Role::Chief));
        return;
    }
    let Loadout { hand, armour } = raiders::loadout(raider.kind, raider.tier, second);
    let held = hand.and_then(|h| hand_stack(&*host, h));
    // Every slot is written: what the template might have put there goes.
    let pieces = armour.map(|p| p.and_then(|p| armour_stack(&*host, p)));
    let slots = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];
    for (slot, stack) in std::iter::once((EquipmentSlot::MainHand, held)).chain(slots.into_iter().zip(pieces)) {
        if let Err(e) = living.set_equipment(host, slot, stack) {
            log::warn!("foundry: {} could not wear {slot:?}: {e:?}", raider.kind);
        }
    }
    protect(host, living, mark_chief && raids::raider(raider.kind).is_some_and(|r| r.1 == Role::Chief));
}

fn protect(host: &mut dyn ServerHost, living: LivingRef, chief: bool) {
    let resistance = host.effect_key("minecraft:resistance");
    if let Some(key) = resistance {
        let _ = living.add_effect(host, &ActiveEffect::new(key, raiders::SPAWN_PROTECTION, 4, false, false, false));
    }
    if chief {
        if !living.set_attribute_base(host, "minecraft:waypoint_transmit_range", raiders::MARKER_RANGE) {
            log::warn!("foundry: a raid chief has no minecraft:waypoint_transmit_range");
        }
        let _ = living.set_waypoint_color(host, Some(raiders::MARKER_COLOUR));
    }
}

pub(super) fn stack(host: &dyn Host, id: &str) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(id).ok()?)?;
    ItemStack::new(key, 1)
}

/// `stack` with one component set; unchanged (and logged) where the game refuses the value.
pub(super) fn with(host: &dyn Host, stack: ItemStack, id: &str, value: Tag) -> ItemStack {
    let Some(component) = ComponentId::new(id) else { return stack };
    match ItemResource::of(&stack).with_component(host, &component, value) {
        Ok(r) => r.to_stack(stack.count()).unwrap_or(stack),
        Err(e) => {
            log::warn!("foundry: {id} was refused: {e:?}");
            stack
        }
    }
}

pub(super) fn hand_stack(host: &dyn Host, hand: Hand) -> Option<ItemStack> {
    let mut out = stack(host, hand.item)?;
    // The raider's own damage is all of its damage: the weapon adds none.
    out = with(host, out, "minecraft:attribute_modifiers", Tag::List(Vec::new()));
    if let Some(model) = hand.model {
        out = with(host, out, "minecraft:item_model", Tag::String(model.into()));
    }
    if let Some((enchantment, level)) = hand.enchant {
        out = with(host, out, "minecraft:enchantments", Tag::compound([(enchantment, Tag::Int(i32::from(level)))]));
    }
    Some(out)
}

pub(super) fn armour_stack(host: &dyn Host, piece: Piece) -> Option<ItemStack> {
    let out = stack(host, piece.item)?;
    Some(match piece.quality {
        Some(q) => super::stack_quality::with_quality(host, out, quality(q)),
        None => out,
    })
}

/// The evolution table speaks the buildings' quality scale; garments carry their own, in the same order.
fn quality(q: beauty::Quality) -> garments::Quality {
    garments::Quality::ALL[(q as usize).min(garments::Quality::ALL.len() - 1)]
}

/// Raiders hunt players and colonists, a construct only whom `constructs::sync` picks (never mind the sun, wolves or the template's other prey).
/// Goals are not saved, so this runs at every join and may run twice.
pub(super) fn behave(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if raids::raider(kind).is_none() && kind != crate::core::turned::ENTITY {
        return;
    }
    let Some(mob) = host.mob(entity) else { return };
    super::raider_goals::door_paths(host, mob);
    let _ = mob.remove_target_goal(host, "nearest_target");
    if !crate::core::mobs::constructs::is_construct(kind) {
        let hunt = |prey| GoalSpec::NearestTarget { prey, must_see: false, must_reach: false, interval: 10 };
        let _ = mob.add_target_goal(host, 2, &hunt(MobFilter::Player));
        let _ = mob.add_target_goal(host, 3, &hunt(MobFilter::Species(vec![super::COLONIST.to_owned()])));
    }
    for goal in ["flee_sun", "restrict_sun", "avoid_entity"] {
        let _ = mob.remove_goal(host, goal);
    }
}

fn block_pos(at: [f64; 3]) -> Pos {
    [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32]
}

fn note_spawner_born(kind: &'static str, pos: [f64; 3]) {
    if let Ok(mut born) = SPAWNER_BORN.lock() {
        if born.len() >= SPAWNER_BORN_CAP {
            born.remove(0);
        }
        born.push((kind, pos));
    }
}

fn take_spawner_born(kind: &'static str, pos: [f64; 3]) -> bool {
    let Ok(mut born) = SPAWNER_BORN.lock() else { return false };
    let found = born.iter().position(|(k, at)| {
        *k == kind && at.iter().zip(pos).all(|(a, b)| (a - b).abs() < 0.05)
    });
    found.map(|i| born.remove(i)).is_some()
}

fn strip_vanilla_stroll(host: &mut dyn ServerHost, entity: EntityRef) {
    if let Some(mob) = host.mob(entity) {
        for goal in ["water_avoiding_random_stroll", "random_stroll"] {
            let _ = mob.remove_goal(host, goal);
        }
    }
}

/// A raider came into a level (spawned or loaded).
pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if kind == crate::core::turned::ENTITY {
        if let Ok(mut loaded) = LOADED.lock() {
            loaded.insert(entity.id().get());
        }
        behave(host, entity, crate::core::turned::ENTITY);
        return;
    }
    let Some(static_kind) = raids::raider_id(kind) else { return };
    if let Ok(mut loaded) = LOADED.lock() {
        loaded.insert(entity.id().get());
    }
    behave(host, entity, static_kind);
    let Some(pos) = entity.position(&*host) else { return };
    if take_spawner_born(static_kind, pos) {
        let _ = entity.add_tag(host, CAMP_TAG);
        if let Some(mob) = host.mob(entity) {
            let _ = mob.set_persistence_required(host);
        }
        equip_inner(host, entity, &raid_camp::camp_spawn(static_kind, pos), false);
        strip_vanilla_stroll(host, entity);
        super::raider_goals::register_camp(entity.id().get(), block_pos(pos));
    } else if entity.tags(&*host).is_some_and(|t| t.contains(CAMP_TAG)) {
        strip_vanilla_stroll(host, entity);
        super::raider_goals::register_camp(entity.id().get(), block_pos(pos));
    }
}

/// The ids of the raiders that have joined since the server started.
pub fn loaded() -> Vec<u32> {
    LOADED.lock().map(|l| l.iter().copied().collect()).unwrap_or_default()
}

/// One of them is gone.
pub fn forget(id: u32) {
    super::raider_goals::forget(id);
    super::raid_damage::forget(id);
    if let Ok(mut loaded) = LOADED.lock() {
        loaded.remove(&id);
    }
}

pub fn reset() {
    super::raider_goals::reset();
    if let Ok(mut loaded) = LOADED.lock() {
        loaded.clear();
    }
    if let Ok(mut born) = SPAWNER_BORN.lock() {
        born.clear();
    }
}

/// `living_conversion_pre`: a raider never converts.
pub fn conversion(kind: &str) -> Flow {
    if raids::raider(kind).is_some() || kind == crate::core::turned::ENTITY { Flow::Cancel } else { Flow::Continue }
}

/// `finalize_spawn`: no template roll (a baby, a jockey, random gear) reaches a raider;
/// spawner-born raiders are noted so `joined` equips them as world-gen camp raiders (RAIDS R9).
pub fn finalize(kind: &str, reason: SpawnReason, pos: [f64; 3]) -> Flow {
    if let Some(static_kind) = raids::raider_id(kind) {
        if matches!(reason, SpawnReason::Spawner) {
            note_spawner_born(static_kind, pos);
        }
    }
    conversion(kind)
}

/// `living_experience_drop`: every raider gives the same.
pub fn experience(kind: &str, amount: &mut i32) {
    if raids::raider(kind).is_some() || kind == crate::core::turned::ENTITY {
        *amount = raiders::XP;
    }
}

/// Where raiders have just killed something (see [`killed`]).
static SLAIN: Mutex<Vec<[f64; 3]>> = Mutex::new(Vec::new());

fn note_slain(at: [f64; 3]) {
    if let Ok(mut slain) = SLAIN.lock() {
        if slain.len() >= 16 {
            slain.remove(0);
        }
        slain.push(at);
    }
}

/// `living_death`: remembers where a raider killed something. The zombie template raises a zombie
/// villager from a villager (a colonist is one underneath) it kills; a raider is no zombie.
pub fn killed(host: &dyn Host, event: &LivingDeathEvent<'_>) {
    let Some(killer) = u32::try_from(event.source.causing).ok().filter(|&id| id > 0).and_then(|id| host.entity(id)) else { return };
    let killer_kind = super::kind_of(host, killer);
    if raids::raider(&killer_kind).is_none() && killer_kind != crate::core::turned::ENTITY {
        return;
    }
    if let Some(at) = host.entity(event.entity).and_then(|e| e.position(host)) {
        note_slain(at);
    }
}

/// `finalize_spawn`: whether this is the zombie villager rising from a raider's kill, which must not.
pub fn risen(kind: &str, reason: SpawnReason, pos: [f64; 3]) -> bool {
    if kind != "minecraft:zombie_villager" || !matches!(reason, SpawnReason::Conversion) {
        return false;
    }
    let Ok(mut slain) = SLAIN.lock() else { return false };
    let found = slain.iter().position(|at| at.iter().zip(pos).all(|(a, b)| (a - b).abs() < 0.01));
    found.map(|i| slain.remove(i)).is_some()
}

/// `living_drops` of a debug-spawned raider (PC probe): its rolled drops become one emerald, which
/// shows whether a replaced list is what falls. True when it did.
pub fn probe_drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> bool {
    let Some(entity) = host.entity(event.entity) else { return false };
    if !entity.tags(&*host).is_some_and(|t| t.contains(PROBE_TAG)) {
        return false;
    }
    let (Some(emerald), Some(at)) = (stack(&*host, "minecraft:emerald"), entity.position(&*host)) else { return false };
    event.drops.clear();
    event.drops.push(ItemDrop::new(emerald, at, [0.0, 0.2, 0.0], 10));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_declared_attribute_row_matches_the_raiders_type_file() {
        for (kind, ..) in raids::RAIDERS {
            let name = kind.strip_prefix("foundry_settlements:").unwrap();
            let path = format!("{}/data/foundry_settlements/sunrise/entity_type/{name}.json", env!("CARGO_MANIFEST_DIR"));
            let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            assert_eq!(file["template"], template(kind), "{kind}");
            assert!(file.get("attributes").is_none(), "{kind}: the declared row replaces the file's attributes");
        }
        assert!(SKELETONS.iter().all(|k| raids::raider(k).is_some()));
    }

    #[test]
    fn no_zombie_villager_rises_from_a_raiders_kill() {
        let at = [12.5, 64.0, -3.5];
        note_slain(at);
        assert!(!risen("minecraft:zombie_villager", SpawnReason::Command, at), "a summoned one stays");
        assert!(!risen("minecraft:zombie", SpawnReason::Conversion, at));
        assert!(!risen("minecraft:zombie_villager", SpawnReason::Conversion, [0.0, 64.0, 0.0]), "another zombie's kill");
        assert!(risen("minecraft:zombie_villager", SpawnReason::Conversion, at));
        assert!(!risen("minecraft:zombie_villager", SpawnReason::Conversion, at), "once");
    }

    #[test]
    fn spawner_born_raider_is_noted_and_consumed_once() {
        let pos = [42.5, 65.0, -18.5];
        assert!(matches!(finalize("foundry_settlements:barbarian", SpawnReason::Event, pos), Flow::Cancel));
        assert!(!take_spawner_born("foundry_settlements:barbarian", pos), "raid spawns are not camp raiders");
        assert!(matches!(finalize("foundry_settlements:barbarian", SpawnReason::Spawner, pos), Flow::Cancel));
        assert!(!take_spawner_born("foundry_settlements:pirate", pos), "different type");
        assert!(take_spawner_born("foundry_settlements:barbarian", pos), "spawner raider matched");
        assert!(!take_spawner_born("foundry_settlements:barbarian", pos), "consumed once");
    }
}
