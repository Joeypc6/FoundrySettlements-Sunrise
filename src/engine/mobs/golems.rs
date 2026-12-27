use crate::core::animals::{Owner, TAG_TAMED};
use crate::core::camp::block_of;
use crate::core::claims::{Claim, chunk};
use crate::core::mobs::{GolemKind, Note, golems as core};
use crate::core::permissions::Action;
use crate::core::{Pos, Reason};
use crate::engine::state::State;
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, RwLock};

const TURRET_SIGHT: f64 = 16.0;

#[derive(Clone, Copy, Debug)]
struct PumpkinNote {
    player: u128,
    pos: Pos,
    tick: u64,
}

static PUMPKINS: Mutex<Vec<PumpkinNote>> = Mutex::new(Vec::new());
static SNAPSHOT: RwLock<Vec<(u32, Claim)>> = RwLock::new(Vec::new());
static TURRETS: Mutex<Option<Turrets>> = Mutex::new(None);

#[derive(Clone, Copy)]
struct SnowPost {
    post: Pos,
    burning: bool,
}

// Read by damage hooks without the state lock.
#[derive(Default)]
struct Turrets {
    posts: HashMap<u32, SnowPost>,
    hostiles: HashSet<u32>,
    slowed: Vec<u32>,
    melts: bool,
}

fn with_turrets<R>(f: impl FnOnce(&mut Turrets) -> R) -> R {
    let mut guard = TURRETS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Turrets::default))
}

fn post_of(host: &dyn Host, entity: EntityRef) -> Option<Pos> {
    entity.tags(host)?.iter_utf16().map(String::from_utf16_lossy).find_map(|t| core::parse_post_tag(&t))
}

fn station(host: &mut dyn ServerHost, entity: EntityRef, post: Pos) {
    if let Some(mob) = host.mob(entity) {
        let _ = mob.restrict_to(host, post, 0);
    }
    with_turrets(|t| t.posts.insert(entity.id().get(), SnowPost { post, burning: false }));
}

fn claim_block_radius(claim: &Claim) -> i32 {
    claim.radius.max(1) * 16
}

fn claimed_chunk(claim: &Claim, pos: [i32; 2]) -> bool {
    let heart = chunk(claim.heart());
    let radius = i64::from(claim.radius);
    (i64::from(pos[0]) - i64::from(heart[0])).abs() <= radius && (i64::from(pos[1]) - i64::from(heart[1])).abs() <= radius
}

fn player_created_of(nbt: &Compound) -> Option<bool> {
    match nbt.get(&JavaString::from("PlayerCreated")) {
        Some(Tag::Byte(b)) => Some(*b != 0),
        _ => None,
    }
}

fn record_pumpkin(player: u128, pos: Pos, tick: u64) {
    let mut notes = PUMPKINS.lock().unwrap_or_else(|e| e.into_inner());
    notes.retain(|n| tick.saturating_sub(n.tick) <= core::PUMPKIN_TICKS);
    notes.push(PumpkinNote { player, pos, tick });
}

fn match_pumpkin(golem_pos: [f64; 3], now: u64) -> Option<u128> {
    let mut notes = PUMPKINS.lock().unwrap_or_else(|e| e.into_inner());
    notes.retain(|n| now.saturating_sub(n.tick) <= core::PUMPKIN_TICKS);
    let idx = notes.iter().rposition(|n| core::pumpkin_matches(n.pos, n.tick, golem_pos, now))?;
    Some(notes.remove(idx).player)
}

fn claim_for_builder(player: u128, pos: Pos) -> Option<(u32, Claim)> {
    let snap = SNAPSHOT.read().unwrap_or_else(|e| e.into_inner());
    snap.iter()
        .find(|(_, c)| c.holds(pos) && c.admits(player) && c.can(player, Action::ManageHuts))
        .cloned()
}

fn claim_by_colony(colony_id: u32) -> Option<Claim> {
    let snap = SNAPSHOT.read().unwrap_or_else(|e| e.into_inner());
    snap.iter().find(|(id, _)| *id == colony_id).map(|(_, c)| c.clone())
}

