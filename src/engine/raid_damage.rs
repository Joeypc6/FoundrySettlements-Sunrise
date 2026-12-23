//! RAIDS R4: raider damage rules, death, drops and the downed state, on the engine's side. The damage and
//! drop hooks decide at once and never ask for the colony state: [`FIGHT`] is their own, never held across
//! a host call.

use crate::core::downed_fate::{HIT_WINDOW, HitCtx};
use crate::core::raid_fate;
use crate::core::raiders::unit_id;
use crate::core::raids::Note;
use crate::core::body::{Damage, HitKind};
use crate::core::{Hit, Vec3};
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// What the surroundings may do to a raider of a running raid.
#[derive(Clone, Copy)]
struct Env {
    walking: bool,
    floor: f32,
    last: Option<u64>,
}

#[derive(Clone)]
enum CapturedHit {
    Resolved(HitCtx),
    Raw { source: String, weapon: Option<ItemKey>, enchanted: bool, amount: f32, by_kind: Option<EntityTypeKey>, punch: Option<String> },
}

/// By entity id.
static FIGHT: Mutex<BTreeMap<u32, Env>> = Mutex::new(BTreeMap::new());
static RECENT_HITS: Mutex<BTreeMap<u32, Vec<CapturedHit>>> = Mutex::new(BTreeMap::new());
const FIGHT_CAP: usize = 512;

/// Damage that no rule may stop (`/kill` and the void).
const ABSOLUTE: [&str; 2] = ["generic_kill", "out_of_world"];

pub(super) fn raid_unit(id: u32) -> bool {
    super::raiders::loaded().contains(&id) || FIGHT.lock().is_ok_and(|f| f.contains_key(&id))
}

/// What the surroundings' hit of `damage` comes to now; None: nothing at all.
fn weather(env: &mut Env, now: u64, damage: f32, health: f32, max: f32) -> Option<f32> {
    if !env.walking || env.last.is_some_and(|last| now >= last && now < last + raid_fate::ENV_EVERY) {
        return None;
    }
    let dealt = raid_fate::env_hit(damage, health, max, env.floor);
    (dealt > 0.0).then(|| {
        env.last = Some(now);
        dealt
    })
}

/// `living_incoming_damage` of a raider: no friendly fire, harder player hits, a floor under the surroundings.
pub fn incoming(level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    let causing = u32::try_from(event.source.causing).ok().filter(|&c| c > 0);
    if causing.is_some_and(raid_unit) {
        return Flow::Cancel;
    }
    let damage = event.container.new_damage();
    // The crew's fake player is a colonist's hand, which hits as it is.
    let player = matches!(level.causing().and_then(|c| c.holder()), Some(Holder::Player(uuid)) if uuid != super::FAKE_UUID);
    if let (true, Some(attacker)) = (player, causing) {
        static HITS: AtomicU64 = AtomicU64::new(1);
        let roll = HITS.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40;
        if let Some(amount) = raid_fate::thorns(damage, roll) {
            super::raid_world::note(Note::Thorns { attacker, amount });
        }
        if let Some(max) = level.victim().and_then(|v| v.max_health()) {
            let _ = event.container.set_new_damage(raid_fate::player_hit(damage, max));
        }
        return Flow::Continue;
    }
    if causing.is_some() || event.source.direct > 0 || ABSOLUTE.contains(&crate::core::short(event.source.damage_type)) {
        return Flow::Continue;
    }
    let now = level.game_time().unwrap_or(0).max(0) as u64;
    let Some((health, max)) = level.victim().and_then(|v| Some((v.health()?, v.max_health()?))) else { return Flow::Continue };
    let Ok(mut fight) = FIGHT.lock() else { return Flow::Continue };
    let Some(env) = u32::try_from(event.entity).ok().and_then(|id| fight.get_mut(&id)) else { return Flow::Continue };
    match weather(env, now, damage, health, max) {
        Some(dealt) => {
            let _ = event.container.set_new_damage(dealt);
            Flow::Continue
        }
        None => Flow::Cancel,
    }
}

