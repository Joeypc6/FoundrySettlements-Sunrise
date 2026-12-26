//! I3: hive-born insect attributes, 10-tick targeting driver, heatstroke and silverfish burrow block (specs/INFESTATION.md 4).

use crate::core::animals::mobrules::Behaviour;
use crate::core::camp::Camp;
use crate::core::claims::Claim;
use crate::core::infest::{HIVE_BLOCK, SiteKind, TAG_HIVE, TAG_HIVE_LOCKED, insects as core};
use crate::core::mobs::traits::{MobTag, entity_behaviour};
use crate::core::Pos;
use crate::engine::animals::{self, table, trained};
use crate::engine::damage;
use crate::engine::state::{State, try_with_state};
use crate::tr;
use mod_api::*;
use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::{Arc, RwLock};

const DRIVER_EVERY: u64 = 10;
const HEAT_EVERY: u64 = 20;
const FREE_SEARCH_RADIUS: f64 = 16.0;

#[derive(Default)]
struct Snapshot {
    now: u64,
    outbreaks: HashMap<u32, Vec<Pos>>,
}

static SNAPSHOT: RwLock<Option<Arc<Snapshot>>> = RwLock::new(None);

fn snapshot() -> Option<Arc<Snapshot>> {
    SNAPSHOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn read_tags(host: &dyn Host, entity: EntityRef) -> Vec<String> {
    entity.tags(host).map(|t| t.iter_utf16().map(String::from_utf16_lossy).collect()).unwrap_or_default()
}

fn block_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<&str> {
    level.block_state(host, pos)?.block().id(host)
}

fn is_attackable(host: &dyn Host, entity: EntityRef) -> bool {
    if let Some(player) = host.living(entity).and_then(|l| l.player(host)) {
        if player.is_creative(host).unwrap_or(false) || player.is_spectator(host).unwrap_or(false) {
            return false;
        }
    }
    true
}

fn drive_target(host: &mut dyn ServerHost, entity: EntityRef, target: LivingRef) {
    let Some(mob) = host.mob(entity) else { return };
    if mob.set_target(host, Some(target)) || mob.set_brain_target(host, Some(target)) {
        let _ = mob.set_aggressive(host, true);
    }
}

fn clear_target(host: &mut dyn ServerHost, entity: EntityRef) {
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_target(host, None);
        let _ = mob.set_brain_target(host, None);
        let _ = mob.set_aggressive(host, false);
    }
}

pub(super) fn apply_stats(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    let Some(stats) = core::stats(kind) else { return };
    let Some(living) = host.living(entity) else { return };
    let Some(current_max) = living.max_health(&*host) else { return };
    if !core::needs_initial_stats(current_max, stats) {
        return;
    }
    let _ = living.set_attribute_base(host, "minecraft:max_health", f64::from(stats.max_health));
    let _ = living.set_attribute_base(host, "minecraft:armor", f64::from(stats.armour));
    let _ = living.set_attribute_base(host, "minecraft:attack_damage", f64::from(stats.attack));
    let _ = living.set_health(host, stats.max_health);
}

fn standing_hives_for(host: &dyn Host, level: LevelRef, camps: &[Camp], outbreak: Option<u32>, home: Option<Pos>) -> Vec<Pos> {
    let mut hives = core::outbreak_hives(camps, outbreak);
    if hives.is_empty() {
        if let Some(h) = home.filter(|&p| block_at(host, level, p) == Some(HIVE_BLOCK)) {
            hives.push(h);
        }
    }
    hives
}

fn apply_heatstroke(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, entity: EntityRef, pos: [f64; 3]) {
    let cell = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
    let ci = state.camps.iter().position(|c| Claim::of(c).holds(cell));
    let temp = {
        let campless;
        let camp = match ci {
            Some(i) => &state.camps[i],
            None => {
                campless = Camp::new(0, "", cell);
                &campless
            }
        };
        let w = damage::view(host, level, &mut state.cargo, &mut state.creatures);
        camp.temp_at(&w, cell)
    };
    if temp.is_some_and(core::takes_heat_damage) {
        let _ = entity.hurt(host, "minecraft:on_fire", core::HEATSTROKE_DAMAGE, None, None);
        let _ = entity.set_remaining_fire_ticks(host, core::HEATSTROKE_FIRE_TICKS);
    }
}

pub(crate) fn hive_locked(host: &dyn Host, entity: EntityRef) -> bool {
    entity.tags(host).is_some_and(|t| t.contains(TAG_HIVE_LOCKED))
}

pub(crate) fn tell_hive_locked(host: &mut dyn ServerHost, player: PlayerRef) {
    let _ = player.tell(host, tr!("message.foundry_settlements.infest_tame_locked", "Its hive still stands."));
}

