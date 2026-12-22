use crate::core::animals::{Owner, TAG_TAMED};
use crate::core::camp::block_of;
use crate::core::claims::{Claim, chunk};
use crate::core::mobs::{GolemKind, Note, golems as core};
use crate::core::permissions::Action;
use crate::core::{Pos, Reason};
use crate::engine::state::State;
use mod_api::*;
use std::sync::{Mutex, RwLock};

#[derive(Clone, Copy, Debug)]
struct PumpkinNote {
    player: u128,
    pos: Pos,
    tick: u64,
}

static PUMPKINS: Mutex<Vec<PumpkinNote>> = Mutex::new(Vec::new());
static SNAPSHOT: RwLock<Vec<(u32, Claim)>> = RwLock::new(Vec::new());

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
    notes.retain(|n| tick.saturating_sub(n.tick) <= 2);
    notes.push(PumpkinNote { player, pos, tick });
}

fn match_pumpkin(golem_pos: [f64; 3], now: u64) -> Option<u128> {
    let mut notes = PUMPKINS.lock().unwrap_or_else(|e| e.into_inner());
    notes.retain(|n| now.saturating_sub(n.tick) <= 2);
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

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, state: &mut State, now: u64) {
    let snap: Vec<(u32, Claim)> = state.camps.iter().map(|c| (c.colony_id, Claim::of(c))).collect();
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = snap;
    if now % 20 == 0 {
        PUMPKINS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|n| now.saturating_sub(n.tick) <= 2);
    }
}

pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if kind != core::IRON_GOLEM {
        return;
    }
    let Some(overworld) = host.level(crate::engine::DIMENSION) else { return };
    if entity.level(&*host) != Some(overworld) {
        return;
    }
    if entity.tags(&*host).is_some_and(|t| t.contains(TAG_TAMED)) {
        if let Some(Owner::Colony(cid)) = crate::engine::animals::read(host, entity).and_then(|d| d.owner) {
            if let Some(claim) = claim_by_colony(cid) {
                if let Some(mob) = host.mob(entity) {
                    let _ = mob.restrict_to(host, claim.heart(), claim_block_radius(&claim));
                }
            }
        }
        return;
    }
    // Village golems have PlayerCreated=0b and are left untouched.
    if entity.nbt(host).as_ref().and_then(player_created_of) != Some(true) {
        return;
    }
    let Some(pos) = entity.position(&*host).filter(|p| p.iter().all(|v| v.is_finite())) else { return };
    let now = overworld.game_time(&*host).unwrap_or(0).max(0) as u64;
    let Some(player) = match_pumpkin(pos, now) else { return };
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

pub fn incoming_damage(_level: &mut dyn HitHost, _event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, note: &Note) {
    if let Note::PumpkinPlaced { player, pos, tick } = note {
        record_pumpkin(*player, *pos, *tick);
    }
}

pub fn reset() {
    PUMPKINS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()).clear();
}