fn push_hit(entity: u32, hit: CapturedHit) {
    if let Ok(mut recent) = RECENT_HITS.lock() {
        if recent.len() >= FIGHT_CAP && !recent.contains_key(&entity) {
            recent.clear();
        }
        let list = recent.entry(entity).or_default();
        list.push(hit);
        if list.len() > HIT_WINDOW {
            list.remove(0);
        }
    }
}

/// `living_damage_post` of a raider: captures weapon info immediately without locking colony state.
pub fn damage_post(level: &dyn HitHost, event: &LivingDamagePostEvent<'_>) {
    let by = u32::try_from(event.source.causing).ok().filter(|&c| c > 0);
    let amount = event.container.new_damage();
    if let Some(attacker) = by {
        if !raid_unit(attacker) {
            let causing = level.causing();
            let by_kind = causing.as_ref().and_then(|c| c.kind());
            let stack = causing.and_then(|c| c.with_hand_item(Hand::Main, |v| v.project()).flatten());
            let weapon = stack.as_ref().map(|s| s.item());
            let enchanted = stack.as_ref().is_some_and(|s| ComponentId::new("minecraft:enchantments").and_then(|c| ItemResource::of(s).component(&c)).is_some());
            push_hit(event.entity as u32, CapturedHit::Raw { source: event.source.damage_type.to_owned(), weapon, enchanted, amount, by_kind, punch: super::unarmed::punch_type(event.entity) });
        }
    }
    super::raid_world::note(Note::Hurt { entity: event.entity as u32, amount, by });
}

/// Records a captured hit for `entity` and queues the raid hurt note.
pub fn damaged(entity: u32, amount: f32, by: Option<u32>, hit: Option<HitCtx>) {
    if let Some(hit) = hit {
        push_hit(entity, CapturedHit::Resolved(hit));
    }
    super::raid_world::note(Note::Hurt { entity, amount, by });
}

fn take_raw_hits(id: u32) -> Vec<CapturedHit> {
    RECENT_HITS.lock().ok().and_then(|mut recent| recent.remove(&id)).unwrap_or_default()
}

pub fn take_hits(host: &dyn ServerHost, level: LevelRef, uuid: u128) -> Vec<HitCtx> {
    let Some(entity) = find(host, level, uuid) else { return Vec::new() };
    take_raw_hits(entity.id().get())
        .into_iter()
        .filter_map(|cap| match cap {
            CapturedHit::Resolved(hit) => Some(hit),
            CapturedHit::Raw { source, weapon, enchanted, amount, by_kind, punch } => {
                let attacker = by_kind.and_then(|k| k.id(host).map(|n| n.as_str().to_owned()));
                if attacker.as_deref().is_some_and(|k| unit_id(k).is_some()) {
                    return None;
                }
                super::weapon_profiles::note_weapon(host, weapon);
                let weapon = weapon.and_then(|k| k.id(host).map(str::to_owned));
                let hit = Hit { raw: amount, fin: amount, source, weapon, attacker, part: None, ray: None, aim: None, from: None };
                // A punch's wound is its arm row's damage type.
                let punched = punch.and_then(|id| super::damage_types::snapshot().get(&id).map(|p| p.injury));
                let kind = punched.unwrap_or_else(|| match super::damage_types::classify(&hit) {
                    HitKind::Wound(damage) => damage,
                    HitKind::Profiled(profile) => profile.injury,
                    HitKind::Diffuse | HitKind::Instant => Damage::Blunt,
                });
                Some(HitCtx { kind, weapon: hit.weapon, amount, enchanted })
            }
        })
        .collect()
}

/// `living_death` of a raider or tier extra: noted for the tick (a kill may come from inside our own tick).
pub fn death(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    let Some(kind) = unit_id(event.kind) else { return };
    if let Ok(mut recent) = RECENT_HITS.lock() {
        recent.remove(&event.entity);
    }
    let Some(entity) = host.entity(event.entity) else { return };
    let Some(uuid) = entity.uuid(host) else { return };
    let at = entity.position(&*host);
    let by = (event.source.causing > 0).then(|| host.entity(event.source.causing as u32).and_then(|e| e.uuid(host))).flatten();
    died(uuid, kind, at, by);
}