fn sync_lock(host: &mut dyn ServerHost, level: LevelRef, camps: &[Camp], entity: EntityRef) {
    let tags = read_tags(&*host, entity);
    let home_hive = core::home_of_tags(&tags).and_then(|p| block_at(&*host, level, p).map(|b| b == HIVE_BLOCK));
    let Some(wanted) = core::lock_wanted(camps, &tags, home_hive) else { return };
    if wanted != tags.iter().any(|t| t == TAG_HIVE_LOCKED) {
        table::set_mob_tag(host, entity, MobTag::HiveLocked, wanted);
    }
}

/// Cuts a freshly tamed hive-born insect loose from its hive; returns whether it was one.
pub(crate) fn tamed(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    let tags = read_tags(&*host, entity);
    if !tags.iter().any(|t| t == TAG_HIVE) {
        return false;
    }
    table::set_mob_tag(host, entity, MobTag::Hive, false);
    table::set_mob_tag(host, entity, MobTag::HiveLocked, false);
    for tag in tags.iter().filter(|t| core::is_hive_link_tag(t)) {
        let _ = entity.remove_tag(host, tag);
    }
    if let Some(mob) = host.mob(entity) {
        let _ = mob.clear_restriction(host);
    }
    clear_target(host, entity);
    true
}

pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    let flags = table::get(entity.id().get());
    let is_hive = flags.hive || entity.tags(&*host).is_some_and(|t| t.contains(TAG_HIVE));
    if !is_hive {
        return;
    }
    apply_stats(host, entity, kind);
    let tags = read_tags(&*host, entity);
    if let (Some(mob), Some(home)) = (host.mob(entity), core::home_of_tags(&tags)) {
        let _ = mob.restrict_to(host, home, core::DEFENCE_RADIUS as i32);
    }
    if let Some(level) = entity.level(&*host) {
        try_with_state(|state| {
            if state.loaded {
                sync_lock(host, level, &state.camps, entity);
            }
        });
    }
}

pub fn change_target(host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    let Some(target) = *event.new_target else {
        return Flow::Continue;
    };
    let mob_entity = event.mob.entity();
    let mob_id = mob_entity.id().get();
    let flags = table::get(mob_id);
    if !flags.hive || flags.tamed {
        return Flow::Continue;
    }
    let target_entity = target.entity();
    let target_flags = table::get(target_entity.id().get());
    let tags = read_tags(host, mob_entity);
    let kind = crate::engine::kind_of(host, mob_entity);
    let data_rule = animals::mob_rule(host, &kind);
    let saved = table::saved_rule(&kind);
    let behav = entity_behaviour(data_rule.as_ref(), saved.as_ref(), &tags);
    let snap = snapshot();
    let now = snap.as_ref().map_or(0, |s| s.now);
    let retaliating = trained::hurt_by(mob_id, now) == Some(target_entity.id().get());
    let outbreak = core::outbreak_of_tags(&tags);
    let home = core::home_of_tags(&tags);
    let mut hives = outbreak
        .and_then(|o| snap.as_ref()?.outbreaks.get(&o).cloned())
        .unwrap_or_default();
    if hives.is_empty() {
        if let Some(h) = home.filter(|&p| mob_entity.level(host).and_then(|l| block_at(host, l, p)) == Some(HIVE_BLOCK)) {
            hives.push(h);
        }
    }
    let in_defence = target_entity.position(host).is_some_and(|p| core::within_defence(p, &hives));
    if !core::may_target(behav, in_defence, retaliating, target_flags.hive, target_flags.downed || target_flags.corpse, !hives.is_empty()) {
        *event.new_target = None;
    }
    Flow::Continue
}

/// A hive's insects change no blocks. Sunrise sends no change-block event when a silverfish hides in stone, it only asks this.
pub fn griefing(event: &mut EntityMobGriefingEvent) {
    event.can_grief = core::may_grief(table::get(event.entity.id().get()).hive, event.can_grief);
}