pub(crate) fn adopt_colony_golem(host: &mut dyn ServerHost, entity: EntityRef, colony_id: u32, claim: &Claim) {
    let mut data = crate::engine::animals::read(host, entity).unwrap_or_default();
    data.owner = Some(Owner::Colony(colony_id));
    let _ = crate::engine::animals::write(host, entity, &data);
    crate::engine::animals::table::set_tamed(host, entity, Some(Owner::Colony(colony_id)));
    if let Some(mob) = host.mob(entity) {
        let _ = mob.restrict_to(host, claim.heart(), claim_block_radius(claim));
    }
}

pub(crate) fn spawn_colony_golem(
    host: &mut dyn ServerHost,
    level: LevelRef,
    colony_id: u32,
    claim: &Claim,
    kind: GolemKind,
    pos: Pos,
) -> Result<EntityRef, Reason> {
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]), f64::from(pos[2]) + 0.5];
    let entity = level
        .spawn_mob(host, core::kind_id(kind), at, SpawnReason::Event)
        .ok_or_else(|| Reason::Refused("could not spawn golem".into()))?;
    if kind == GolemKind::Iron {
        let mut nbt = Compound::new();
        nbt.insert(JavaString::from("PlayerCreated"), Tag::Byte(1));
        let _ = entity.merge_nbt(host, nbt);
    }
    adopt_colony_golem(host, entity, colony_id, claim);
    if kind == GolemKind::Snow {
        let _ = entity.add_tag(host, &core::post_tag(pos));
        station(host, entity, pos);
    }
    Ok(entity)
}

pub(crate) fn colony_golems(
    host: &mut dyn ServerHost,
    level: LevelRef,
    colony_id: u32,
    claim: &Claim,
) -> Vec<(EntityRef, u128, String, [f64; 3], f32, f32)> {
    let Some((min_y, height)) = level.height(&*host) else {
        return Vec::new();
    };
    let mut chunks = Vec::new();
    let _ = level.visit_loaded_chunks(&*host, &mut |c| {
        if claimed_chunk(claim, c.pos()) && c.loaded(&*host) && c.status(&*host) == Some(ChunkStatus::Full) {
            chunks.push(c.pos());
        }
        std::ops::ControlFlow::Continue(())
    });
    let mut candidates = Vec::new();
    for cpos in chunks {
        let x = f64::from(cpos[0]) * 16.0;
        let z = f64::from(cpos[1]) * 16.0;
        let _ = level.visit_entities_in(
            &*host,
            [x, f64::from(min_y), z],
            [x + 16.0, f64::from(min_y) + f64::from(height), z + 16.0],
            &mut |entity| {
                if entity.is_alive(&*host) != Some(true) || host.living(entity).is_none() {
                    return std::ops::ControlFlow::Continue(());
                }
                let kind = crate::engine::kind_of(&*host, entity);
                if !core::is_golem(&kind) {
                    return std::ops::ControlFlow::Continue(());
                }
                let Some(pos) = entity.position(&*host).filter(|p| p.iter().all(|v| v.is_finite())) else {
                    return std::ops::ControlFlow::Continue(());
                };
                let bp = block_of(pos);
                if chunk(bp) != cpos || !claim.holds(bp) {
                    return std::ops::ControlFlow::Continue(());
                }
                candidates.push((entity, kind, pos));
                std::ops::ControlFlow::Continue(())
            },
        );
    }
    let mut out = Vec::new();
    for (entity, kind, pos) in candidates {
        let owner = crate::engine::animals::table::get(entity.id().get())
            .owner
            .or_else(|| crate::engine::animals::read(host, entity).and_then(|d| d.owner));
        if owner != Some(Owner::Colony(colony_id)) {
            continue;
        }
        let Some(uuid) = entity.uuid(host) else { continue };
        let Some(living) = host.living(entity) else { continue };
        let (Some(health), Some(max_health)) = (living.health(&*host), living.max_health(&*host)) else {
            continue;
        };
        out.push((entity, uuid, kind, pos, health, max_health));
    }
    out
}

pub(crate) fn count_colony_golems(host: &mut dyn ServerHost, level: LevelRef, colony_id: u32, claim: &Claim) -> usize {
    colony_golems(host, level, colony_id, claim).len()
}

