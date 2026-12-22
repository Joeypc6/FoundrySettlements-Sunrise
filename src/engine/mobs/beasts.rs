use crate::core::animals::tame as core_tame;
use crate::core::animals::{Flags, Settings as AnimalSettings, TAG_TAMED};
use crate::core::claims::Claim;
use crate::core::mobs::beasts::{self as rules, PassingAction};
use crate::core::mobs::traits::entity_behaviour;
use crate::core::mobs::{TAG_EVENT, TAG_NEUTRAL, TAG_OVERWORLD, TAG_PASSING};
use crate::engine::animals::{self, table};
use crate::engine::state::State;
use mod_api::*;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const EVERY: u64 = 20;
const HIT_CAP: usize = 256;
const PENDING_SPAWN_CAP: usize = 64;

static OVERWORLD_HOGLINS: AtomicBool = AtomicBool::new(true);
static PENDING_KIN_HITS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
static TRACKED_HOGLINS: Mutex<BTreeMap<u32, (String, [f64; 3])>> = Mutex::new(BTreeMap::new());
static PENDING_HOGLIN_SPAWNS: Mutex<Vec<(String, [f64; 3])>> = Mutex::new(Vec::new());
static PASSING_SNIFFERS: Mutex<BTreeMap<u32, u64>> = Mutex::new(BTreeMap::new());

fn live_flags(host: &dyn Host, entity: EntityRef) -> Flags {
    let mut flags = table::get(entity.id().get());
    flags.tamed |= !flags.corpse && host.living(entity).and_then(|l| l.is_tamed(host)) == Some(true);
    flags
}

fn read_tags(host: &dyn Host, entity: EntityRef) -> Vec<String> {
    entity.tags(host).map(|t| t.iter_utf16().map(String::from_utf16_lossy).collect()).unwrap_or_default()
}

fn next_roll(seed: u64) -> u32 {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x % 1_000_000) as u32
}

pub fn register(r: &mut dyn Registrar) {
    let modifier = BiomeModifier {
        biomes: vec!["#minecraft:is_forest".into()],
        operation: BiomeModifierOperation::AddSpawns {
            spawners: vec![BiomeModifierSpawner {
                entity: rules::HOGLIN.into(),
                weight: rules::OVERWORLD_HOGLIN_WEIGHT,
                min_count: rules::OVERWORLD_HOGLIN_MIN_GROUP,
                max_count: rules::OVERWORLD_HOGLIN_MAX_GROUP,
            }],
        },
    };
    if let Err(e) = r.declare_biome_modifier("foundry_overworld_hoglins", modifier) {
        log::warn!("foundry_settlements: biome modifier foundry_overworld_hoglins refused: {e:?}");
    }
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    OVERWORLD_HOGLINS.store(state.rules.overworld_hoglins, Ordering::Relaxed);
    PENDING_HOGLIN_SPAWNS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    process_kin_revenge(host, state, now);
    if now % EVERY != 0 {
        return;
    }
    refresh_hoglins(host, level);
    tick_passing_sniffers(host, level, state, now);
}

