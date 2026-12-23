//! MOBS G5a: what the world shows the Illager culture (MOBS 11.2): patrols, outposts, Bad Omen and leftover vexes.

use crate::core::Pos;
use crate::core::animals::volatile_oil::thrower_uuid;
use crate::core::camp::Camp;
use crate::core::claims::{Claim, chunk};
use crate::core::factions::{FactionKind, Why};
use crate::core::mobs::illagers::{
    self as core, CLEAR_RADIUS, PATROL_REACH, PILLAGER, UNITS, VINDICATOR,
};
use crate::core::presence::reward_enemies;
use crate::core::thoughts::DAY;
use crate::engine::commands::Answer;
use crate::engine::discovery;
use crate::engine::raid_world::RAID_TAG;
use crate::engine::state::{State, with_state};
use mod_api::*;
use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::sync::{Mutex, MutexGuard};

const EVERY: u64 = 20;
const LOCATE_EVERY: u64 = 1_200;
const OUTPOST: &str = "minecraft:pillager_outpost";
const VEX: &str = "minecraft:vex";
/// A vex seen owned by one of the raid's evokers; the owner cannot be read once that evoker is gone.
const VEX_TAG: &str = "foundry_raid_vex";

/// Where outpost captains fell; the death hook only queues.
static CAPTAINS: Mutex<Vec<Pos>> = Mutex::new(Vec::new());

fn captains() -> MutexGuard<'static, Vec<Pos>> {
    CAPTAINS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn register(_r: &mut dyn Registrar) {}

fn flag(host: &mut dyn ServerHost, entity: EntityRef, key: &str) -> bool {
    entity
        .nbt(host)
        .is_some_and(|nbt| matches!(nbt.get(&JavaString::from(key)), Some(Tag::Byte(v)) if *v != 0))
}

fn raid_owned(host: &dyn Host, entity: EntityRef) -> bool {
    entity.tags(host).is_some_and(|t| t.contains(RAID_TAG))
}

/// The entities within `reach` blocks of `at` that `keep` accepts, at any height.
fn around(
    host: &dyn ServerHost,
    level: LevelRef,
    at: Pos,
    reach: i32,
    keep: impl Fn(EntityRef, &str) -> bool,
) -> Vec<EntityRef> {
    let min = [f64::from(at[0] - reach), -64.0, f64::from(at[2] - reach)];
    let max = [f64::from(at[0] + reach), 320.0, f64::from(at[2] + reach)];
    let mut found = Vec::new();
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        if keep(e, &crate::engine::kind_of(host, e)) {
            found.push(e);
        }
        ControlFlow::Continue(())
    });
    found
}

/// The colony's managers standing in its claim with Bad Omen.
fn ominous_players(host: &dyn ServerHost, level: LevelRef, camp: &Camp) -> Vec<u128> {
    let Some(key) = host.effect_key("minecraft:bad_omen") else {
        return Vec::new();
    };
    let home = chunk(Claim::of(camp).heart());
    camp.permissions
        .managers(camp.owner)
        .into_iter()
        .filter(|&uuid| {
            let Some(player) = host.player(uuid) else {
                return false;
            };
            if player.level(host) != Some(level) {
                return false;
            }
            let Some(body) = player.body(host).map(|b| b.entity()) else {
                return false;
            };
            let inside = body.position(host).is_some_and(|at| {
                let c = chunk([
                    at[0].floor() as i32,
                    at[1].floor() as i32,
                    at[2].floor() as i32,
                ]);
                (c[0] - home[0]).abs() <= camp.claim_radius
                    && (c[1] - home[1]).abs() <= camp.claim_radius
            });
            inside
                && host
                    .living(body)
                    .is_some_and(|l| l.effect(host, key).is_some())
        })
        .collect()
}

/// Those counted whose Bad Omen is seen to be gone; an offline player keeps theirs.
fn omens_over(host: &dyn ServerHost, camp: &Camp) -> Vec<u128> {
    let Some(key) = host.effect_key("minecraft:bad_omen") else {
        return Vec::new();
    };
    camp.illagers
        .omened
        .iter()
        .copied()
        .filter(|&uuid| {
            host.player(uuid)
                .and_then(|p| p.body(host))
                .and_then(|b| host.living(b.entity()))
                .is_some_and(|l| l.effect(host, key).is_none())
        })
        .collect()
}