pub fn died(uuid: u128, kind: &'static str, at: Option<Vec3>, by: Option<u128>) {
    super::raid_world::note(Note::Died { uuid, kind, at, by });
}

fn loot_table(kind: &str) -> String {
    format!("foundry_settlements:entities/{}", crate::core::short(kind))
}

/// `living_drops` of a raider: the unit's loot table in place of everything the template would drop.
pub fn drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
    event.drops.clear();
    let Some(entity) = host.entity(event.entity) else { return Flow::Continue };
    let Some(at) = entity.position(&*host) else { return Flow::Continue };
    let (Ok(table), Ok(damage_type)) = (Identifier::parse(&loot_table(event.kind)), Identifier::parse(event.source.damage_type)) else { return Flow::Continue };
    let party = |host: &dyn ServerHost, id: i32| u32::try_from(id).ok().filter(|&i| i > 0).and_then(|i| host.entity(i));
    let causing = party(&*host, event.source.causing);
    let direct = party(&*host, event.source.direct);
    let player = causing.filter(|_| event.recently_hit).and_then(|c| c.uuid(host)).and_then(|u| host.player(u));
    match entity.roll_death_loot(host, Some(&table), LootDamageSource::new(&damage_type, causing, direct), player) {
        Ok(stacks) => event.drops.extend(stacks.into_iter().map(|stack| ItemDrop::new(stack, at, [0.0, 0.2, 0.0], 10))),
        Err(e) => log::warn!("foundry: {} was not rolled: {e:?}", loot_table(event.kind)),
    }
    Flow::Continue
}

/// R4's half of a note, with the state free.
pub fn apply(host: &mut dyn ServerHost, note: Note) {
    match note {
        Note::Died { uuid, kind, at, .. } => {
            let now = host.level(super::DIMENSION).and_then(|l| l.game_time(&*host)).unwrap_or(0).max(0) as u64;
            super::raid_world::each_camp(|camp| raid_fate::died(camp, uuid, kind, at, now));
        }
        Note::Captured { uuid } => super::raid_world::each_camp(|camp| raid_fate::captured(camp, uuid)),
        Note::Hurt { .. } | Note::Joined { .. } => {}
        Note::Thorns { attacker, amount } => {
            if let Some(attacker) = host.entity(attacker) {
                let _ = attacker.hurt(host, "minecraft:thorns", amount, None, None);
            }
        }
    }
}

fn find(host: &dyn ServerHost, level: LevelRef, uuid: u128) -> Option<EntityRef> {
    level.entity_by_uuid(host, EntityUuid(uuid))
}

pub fn health(host: &dyn ServerHost, level: LevelRef, uuid: u128) -> Option<(f32, f32)> {
    let living = host.living(find(host, level, uuid)?)?;
    Some((living.health(host)?, living.max_health(host)?))
}

/// Downed: no AI, no target, lying; or up again.
pub fn down(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, down: bool) {
    let Some(entity) = find(&*host, level, uuid) else { return };
    if let Some(mob) = host.mob(entity) {
        if down {
            let _ = mob.set_target(host, None);
            let _ = mob.stop(host);
        }
        let _ = mob.set_no_ai(host, down);
    }
    if down {
        super::raider_goals::forget(entity.id().get());
    }
    super::prone::lie(&mut super::prone::Mob { host, entity }, down, false);
}

pub fn kill(host: &mut dyn ServerHost, level: LevelRef, uuid: u128) {
    if let Some(entity) = find(&*host, level, uuid) {
        let _ = entity.kill(host);
    }
}