fn process_kin_revenge(host: &mut dyn ServerHost, state: &State, now: u64) {
    let hits = std::mem::take(&mut *PENDING_KIN_HITS.lock().unwrap_or_else(|e| e.into_inner()));
    if hits.is_empty() || !state.rules.animals {
        return;
    }
    let animal_settings = AnimalSettings::of(&state.rules);
    for (victim_id, attacker_id) in hits {
        let (Some(victim), Some(attacker)) = (host.entity(victim_id), host.entity(attacker_id)) else {
            continue;
        };
        if victim.is_alive(&*host) != Some(true) || attacker.is_alive(&*host) != Some(true) || host.living(attacker).is_none() {
            continue;
        }
        let Some(victim_level) = victim.level(&*host) else { continue };
        let peaceful = victim_level.difficulty(&*host) == Some("peaceful");
        let victim_kind = crate::engine::kind_of(&*host, victim);
        let attacker_kind = crate::engine::kind_of(&*host, attacker);
        let Some(def) = animals::def(&*host, &victim_kind) else { continue };
        let victim_flags = live_flags(&*host, victim);
        let victim_tags = read_tags(&*host, victim);
        let data_rule = animals::mob_rule(&*host, &victim_kind);
        let saved_rule = state.rules.mobs.get(&victim_kind);
        let behav = entity_behaviour(data_rule.as_ref(), saved_rule, &victim_tags);
        if !rules::kin_revenge_eligible(&def, victim_flags, victim_kind == attacker_kind, behav, peaceful) {
            continue;
        }
        let already_retaliating = host
            .mob(victim)
            .and_then(|m| m.target(&*host))
            .is_some_and(|t| t.entity().id() == attacker.id());
        let rev_p = core_tame::revenge_harm_chance(&def, &animal_settings);
        let roll = next_roll(now ^ u64::from(victim_id) ^ (u64::from(attacker_id) << 16));
        if !already_retaliating && !core_tame::roll_succeeds(rev_p, roll) {
            continue;
        }
        let Some(vpos) = victim.position(&*host) else { continue };
        let reach = rules::KIN_REVENGE_RADIUS;
        let min = [vpos[0] - reach, vpos[1] - reach, vpos[2] - reach];
        let max = [vpos[0] + reach, vpos[1] + reach, vpos[2] + reach];
        let mut kin = Vec::new();
        let _ = victim_level.visit_entities_in(&*host, min, max, &mut |other| {
            if other.id() != victim.id()
                && other.is_alive(&*host) == Some(true)
                && crate::engine::kind_of(&*host, other) == victim_kind
                && other.position(&*host).is_some_and(|op| rules::kin_in_range(vpos, op))
            {
                let other_flags = live_flags(&*host, other);
                let other_tags = read_tags(&*host, other);
                let other_behav = entity_behaviour(data_rule.as_ref(), saved_rule, &other_tags);
                if rules::kin_may_join(other_flags, other_behav) {
                    kin.push(other);
                }
            }
            std::ops::ControlFlow::Continue(())
        });
        animals::revenge::trigger(host, victim, attacker, now);
        for other in kin {
            animals::revenge::trigger(host, other, attacker, now);
        }
    }
}

fn refresh_hoglins(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else { return };
    let ids: Vec<u32> = {
        let guard = TRACKED_HOGLINS.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().filter(|(_, (d, _))| *d == dim).map(|(&id, _)| id).collect()
    };
    if ids.is_empty() {
        return;
    }
    let mut updates = Vec::new();
    let mut gone = Vec::new();
    for id in ids {
        let Some(entity) = host.entity(id) else {
            gone.push(id);
            continue;
        };
        if entity.is_alive(&*host) != Some(true) || !entity.tags(&*host).is_some_and(|t| t.contains(TAG_OVERWORLD)) {
            gone.push(id);
            continue;
        }
        if let Some(pos) = entity.position(&*host) {
            updates.push((id, pos));
        }
    }
    let mut guard = TRACKED_HOGLINS.lock().unwrap_or_else(|e| e.into_inner());
    for id in gone {
        guard.remove(&id);
    }
    for (id, pos) in updates {
        if let Some(entry) = guard.get_mut(&id) {
            entry.1 = pos;
        }
    }
}