fn patrol(host: &mut dyn ServerHost, level: LevelRef, camp: &Camp) -> Vec<u128> {
    let reach = camp.claim_radius * 16 + PATROL_REACH;
    let illagers = around(&*host, level, Claim::of(camp).heart(), reach, |e, kind| {
        (kind == PILLAGER || kind == VINDICATOR) && !raid_owned(&*host, e)
    });
    let mut members = Vec::new();
    for e in illagers {
        if flag(host, e, "Patrolling") {
            members.extend(e.uuid(host));
        }
    }
    members
}

fn vexes(host: &dyn ServerHost, level: LevelRef, camp: &Camp) -> Vec<EntityRef> {
    let reach = camp.claim_radius * 16 + PATROL_REACH;
    around(host, level, Claim::of(camp).heart(), reach, |_, kind| {
        kind == VEX
    })
}

fn tag_vexes(host: &mut dyn ServerHost, level: LevelRef, camp: &Camp) {
    for vex in vexes(&*host, level, camp) {
        let owner = vex
            .nbt(host)
            .and_then(|nbt| match nbt.get(&JavaString::from("owner")) {
                Some(Tag::IntArray(ints)) => thrower_uuid(ints),
                _ => None,
            });
        if owner.is_some_and(|id| camp.illagers.evokers.contains(&id)) {
            let _ = vex.add_tag(host, VEX_TAG);
        }
    }
}

/// Discards the ended raid's vexes; one whose owner was never confirmed stays.
fn sweep_vexes(host: &mut dyn ServerHost, level: LevelRef, camp: &Camp) {
    for vex in vexes(&*host, level, camp) {
        if vex.tags(&*host).is_some_and(|t| t.contains(VEX_TAG)) {
            let _ = vex.discard(host);
        }
    }
}

fn held(host: &dyn ServerHost, level: LevelRef, at: Pos) -> bool {
    !around(host, level, at, CLEAR_RADIUS, |e, kind| {
        kind == PILLAGER
            && !raid_owned(host, e)
            && host.living(e).is_some_and(|l| l.alive(host) == Some(true))
    })
    .is_empty()
}

fn locate(host: &dyn ServerHost, level: LevelRef, camp: &mut Camp) -> bool {
    let search = StructureSearch::new(Claim::of(camp).heart(), 2);
    level
        .find_nearest_structure(host, OUTPOST, search)
        .is_some_and(|site| core::found_outpost(camp, site.position))
}

/// One world faction site per outpost, shared by every colony that knows it.
fn share_sites(host: &dyn ServerHost, state: &mut State, now: u64) {
    if !state.rules.factions_enabled {
        return;
    }
    let mut outposts: BTreeMap<[i32; 2], bool> = BTreeMap::new();
    for camp in state.camps.iter().filter(|c| c.rt.mob_rules.illager_raids) {
        for o in &camp.illagers.outposts {
            *outposts.entry([o.pos[0], o.pos[2]]).or_default() |= o.destroyed;
        }
    }
    let clock = state.faction_clock;
    for (pos, destroyed) in outposts {
        let site = discovery::sync_outpost(host, pos, destroyed.then_some(clock), now);
        for camp in &mut state.camps {
            state.dirty |= core::agree(camp, &site, now / DAY);
        }
    }
}