pub(crate) fn repair_colony_golem(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, amount: f32) -> Result<bool, Reason> {
    let entity = level.entity_by_uuid(&*host, EntityUuid(uuid)).ok_or(Reason::Unloaded)?;
    if entity.is_alive(&*host) != Some(true) || crate::engine::kind_of(&*host, entity) != core::IRON_GOLEM {
        return Err(Reason::Refused("golem unavailable".into()));
    }
    let living = host.living(entity).ok_or(Reason::Unloaded)?;
    let (Some(hp), Some(max_hp)) = (living.health(&*host), living.max_health(&*host)) else {
        return Err(Reason::Unloaded);
    };
    if hp >= max_hp {
        return Ok(false);
    }
    if living.heal(host, amount) {
        Ok(true)
    } else {
        Err(Reason::Refused("could not repair golem".into()))
    }
}

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    let snap: Vec<(u32, Claim)> = state.camps.iter().map(|c| (c.colony_id, Claim::of(c))).collect();
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = snap;
    if now % 20 == 0 {
        PUMPKINS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|n| now.saturating_sub(n.tick) <= 2);
    }
    with_turrets(|t| t.melts = state.rules.snow_golem_melts);
    slow_hit(host);
    if now % 10 == 0 {
        tick_turrets(host, level);
    }
}

fn slow_hit(host: &mut dyn ServerHost) {
    let slowed = with_turrets(|t| std::mem::take(&mut t.slowed));
    if slowed.is_empty() {
        return;
    }
    let Some(key) = host.effect_key("minecraft:slowness") else { return };
    for id in slowed {
        if let Some(living) = host.entity(id).and_then(|e| host.living(e)) {
            let _ = living.add_effect(host, &ActiveEffect::new(key, core::SLOW_TICKS, 0, false, true, true));
        }
    }
}

pub(in crate::engine) fn is_hostile_target(host: &dyn Host, entity: EntityRef) -> bool {
    let kind = crate::engine::kind_of(host, entity);
    if crate::core::raids::raider(&kind).is_some() || kind == crate::core::turned::ENTITY {
        return true;
    }
    let flags = crate::engine::animals::table::get(entity.id().get());
    entity.classification(host) == Some(MobCategory::Monster) && !flags.tamed && !flags.calm
}

fn tick_turrets(host: &mut dyn ServerHost, level: LevelRef) {
    let posts: Vec<(u32, Pos)> = with_turrets(|t| t.posts.iter().map(|(&id, s)| (id, s.post)).collect());
    let mut hostiles = HashSet::new();
    for (id, post) in posts {
        let Some(entity) = host.entity(id).filter(|e| e.is_alive(&*host) == Some(true)) else {
            with_turrets(|t| t.posts.remove(&id));
            continue;
        };
        let burning = entity.is_on_fire(&*host) == Some(true);
        with_turrets(|t| t.posts.insert(id, SnowPost { post, burning }));
        let Some(at) = entity.position(&*host) else { continue };
        if core::off_post(post, at) {
            if let Some(mob) = host.mob(entity) {
                let _ = mob.move_to(host, [f64::from(post[0]) + 0.5, f64::from(post[1]), f64::from(post[2]) + 0.5], 1.0);
            }
        }
        let min = [at[0] - TURRET_SIGHT, at[1] - 8.0, at[2] - TURRET_SIGHT];
        let max = [at[0] + TURRET_SIGHT, at[1] + 8.0, at[2] + TURRET_SIGHT];
        let view: &dyn Host = &*host;
        let _ = level.visit_entities_in(view, min, max, &mut |e| {
            if is_hostile_target(view, e) {
                hostiles.insert(e.id().get());
            }
            std::ops::ControlFlow::Continue(())
        });
    }
    with_turrets(|t| t.hostiles = hostiles);
}

/// A colony snow golem's snowball: 1 damage and Slowness on Hostiles.
pub fn snowball(event: &mut LivingIncomingDamageEvent<'_>) {
    if !core::is_snowball_damage(event.source.damage_type) {
        return;
    }
    let (Ok(causing), Ok(victim)) = (u32::try_from(event.source.causing), u32::try_from(event.entity)) else { return };
    if let Some(damage) = with_turrets(|t| turret_hit(t, causing, victim)) {
        let _ = event.container.set_new_damage(damage);
    }
}