fn tick_passing_sniffers(host: &mut dyn ServerHost, level: LevelRef, state: &State, now: u64) {
    let entries: Vec<(u32, u64)> = PASSING_SNIFFERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(&id, &arrived)| (id, arrived))
        .collect();
    if entries.is_empty() {
        return;
    }
    let mut gone = Vec::new();
    for (id, arrived) in entries {
        let Some(entity) = host.entity(id) else {
            gone.push(id);
            continue;
        };
        if entity.is_alive(&*host) != Some(true) {
            gone.push(id);
            continue;
        }
        if entity.level(&*host) != Some(level) {
            continue;
        }
        if !entity.tags(&*host).is_some_and(|t| t.contains(TAG_PASSING)) {
            gone.push(id);
            continue;
        }
        let flags = live_flags(&*host, entity);
        let Some(pos) = entity.position(&*host) else { continue };
        let block = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
        let nearest_claim = state
            .camps
            .iter()
            .map(Claim::of)
            .min_by(|a, b| {
                let da = rules::distance_squared(pos, a.heart().map(f64::from));
                let db = rules::distance_squared(pos, b.heart().map(f64::from));
                da.total_cmp(&db)
            });
        let at_edge = nearest_claim.as_ref().is_none_or(|c| !c.holds(block));
        match rules::passing_sniffer_action(arrived, now, flags.tamed, at_edge) {
            PassingAction::Stay => {}
            PassingAction::ClearTag => {
                let _ = entity.remove_tag(host, TAG_PASSING);
                gone.push(id);
            }
            PassingAction::WalkOut => {
                let heart = nearest_claim.map(|c| c.heart()).unwrap_or(block);
                if let Some(mob) = host.mob(entity) {
                    let _ = mob.move_to(host, rules::leave_target(pos, heart), 1.0);
                }
            }
            PassingAction::Discard => {
                entity.discard(host);
                gone.push(id);
            }
        }
    }
    if !gone.is_empty() {
        let mut guard = PASSING_SNIFFERS.lock().unwrap_or_else(|e| e.into_inner());
        for id in gone {
            guard.remove(&id);
        }
    }
}

pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    let tags = entity.tags(&*host);
    if kind == rules::HOGLIN && tags.as_ref().is_some_and(|t| t.contains(TAG_OVERWORLD)) {
        let mut nbt = Compound::new();
        nbt.insert(JavaString::from("IsImmuneToZombification"), Tag::Byte(1));
        let _ = entity.merge_nbt(host, nbt);
        if let Some(mob) = host.mob(entity) {
            let _ = mob.set_persistence_required(host);
        }
        let dim = entity
            .level(&*host)
            .and_then(|l| l.dimension().id(&*host).map(str::to_owned))
            .unwrap_or_else(|| crate::engine::DIMENSION.to_owned());
        let pos = entity.position(&*host).unwrap_or_default();
        TRACKED_HOGLINS.lock().unwrap_or_else(|e| e.into_inner()).insert(entity.id().get(), (dim, pos));
    }
    // Scheduled sniffers use the persisted MobEventClock deadline, including after reload.
    if kind == rules::SNIFFER && entity.tags(&*host).as_ref().is_some_and(|t| t.contains(TAG_PASSING) && !t.contains(TAG_EVENT)) {
        if let Some(mob) = host.mob(entity) {
            let _ = mob.set_persistence_required(host);
        }
        let now = entity
            .level(&*host)
            .and_then(|l| l.game_time(&*host))
            .unwrap_or(0)
            .max(0) as u64;
        PASSING_SNIFFERS.lock().unwrap_or_else(|e| e.into_inner()).entry(entity.id().get()).or_insert(now);
    }
}

pub fn left(entity: u32) {
    TRACKED_HOGLINS.lock().unwrap_or_else(|e| e.into_inner()).remove(&entity);
    PASSING_SNIFFERS.lock().unwrap_or_else(|e| e.into_inner()).remove(&entity);
}

pub fn finalize_spawn(_host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
    if event.kind != rules::HOGLIN || rules::is_nether(event.dimension) {
        return Flow::Continue;
    }
    let natural = matches!(event.reason, SpawnReason::Natural | SpawnReason::ChunkGeneration);
    if natural {
        let enabled = OVERWORLD_HOGLINS.load(Ordering::Relaxed);
        let tracked = rules::count_nearby_hoglins(
            event.pos,
            TRACKED_HOGLINS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .values()
                .filter(|(d, _)| d == event.dimension)
                .map(|(_, pos)| *pos),
        );
        let pending = rules::count_nearby_hoglins(
            event.pos,
            PENDING_HOGLIN_SPAWNS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .filter(|(d, _)| d == event.dimension)
                .map(|(_, pos)| *pos),
        );
        if !rules::overworld_hoglin_allowed(event.dimension, enabled, tracked + pending) {
            event.spawn_cancelled = true;
            return Flow::Cancel;
        }
        let mut q = PENDING_HOGLIN_SPAWNS.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() < PENDING_SPAWN_CAP {
            q.push((event.dimension.to_owned(), event.pos));
        }
    }
    for &tag in rules::overworld_hoglin_tags(event.dimension) {
        if let Err(e) = event.mob.add_tag(tag) {
            log::warn!("foundry_settlements: overworld hoglin could not be tagged {tag}: {e:?}");
        }
    }
    Flow::Continue
}