/// `/foundry debug mobs danger` also records outposts without waiting for the next search.
pub fn debug_locate(host: &mut dyn ServerHost) {
    let Some(level) = host.level(crate::engine::DIMENSION) else {
        return;
    };
    with_state(|state| {
        for camp in &mut state.camps {
            state.dirty |= locate(&*host, level, camp);
        }
        let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
        share_sites(&*host, state, now);
    });
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if now % EVERY != 0 || host.level(crate::engine::DIMENSION) != Some(level) {
        return;
    }
    let slain = std::mem::take(&mut *captains());
    let mut cleared: Vec<Pos> = Vec::new();
    for camp in &mut state.camps {
        if !camp.illagers.evokers.is_empty() {
            tag_vexes(host, level, camp);
        }
        if std::mem::take(&mut camp.illagers.sweep_vexes) {
            sweep_vexes(host, level, camp);
            camp.illagers.evokers.clear();
            state.dirty = true;
        }
        if !camp.rt.mob_rules.illager_raids {
            continue;
        }
        let players = ominous_players(&*host, level, camp);
        let over = omens_over(&*host, camp);
        state.dirty |= core::omen(camp, &players, &over, now);
        let members = patrol(host, level, camp);
        state.dirty |= core::patrol_seen(camp, &members, now);
        if now % LOCATE_EVERY == 0 {
            state.dirty |= locate(&*host, level, camp);
        }
        for &at in &slain {
            state.dirty |= core::captain_slain(camp, at);
        }
        let open: Vec<Pos> = camp
            .illagers
            .outposts
            .iter()
            .filter(|o| o.captain_slain && !o.destroyed)
            .map(|o| o.pos)
            .collect();
        for pos in open {
            // An unloaded outpost shows no pillagers either.
            if level.is_loaded(&*host, pos)
                && !held(&*host, level, pos)
                && core::destroy_outpost(camp, pos, now)
            {
                state.dirty = true;
                if let Some(roster) = state.roster.as_ref() {
                    let id = FactionKind::Illagers.slot();
                    let enemies = roster.enemies_of(id);
                    let at = [pos[0], pos[2]];
                    reward_enemies(camp, &enemies, id, at, Why::EnemyCampDestroyed, now);
                }
                if !cleared.contains(&pos) {
                    cleared.push(pos);
                }
            }
        }
    }
    if now % LOCATE_EVERY == 0 || !cleared.is_empty() {
        share_sites(&*host, state, now);
    }
    for _ in cleared {
        state.evolution.today.destroyed(&state.rules);
    }
}

pub fn living_death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) {
    if event.kind != PILLAGER {
        return;
    }
    let Some(entity) = host.entity(event.entity) else {
        return;
    };
    if raid_owned(&*host, entity) || !flag(host, entity, "PatrolLeader") {
        return;
    }
    let Some(at) = entity.position(&*host) else {
        return;
    };
    captains().push(at.map(|v| v.floor() as i32));
}

/// A raid's vanilla unit keeps its own goals and also goes for colonists.
pub fn hunt_colonists(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if !UNITS.iter().any(|u| u.0 == kind) {
        return;
    }
    let Some(mob) = host.mob(entity) else { return };
    crate::engine::raider_goals::door_paths(host, mob);
    let prey = MobFilter::Species(vec![crate::engine::COLONIST.to_owned()]);
    let _ = mob.add_target_goal(
        host,
        3,
        &GoalSpec::NearestTarget {
            prey,
            must_see: false,
            must_reach: false,
            interval: 10,
        },
    );
}

/// Goals are not saved: a raid unit loaded again gets its own back.
pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if UNITS.iter().any(|u| u.0 == kind) && raid_owned(&*host, entity) {
        hunt_colonists(host, entity, kind);
    }
}

pub fn debug_patrol(_host: &mut dyn ServerHost, _source: &CommandSource) -> Answer {
    Ok(with_state(|state| {
        let seen = state
            .camps
            .iter_mut()
            .filter_map(|camp| core::scouted(camp).then_some(()))
            .count();
        state.dirty |= seen > 0;
        seen as i32
    }))
}

pub fn debug_raid(
    _host: &mut dyn ServerHost,
    _source: &CommandSource,
    _culture: Option<&str>,
) -> Answer {
    Ok(with_state(|state| {
        let booked = state
            .camps
            .iter_mut()
            .filter_map(|camp| core::omen(camp, &[0], &[0], 0).then_some(()))
            .count();
        state.dirty |= booked > 0;
        booked as i32
    }))
}

pub fn reset() {
    captains().clear();
}