/// The damage a turret's snowball deals to `victim`, booking its slowness.
fn turret_hit(t: &mut Turrets, causing: u32, victim: u32) -> Option<f32> {
    if !t.posts.contains_key(&causing) || !t.hostiles.contains(&victim) {
        return None;
    }
    if !t.slowed.contains(&victim) {
        t.slowed.push(victim);
    }
    Some(core::SNOWBALL_DAMAGE)
}

pub fn left(entity: u32) {
    with_turrets(|t| {
        t.posts.remove(&entity);
    });
}

pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if !core::is_golem(kind) {
        return;
    }
    let Some(overworld) = host.level(crate::engine::DIMENSION) else { return };
    if entity.level(&*host) != Some(overworld) {
        return;
    }
    if entity.tags(&*host).is_some_and(|t| t.contains(TAG_TAMED)) {
        if let Some(Owner::Colony(cid)) = crate::engine::animals::read(host, entity).and_then(|d| d.owner) {
            // Snow golems need no claim: they can load before the first level tick publishes one.
            if kind == core::SNOW_GOLEM {
                if let Some(post) = post_of(&*host, entity).or_else(|| entity.position(&*host).map(block_of)) {
                    let _ = entity.add_tag(host, &core::post_tag(post));
                    station(host, entity, post);
                }
            } else if let Some(claim) = claim_by_colony(cid) {
                if let Some(mob) = host.mob(entity) {
                    let _ = mob.restrict_to(host, claim.heart(), claim_block_radius(&claim));
                }
            }
        }
        return;
    }
    if kind != core::IRON_GOLEM {
        return;
    }
    // Village golems have PlayerCreated=0b and are left untouched.
    if entity.nbt(host).as_ref().and_then(player_created_of) != Some(true) {
        return;
    }
    let Some(pos) = entity.position(&*host).filter(|p| p.iter().all(|v| v.is_finite())) else { return };
    let now = overworld.game_time(&*host).unwrap_or(0).max(0) as u64;
    let builder = match_pumpkin(pos, now);
    log::info!("foundry: a player-made golem joined at tick {now}, builder known: {}", builder.is_some());
    let Some(player) = builder else { return };
    let Some((colony_id, claim)) = claim_for_builder(player, block_of(pos)) else { return };
    adopt_colony_golem(host, entity, colony_id, &claim);
}

pub fn entity_place(host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) {
    let Some(placer) = event.placer else { return };
    if crate::engine::kind_of(&*host, placer) != "minecraft:player" {
        return;
    }
    let Some(player) = placer.uuid(host) else { return };
    if player == crate::engine::FAKE_UUID {
        return;
    }
    let Some(overworld) = host.level(crate::engine::DIMENSION) else { return };
    if placer.level(&*host) != Some(overworld) {
        return;
    }
    if !event.state.block().id(&*host).is_some_and(core::is_pumpkin_head) {
        return;
    }
    let tick = overworld.game_time(&*host).unwrap_or(0).max(0) as u64;
    record_pumpkin(player, [event.pos.x, event.pos.y, event.pos.z], tick);
}

pub fn incoming_damage(_level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    let Ok(id) = u32::try_from(event.entity) else { return Flow::Continue };
    let blocked = with_turrets(|t| t.posts.get(&id).is_some_and(|s| core::melt_blocked(event.source.damage_type, s.burning, t.melts)));
    if blocked { Flow::Cancel } else { Flow::Continue }
}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, note: &Note) {
    if let Note::PumpkinPlaced { player, pos, tick } = note {
        record_pumpkin(*player, *pos, *tick);
    }
}

pub fn reset() {
    PUMPKINS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()).clear();
    *TURRETS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colony_snow_golem_snowball_hurts_and_slows_only_hostiles() {
        let mut t = Turrets::default();
        t.posts.insert(10, SnowPost { post: [0, 64, 0], burning: false });
        t.hostiles.insert(20);

        assert_eq!(turret_hit(&mut t, 11, 20), None, "not a colony snow golem");
        assert_eq!(turret_hit(&mut t, 10, 21), None, "not hostile");
        assert!(t.slowed.is_empty());

        assert_eq!(turret_hit(&mut t, 10, 20), Some(1.0));
        assert_eq!(turret_hit(&mut t, 10, 20), Some(1.0));
        assert_eq!(t.slowed, [20]);
    }
}