pub fn rules(host: &dyn ServerHost, level: LevelRef, uuid: u128, walking: bool, floor: f32) {
    let Some(entity) = level.entity_by_uuid(host, EntityUuid(uuid)) else { return };
    let Ok(mut fight) = FIGHT.lock() else { return };
    if fight.len() >= FIGHT_CAP {
        fight.clear();
    }
    let env = fight.entry(entity.id().get()).or_insert(Env { walking, floor, last: None });
    (env.walking, env.floor) = (walking, floor);
}

pub fn speed(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, ticks: i32) {
    let Some(living) = find(&*host, level, uuid).and_then(|e| host.living(e)) else { return };
    if let Some(key) = host.effect_key("minecraft:speed") {
        let _ = living.add_effect(host, &ActiveEffect::new(key, ticks, 1, false, true, true));
    }
}

pub fn carry(host: &mut dyn ServerHost, level: LevelRef, carrier: u128, ally: u128) -> bool {
    let (Some(carrier), Some(ally)) = (find(&*host, level, carrier), find(&*host, level, ally)) else { return false };
    ally.start_riding(host, carrier, true).is_ok()
}

pub fn dismount(host: &mut dyn ServerHost, level: LevelRef, ally: u128) {
    if let Some(ally) = find(&*host, level, ally) {
        let _ = ally.stop_riding(host);
    }
}

/// The server stopped: entity ids start again.
pub fn reset() {
    if let Ok(mut fight) = FIGHT.lock() {
        fight.clear();
    }
    if let Ok(mut recent) = RECENT_HITS.lock() {
        recent.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surroundings_wait_for_the_march_and_come_at_intervals() {
        let mut env = Env { walking: false, floor: 0.3, last: None };
        assert_eq!(weather(&mut env, 100, 5.0, 20.0, 20.0), None, "camping");
        env.walking = true;
        assert_eq!(weather(&mut env, 100, 5.0, 20.0, 20.0), Some(5.0));
        assert_eq!(weather(&mut env, 129, 5.0, 15.0, 20.0), None, "once in 30 ticks");
        assert_eq!(weather(&mut env, 130, 50.0, 15.0, 20.0), Some(9.0), "never below 30% of 20");
        assert_eq!(weather(&mut env, 200, 5.0, 6.0, 20.0), None);
        assert_eq!(env.last, Some(130), "a hit that deals nothing starts no wait");
    }

    #[test]
    fn every_raider_has_its_own_loot_table() {
        for (kind, ..) in crate::core::raids::RAIDERS {
            let name = crate::core::short(kind);
            assert_eq!(loot_table(kind), format!("foundry_settlements:entities/{name}"));
            let path = format!("{}/data/foundry_settlements/loot_table/entities/{name}.json", env!("CARGO_MANIFEST_DIR"));
            assert!(std::path::Path::new(&path).is_file(), "{path}");
        }
    }

    #[test]
    fn captured_hits_keep_weapon_and_cap_to_window() {
        let id = 42_001;
        let _ = take_raw_hits(id);
        let mk = |w: &str, enchanted: bool, amount: f32| HitCtx {
            weapon: Some(w.to_owned()),
            kind: Damage::Cut,
            amount,
            enchanted,
        };
        damaged(id, 4.0, Some(7), Some(mk("minecraft:wooden_sword", false, 4.0)));
        damaged(id, 6.0, Some(7), Some(mk("minecraft:iron_sword", false, 6.0)));
        damaged(id, 7.0, Some(7), Some(mk("minecraft:diamond_sword", false, 7.0)));
        damaged(id, 9.0, Some(7), Some(mk("minecraft:diamond_sword", true, 9.0)));
        let got: Vec<HitCtx> = take_raw_hits(id)
            .into_iter()
            .filter_map(|c| match c {
                CapturedHit::Resolved(h) => Some(h),
                CapturedHit::Raw { .. } => None,
            })
            .collect();
        assert_eq!(got.len(), HIT_WINDOW);
        assert_eq!(got[0].weapon.as_deref(), Some("minecraft:iron_sword"));
        assert_eq!(got[2].weapon.as_deref(), Some("minecraft:diamond_sword"));
        assert!(got[2].enchanted);
        assert!(take_raw_hits(id).is_empty());
    }
}