pub fn change_block_pre(_host: &mut dyn ServerHost, event: &mut EntityChangeBlockPreEvent<'_>) -> Flow {
    let Some(id) = event.entity else {
        return Flow::Continue;
    };
    let flags = table::get(id);
    if core::blocks_block_change(event.kind, flags.hive, flags.tamed) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if now % DRIVER_EVERY != 0 && snapshot().is_some() {
        return;
    }
    let mut outbreaks: HashMap<u32, Vec<Pos>> = HashMap::new();
    for camp in &state.camps {
        for site in camp.infest_sites.iter().filter(|s| s.kind == SiteKind::Hive) {
            if let Some(outbreak) = site.outbreak {
                outbreaks.entry(outbreak).or_default().push(site.pos);
            }
        }
    }
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(Snapshot { now, outbreaks }));
    if now % DRIVER_EVERY != 0 {
        return;
    }
    for id in table::hive_ids() {
        let Some(entity) = host.entity(id) else { continue };
        if entity.is_alive(&*host) == Some(true) && entity.level(&*host) == Some(level) {
            sync_lock(host, level, &state.camps, entity);
        }
    }
    let peaceful = level.difficulty(&*host) == Some("peaceful");
    let do_heat = now % HEAT_EVERY == 0;
    for id in table::active_target_ids() {
        let flags = table::get(id);
        if !flags.hive || flags.downed || flags.corpse || flags.tamed {
            continue;
        }
        let Some(entity) = host.entity(id) else {
            continue;
        };
        if entity.is_alive(&*host) != Some(true) || entity.level(&*host) != Some(level) {
            continue;
        }
        let kind = crate::engine::kind_of(&*host, entity);
        apply_stats(host, entity, &kind);
        let Some(pos) = entity.position(&*host) else {
            continue;
        };
        if do_heat {
            apply_heatstroke(host, level, state, entity, pos);
            if entity.is_alive(&*host) != Some(true) {
                continue;
            }
        }
        let tags = read_tags(&*host, entity);
        let outbreak = core::outbreak_of_tags(&tags);
        let home = core::home_of_tags(&tags);
        let hives = standing_hives_for(&*host, level, &state.camps, outbreak, home);
        if let Some(mob) = host.mob(entity) {
            if core::should_release_persistence(outbreak.is_some() || home.is_some(), !hives.is_empty()) {
                let _ = mob.clear_restriction(host);
                if mob.persistence_required(&*host) == Some(true) && !matches!(entity.custom_name(&*host), Ok(Some(_))) {
                    let mut nbt = Compound::new();
                    nbt.insert(JavaString::from("PersistenceRequired"), Tag::Byte(0));
                    let _ = entity.merge_nbt(host, nbt);
                }
            } else if let Some(anchor) = home.filter(|h| hives.contains(h)).or_else(|| hives.first().copied()) {
                let _ = mob.restrict_to(host, anchor, core::DEFENCE_RADIUS as i32);
            }
        }
        let data_rule = animals::mob_rule(&*host, &kind);
        let saved_rule = state.rules.mobs.get(&kind);
        let behav = entity_behaviour(data_rule.as_ref(), saved_rule, &tags);
        if peaceful || behav == Behaviour::Harmless {
            clear_target(host, entity);
            continue;
        }
        let retaliating_id = trained::hurt_by(id, now);
        if let Some(att_id) = retaliating_id.filter(|&a| a != id) {
            if let Some(att_entity) = host.entity(att_id) {
                let att_flags = table::get(att_id);
                if att_entity.is_alive(&*host) == Some(true)
                    && att_entity.level(&*host) == Some(level)
                    && is_attackable(&*host, att_entity)
                    && core::may_target(behav, true, true, att_flags.hive, att_flags.downed || att_flags.corpse, !hives.is_empty())
                {
                    if let Some(att_living) = host.living(att_entity) {
                        drive_target(host, entity, att_living);
                        continue;
                    }
                }
            }
        }
        if behav == Behaviour::Neutral {
            clear_target(host, entity);
            continue;
        }
        let (min, max) = if hives.is_empty() {
            (
                [pos[0] - FREE_SEARCH_RADIUS, pos[1] - 8.0, pos[2] - FREE_SEARCH_RADIUS],
                [pos[0] + FREE_SEARCH_RADIUS, pos[1] + 8.0, pos[2] + FREE_SEARCH_RADIUS],
            )
        } else {
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for &h in &hives {
                for i in 0..3 {
                    lo[i] = lo[i].min(f64::from(h[i]) + 0.5 - core::DEFENCE_RADIUS);
                    hi[i] = hi[i].max(f64::from(h[i]) + 0.5 + core::DEFENCE_RADIUS);
                }
            }
            (lo, hi)
        };
        let mut best: Option<(f64, EntityRef)> = None;
        let _ = level.visit_entities_in(&*host, min, max, &mut |other| {
            let other_id = other.id().get();
            if other_id != id && other.is_alive(&*host) == Some(true) && host.living(other).is_some() && is_attackable(&*host, other) {
                let other_flags = table::get(other_id);
                if let Some(op) = other.position(&*host) {
                    let in_defence = hives.is_empty() || core::within_defence(op, &hives);
                    if core::may_target(behav, in_defence, false, other_flags.hive, other_flags.downed || other_flags.corpse, !hives.is_empty()) {
                        let d2 = (op[0] - pos[0]).powi(2) + (op[1] - pos[1]).powi(2) + (op[2] - pos[2]).powi(2);
                        if best.is_none_or(|(b, _)| d2 < b) {
                            best = Some((d2, other));
                        }
                    }
                }
            }
            ControlFlow::Continue(())
        });
        if let Some((_, target_entity)) = best {
            if let Some(target_living) = host.living(target_entity) {
                drive_target(host, entity, target_living);
            }
        } else if host.mob(entity).and_then(|m| m.target(&*host)).is_some() {
            clear_target(host, entity);
        }
    }
}

pub fn reset() {
    *SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}