pub fn mob_despawn(host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
    let tags = event.mob.entity().tags(host);
    let overworld = tags.as_ref().is_some_and(|t| t.contains(TAG_OVERWORLD));
    let passing = tags.as_ref().is_some_and(|t| t.contains(TAG_PASSING));
    if rules::keep_from_despawn(overworld, passing) {
        *event.result = Despawn::Deny;
    }
}

pub fn baby_entity_spawn(host: &mut dyn ServerHost, event: &mut BabyEntitySpawnEvent<'_>) -> Flow {
    let tagged = |id: u32| {
        host.entity(id)
            .and_then(|e| e.tags(&*host))
            .is_some_and(|t| t.contains(TAG_OVERWORLD))
    };
    if rules::child_inherits_overworld_hoglin(tagged(event.parent), tagged(event.partner)) {
        if let Some(mut child) = event.child.get_mut() {
            let _ = child.add_tag(TAG_OVERWORLD);
            let _ = child.add_tag(TAG_NEUTRAL);
        }
    }
    Flow::Continue
}

pub fn damage_post(_level: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
    if event.entity <= 0 || event.source.causing <= 0 || event.entity == event.source.causing {
        return;
    }
    if event.container.new_damage() <= 0.0 {
        return;
    }
    let victim = event.entity as u32;
    let flags = table::get(victim);
    if flags.tamed || flags.downed || flags.corpse {
        return;
    }
    let mut q = PENDING_KIN_HITS.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < HIT_CAP {
        q.push((victim, event.source.causing as u32));
    }
}

pub fn living_drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
    let Some(entity) = host.entity(event.entity) else { return Flow::Continue };
    let has_passing = entity.tags(&*host).is_some_and(|t| t.contains(TAG_PASSING));
    if !rules::passing_sniffer_bonus_loot(event.kind, has_passing) {
        return Flow::Continue;
    }
    PASSING_SNIFFERS.lock().unwrap_or_else(|e| e.into_inner()).remove(&event.entity);
    let Some(at) = entity.position(&*host) else { return Flow::Continue };
    let (Ok(table), Ok(damage_type)) = (
        Identifier::parse(rules::PASSING_SNIFFER_LOOT_TABLE),
        Identifier::parse(event.source.damage_type),
    ) else {
        return Flow::Continue;
    };
    let party = |host: &dyn ServerHost, id: i32| u32::try_from(id).ok().filter(|&i| i > 0).and_then(|i| host.entity(i));
    let causing = party(&*host, event.source.causing);
    let direct = party(&*host, event.source.direct);
    let player = causing.filter(|_| event.recently_hit).and_then(|c| c.uuid(host)).and_then(|u| host.player(u));
    match entity.roll_death_loot(host, Some(&table), LootDamageSource::new(&damage_type, causing, direct), player) {
        Ok(stacks) => event.drops.extend(stacks.into_iter().map(|stack| ItemDrop::new(stack, at, [0.0, 0.2, 0.0], 10))),
        Err(e) => log::warn!("foundry: {} was not rolled: {e:?}", rules::PASSING_SNIFFER_LOOT_TABLE),
    }
    Flow::Continue
}

pub fn mob_griefing(host: &dyn Host, event: &mut EntityMobGriefingEvent) {
    if !event.can_grief {
        return;
    }
    let kind = crate::engine::kind_of(host, event.entity);
    let tamed = table::get(event.entity.id().get()).tamed || event.entity.tags(host).is_some_and(|t| t.contains(TAG_TAMED));
    if rules::ravager_griefing_blocked(&kind, tamed) {
        event.can_grief = false;
    }
}

pub fn reset() {
    OVERWORLD_HOGLINS.store(true, Ordering::Relaxed);
    PENDING_KIN_HITS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    TRACKED_HOGLINS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    PENDING_HOGLIN_SPAWNS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    PASSING_SNIFFERS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}
