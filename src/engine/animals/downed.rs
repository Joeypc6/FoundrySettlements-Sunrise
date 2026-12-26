//! Knock-out: the blow, the lying box, waking. Filled by A1.

use crate::core::animals::knock::{
    self, BED_TICK_STEP, Blow, Hit, LOW_HEALTH_SHARE, downed_box, is_forced_damage_type,
    is_hard_excluded_kind, wake_health,
};
use crate::core::animals::{Settings, TAG_CORPSE, TAG_DOWNED};
use crate::core::animals::rescue::rest_bonus;
use crate::core::Line;
use crate::core::body::{DAMAGE_SCALE, Damage, FLAME_BURN, HitKind, damage_kind};
use crate::core::body_armour::{ArmourOutcome, HitReport};
use crate::core::damage_types::ArmourCategory;
use crate::core::health::{CreatureBody, GOLEM, HitOutcome, DEEP_MARK_HP, MARK_BURN, MARK_CUT, MARK_FROST};
use crate::engine::state::{State, try_with_state};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};

const TAG_HELD: &str = "foundry.held";
const TAG_RAID: &str = "foundry_raid";
const TAG_RISEN: &str = "foundry.risen";
const BLUNT_TAG: &str = "foundry:blunt";
const UNDEAD_TAG: &str = "minecraft:undead";
const MAP_CAP: usize = 512;
const BLEED_TICK_STEP: u64 = 100;

static SETTINGS: RwLock<Settings> = RwLock::new(Settings {
    animals: true,
    downed: true,
    downed_seconds: 120,
    death_down_percent: 33,
    low_health_down_percent: 15,
    corpses: true,
    corpse_cap: 128,
    taming: true,
    tame_revenge_percent: 100,
    player_tame_skill: 8,
    training: true,
    bonding: true,
    tamed_undead_burn: false,
    hunger: true,
    hunger_percent: 100,
    creeper_death_explosion: true,
    creeper_death_fire: true,
    creeper_death_block_damage: false,
    creeper_swell_block_damage: true,
    volatile_oil_explodes: true,
});
struct BodyHit {
    entity: u32,
    damage: f32,
    source: String,
    weapon: Option<ItemKey>,
    attacker: Option<EntityTypeKey>,
    /// The damage type the strike was captured with.
    struck_as: Option<String>,
    blunt: bool,
    part: Option<String>,
    /// The attacking entity's id, 0 or less for none.
    by: i32,
    /// A burning arrow: it burns the struck part too.
    burning: bool,
    /// Ticks of levels that did not hold the mob.
    misses: u8,
}

impl BodyHit {
    fn kind(&self, weapon: Option<String>, attacker: Option<String>) -> HitKind {
        crate::engine::damage_types::classify(&crate::core::Hit {
            raw: self.damage,
            fin: self.damage,
            source: self.source.clone(),
            weapon,
            attacker,
            part: None,
            ray: None,
            height: None,
            aim: None,
            from: None,
            struck_as: self.struck_as.clone(),
        })
    }
}

const MAX_MISSES: u8 = 16;

/// A hit whose mob another level holds waits for that level's tick, for a few passes.
fn later(mut hit: BodyHit) -> Option<BodyHit> {
    hit.misses += 1;
    (hit.misses <= MAX_MISSES).then_some(hit)
}

static AIR_ITEM: RwLock<Option<ItemKey>> = RwLock::new(None);
static LAST_BLUNT: Mutex<Option<HashMap<u32, bool>>> = Mutex::new(None);
static PENDING_PARTS: Mutex<Option<HashMap<u32, String>>> = Mutex::new(None);
/// Animals a burning arrow is about to strike.
static FLAMING: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
static LOW_HEALTH: Mutex<Vec<(u32, bool)>> = Mutex::new(Vec::new());
static BODY_HITS: Mutex<Vec<BodyHit>> = Mutex::new(Vec::new());
static FORCED: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
static ON_BED: RwLock<Option<HashMap<u32, f32>>> = RwLock::new(None);
static BLEEDING: RwLock<Option<HashSet<u32>>> = RwLock::new(None);
static ROLL_SEQ: AtomicU64 = AtomicU64::new(1);

fn current_settings() -> Settings {
    *SETTINGS.read().unwrap_or_else(|e| e.into_inner())
}

fn roll_percent(entity: u32, salt: u64) -> u32 {
    let n = ROLL_SEQ.fetch_add(1, Ordering::Relaxed) ^ ((entity as u64) << 17) ^ salt;
    ((n.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) % 100) as u32
}

pub(super) fn has_tag(host: &dyn Host, entity: EntityRef, tag: &str) -> bool {
    entity.tags(host).is_some_and(|t| t.contains(tag))
}

pub(super) fn is_downable(host: &dyn Host, entity: EntityRef, kind: &str) -> bool {
    if is_hard_excluded_kind(kind) {
        return false;
    }
    if entity.tags(host).is_some_and(|t| t.contains(TAG_RAID) || t.contains(TAG_RISEN)) {
        return false;
    }
    super::def(host, kind).is_some()
}

fn set_blunt(entity: u32, blunt: bool) {
    let mut map = LAST_BLUNT.lock().unwrap_or_else(|e| e.into_inner());
    let map = map.get_or_insert_with(HashMap::new);
    if map.len() >= MAP_CAP {
        map.clear();
    }
    if blunt {
        map.insert(entity, true);
    } else {
        map.remove(&entity);
    }
}

fn take_blunt(entity: u32) -> bool {
    LAST_BLUNT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .and_then(|m| m.remove(&entity))
        .unwrap_or(false)
}

pub fn record_part(entity: u32, part: &str) {
    let mut map = PENDING_PARTS.lock().unwrap_or_else(|e| e.into_inner());
    let map = map.get_or_insert_with(HashMap::new);
    if map.len() >= MAP_CAP && !map.contains_key(&entity) {
        map.clear();
    }
    map.insert(entity, part.to_owned());
}

pub fn take_part(entity: u32) -> Option<String> {
    PENDING_PARTS.lock().unwrap_or_else(|e| e.into_inner()).as_mut()?.remove(&entity)
}

fn is_aimed_damage(damage_type: &str, causing: i32, direct: i32) -> bool {
    let short = crate::core::short(damage_type);
    if matches!(short, "arrow" | "trident") {
        return true;
    }
    causing > 0
        && direct == causing
        && !matches!(
            short,
            "thorns"
                | "explosion"
                | "player_explosion"
                | "magic"
                | "indirect_magic"
                | "on_fire"
                | "in_fire"
                | "lava"
                | "fall"
                | "drown"
                | "starve"
                | "freeze"
                | "cramming"
                | "wither"
                | "generic_kill"
                | "out_of_world"
        )
}

pub(crate) fn animal_target(
    host: &dyn ServerHost,
    entity_id: u32,
    kind: &str,
    fallback_pos: [f64; 3],
) -> Option<(crate::core::hitboxes::TargetTransform, crate::core::hitboxes::AnimalShape, Option<[f32; 2]>)> {
    if is_hard_excluded_kind(kind) {
        return None;
    }
    let flags = super::table::get(entity_id);
    if flags.corpse {
        return None;
    }
    let plan = crate::engine::health::plan_id(host, kind)?;
    let entity = host.entity(entity_id);
    let pos = entity.and_then(|e| e.position(host)).unwrap_or(fallback_pos);
    let yaw_deg = entity
        .and_then(|e| e.body_yaw(host).or_else(|| e.rotation(host).map(|r| r[0])))
        .unwrap_or(0.0);
    let downed = flags.downed || entity.is_some_and(|e| has_tag(host, e, TAG_DOWNED));
    let pose = if downed {
        crate::core::hitboxes::Pose::Prone
    } else {
        crate::core::hitboxes::Pose::from_name(
            entity.and_then(|e| e.pose(host)),
            entity.and_then(|e| e.is_crouching(host)).unwrap_or(false),
            entity.and_then(|e| e.is_swimming(host)).unwrap_or(false),
        )
    };
    let base = host.entity_type_dimensions(kind);
    let baby = entity.and_then(|e| host.living(e)).and_then(|l| l.baby(host)) == Some(true);
    let shape_size = base.map(|d| {
        let factor = if baby { 0.5 } else { 1.0 };
        [d.width * factor, d.height * factor]
    });
    let size = shape_size.map(|[w, h]| {
        if downed {
            let box_dim = downed_box(w);
            [box_dim[0], box_dim[1]]
        } else {
            [w, h]
        }
    });
    let shape = match shape_size {
        Some([w, h]) => crate::core::hitboxes::AnimalShape::for_plan(&plan, w, h),
        None => crate::core::hitboxes::AnimalShape::for_plan(&plan, 0.0, 0.0),
    };
    Some((crate::core::hitboxes::TargetTransform { pos, yaw_deg, pose }, shape, size))
}

pub fn attack_entity(host: &mut dyn ServerHost, event: &AttackEntityEvent<'_>) {
    if event.entity <= 0 {
        return;
    }
    let target_id = event.entity as u32;
    let Some(player) = host.players().acting_player() else { return };
    let Some(body) = player.body(&*host) else { return };
    let attacker = body.entity();
    let Some(eye) = attacker.eye_position(&*host) else { return };
    let Some([yaw, pitch]) = attacker.rotation(&*host) else { return };
    let Some((target, shape, size)) = animal_target(&*host, target_id, event.kind, event.pos) else { return };
    let dir = crate::core::hitboxes::look_dir(yaw, pitch);
    let reach = crate::engine::hitscan::attack_reach(&*host, attacker).filter(|&reach| {
        crate::core::hitboxes::melee_animal_ray_possible(eye, dir, reach, target, shape, size)
    });
    let Some(reach) = reach else {
        take_part(target_id);
        return;
    };
    let part = crate::core::hitboxes::resolve_animal_ray(
        eye,
        dir,
        (reach + crate::core::hitboxes::MELEE_REACH_SLACK) as f32,
        target,
        shape,
        size,
    );
    crate::engine::hitscan::debug::record_animal(player.level(&*host), target, shape, size, part);
    record_part(target_id, part);
}

pub fn projectile_impact(host: &mut dyn ServerHost, event: &ProjectileImpactEvent<'_>) {
    let Some(target_id) = event.entity else { return };
    let Some((target, shape, size)) = animal_target(&*host, target_id, event.entity_kind, event.at) else { return };
    let start = host.entity(event.projectile).and_then(|proj| {
        proj.previous_position(&*host).or_else(|| {
            proj.delta_movement(&*host).map(|v| [event.at[0] - v[0], event.at[1] - v[1], event.at[2] - v[2]])
        })
    });
    let part = match start {
        Some(prev) => crate::core::hitboxes::resolve_animal_segment(prev, event.at, target, shape, size),
        None => crate::core::hitboxes::resolve_animal_point(event.at, target, shape, size),
    };
    let level = host.entity(target_id).and_then(|e| e.level(&*host));
    crate::engine::hitscan::debug::record_animal(level, target, shape, size, part);
    record_part(target_id, part);
    let burning = host.entity(event.projectile).and_then(|proj| proj.is_on_fire(&*host)) == Some(true);
    let mut flaming = FLAMING.lock().unwrap_or_else(|e| e.into_inner());
    let flaming = flaming.get_or_insert_with(HashSet::new);
    if burning && flaming.len() < MAP_CAP {
        flaming.insert(target_id);
    } else {
        flaming.remove(&target_id);
    }
}

/// Marks an entity's next lethal blow as forced death (no knock-out roll); called by A2's `corpse::mark_kill`.
pub fn mark_forced(entity: u32) {
    let mut set = FORCED.lock().unwrap_or_else(|e| e.into_inner());
    let set = set.get_or_insert_with(HashSet::new);
    if set.len() >= MAP_CAP {
        set.clear();
    }
    set.insert(entity);
}

fn take_forced(entity: u32) -> bool {
    FORCED.lock().unwrap_or_else(|e| e.into_inner()).as_mut().is_some_and(|s| s.remove(&entity))
}

fn set_on_bed(entity: u32, bonus: Option<f32>) {
    let mut map = ON_BED.write().unwrap_or_else(|e| e.into_inner());
    let map = map.get_or_insert_with(HashMap::new);
    if let Some(bonus) = bonus {
        if map.len() >= MAP_CAP {
            map.clear();
        }
        map.insert(entity, bonus);
    } else {
        map.remove(&entity);
    }
}

fn bed_bonus_cached(entity: u32) -> Option<f32> {
    ON_BED.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&entity).copied())
}

fn set_bleeding(entity: u32, active: bool) {
    let mut set = BLEEDING.write().unwrap_or_else(|e| e.into_inner());
    let set = set.get_or_insert_with(HashSet::new);
    if active {
        if set.len() >= MAP_CAP {
            set.clear();
        }
        set.insert(entity);
    } else {
        set.remove(&entity);
    }
}

fn is_bleeding_cached(entity: u32) -> bool {
    BLEEDING.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(&entity))
}

fn wound_mark(damage_type: &str, sharp: bool) -> u8 {
    if matches!(damage_kind(damage_type, None, None), HitKind::Wound(Damage::Burn)) {
        MARK_BURN
    } else if crate::core::short(damage_type) == "freeze" {
        MARK_FROST
    } else if sharp {
        MARK_CUT
    } else {
        0
    }
}

/// Whether the blow cuts, and the share of it that carries on to the parent part.
fn wound_shape(kind: HitKind, blunt: bool) -> (bool, f32) {
    let (category, spread) = match kind {
        HitKind::Wound(damage) => (damage.armour_category(), 0.0),
        HitKind::Profiled(profile) => (profile.armour, profile.spread),
        HitKind::Diffuse | HitKind::Instant => return (false, 0.0),
    };
    (!blunt && category == ArmourCategory::Sharp, spread)
}

fn block_id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<&str> {
    level.block_state(host, pos)?.block().id(host)
}

fn on_animal_bed(host: &dyn Host, level: LevelRef, entity: EntityRef) -> Option<f32> {
    let pos = entity.position(host)?;
    let (x, y, z) = (pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32);
    block_id_at(host, level, [x, y, z]).and_then(rest_bonus).or_else(|| block_id_at(host, level, [x, y - 1, z]).and_then(rest_bonus))
}

pub(super) fn in_fire_or_lava(host: &dyn Host, level: LevelRef, entity: EntityRef) -> bool {
    if entity.is_in_lava(host) == Some(true) {
        return true;
    }
    let Some([x, y, z]) = entity.block_position(host) else { return false };
    [y, y + 1].into_iter().any(|y| {
        matches!(
            block_id_at(host, level, [x, y, z]),
            Some("minecraft:fire" | "minecraft:soul_fire" | "minecraft:lava" | "minecraft:campfire" | "minecraft:soul_campfire" | "minecraft:magma_block")
        )
    })
}

pub(super) fn game_time(host: &dyn ServerHost) -> u64 {
    host.level(crate::engine::DIMENSION).and_then(|l| l.game_time(host)).unwrap_or(0).max(0) as u64
}

pub(super) fn apply_lying_pose(host: &mut dyn ServerHost, entity: EntityRef, kind: &str, now: u64) {
    if kind == "minecraft:camel" {
        let mut nbt = Compound::new();
        nbt.insert(JavaString::from("LastPoseTick"), Tag::Long(-(now as i64).max(1)));
        let _ = entity.merge_nbt(host, nbt);
        return;
    }
    let _ = entity.set_pose(host, Pose::Sleeping, false);
}

fn sync_herd_down_until(host: &mut dyn ServerHost, entity: EntityRef, down_until: u64) {
    let Some(uuid) = entity.uuid(host) else { return };
    try_with_state(|state| {
        for camp in &mut state.camps {
            if let Some(row) = camp.herd.iter_mut().find(|a| a.uuid == uuid) {
                row.data.down_until = down_until;
            }
        }
    });
}

fn enter_downed(host: &mut dyn ServerHost, entity: EntityRef, kind: &str, now: u64, rules: &Settings) {
    if kind == "minecraft:chicken" {
        let mut nbt = Compound::new();
        nbt.insert(JavaString::from("EggLayTime"), Tag::Int(i32::MAX));
        let _ = entity.merge_nbt(host, nbt);
    }
    if kind == "minecraft:camel" {
        apply_lying_pose(host, entity, kind, now);
    }
    super::table::set_downed(host, entity, true);
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_ai_paused(host, true);
        let _ = mob.set_target(host, None);
        let _ = mob.set_brain_target(host, None);
    }
    let _ = entity.detach_leash(host, true);
    let _ = entity.stop_riding(host);
    let _ = entity.eject_passengers(host);
    if kind != "minecraft:camel" {
        apply_lying_pose(host, entity, kind, now);
    }
    if host.entity_type_in_tag(kind, UNDEAD_TAG) {
        let on_flame = host.level(crate::engine::DIMENSION).is_some_and(|l| in_fire_or_lava(&*host, l, entity));
        if !on_flame {
            let _ = entity.clear_fire(host);
        }
    }
    let mut data = super::read(host, entity).unwrap_or_default();
    super::tame::keep_persistent(host, entity, &mut data);
    data.down_until = knock::wake_at(now, rules, false);
    super::write(host, entity, &data);
    let on_bed = host.level(crate::engine::DIMENSION).and_then(|l| on_animal_bed(&*host, l, entity));
    set_on_bed(entity.id().get(), on_bed);
    sync_herd_down_until(host, entity, data.down_until);
}

fn is_blunt_hit(level: &dyn HitHost, event: &LivingIncomingDamageEvent<'_>) -> bool {
    if event.source.causing <= 0 || event.source.direct != event.source.causing {
        return false;
    }
    if matches!(
        crate::core::short(event.source.damage_type),
        "thorns" | "explosion" | "player_explosion" | "magic" | "indirect_magic" | "on_fire" | "in_fire" | "lava" | "fall" | "generic_kill" | "out_of_world"
    ) {
        return false;
    }
    // Both players and colonists (which attack through the crew's fake player) carry `Holder::Player`.
    let by_player_or_colonist = matches!(level.causing().and_then(|c| c.holder()), Some(Holder::Player(_)));
    if !by_player_or_colonist {
        return false;
    }
    let Some(stack) = event.causing_weapon else {
        return true;
    };
    if stack.count() == 0 {
        return true;
    }
    let air = AIR_ITEM.read().unwrap_or_else(|e| e.into_inner()).as_ref().copied();
    if air == Some(stack.item()) {
        return true;
    }
    Identifier::parse(BLUNT_TAG)
        .ok()
        .and_then(|id| level.tags().key(&id))
        .is_some_and(|tag| level.tags().is_in_tag(stack.item(), tag.typed::<ItemKey>()) == Some(true))
}

/// A1.
pub fn register(_r: &mut dyn Registrar) {}

/// A1.
pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    crate::engine::mobs::cure::joined(host, entity, kind);
    let downed = super::table::get(entity.id().get()).downed || has_tag(&*host, entity, TAG_DOWNED);
    if !downed {
        return;
    }
    // The downed animal stays paused; the saved pause is not relied on.
    if let Some(mob) = host.mob(entity)
        && mob.ai_paused(&*host) != Some(true)
    {
        let paused = mob.set_ai_paused(host, true);
        let _ = mob.set_target(host, None);
        let _ = mob.set_brain_target(host, None);
        log::info!("foundry: a downed {kind} joined unpaused; paused again: {paused:?}");
    }
    let now = game_time(&*host);
    apply_lying_pose(host, entity, kind, now);
    if let Some(level) = host.level(crate::engine::DIMENSION) {
        set_on_bed(entity.id().get(), on_animal_bed(&*host, level, entity));
    }
}

/// A1.
pub fn incoming(level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    let Ok(id) = u32::try_from(event.entity) else { return Flow::Continue };
    if is_hard_excluded_kind(event.kind) {
        return Flow::Continue;
    }
    let flags = super::table::get(id);
    if flags.corpse {
        return Flow::Continue;
    }
    set_blunt(id, is_blunt_hit(level, event));
    Flow::Continue
}

/// A1.
pub fn death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
    let settings = current_settings();
    if !settings.animals || !settings.downed {
        return Flow::Continue;
    }
    let Some(entity) = host.entity(event.entity) else { return Flow::Continue };
    if !is_downable(&*host, entity, event.kind) {
        return Flow::Continue;
    }
    let flags = super::table::get(event.entity);
    if flags.corpse || has_tag(&*host, entity, TAG_CORPSE) {
        return Flow::Continue;
    }
    let already_down = flags.downed || has_tag(&*host, entity, TAG_DOWNED);
    let blunt = take_blunt(event.entity);
    let forced_death = is_forced_damage_type(event.source.damage_type) || take_forced(event.entity);
    let max = host.living(entity).and_then(|l| l.max_health(&*host)).unwrap_or(10.0);
    let blow = Blow { health_after: 0.0, max, blunt, lethal: true, already_down, forced_death };
    let now = game_time(&*host);
    if matches!(knock::knock(&blow, &settings, roll_percent(event.entity, now)), Hit::Down) {
        if let Some(living) = host.living(entity) {
            let _ = living.set_health(host, 1.0);
        }
        enter_downed(host, entity, event.kind, now, &settings);
        return Flow::Cancel;
    }
    if already_down {
        set_on_bed(event.entity, None);
        super::table::set_downed(host, entity, false);
    }
    Flow::Continue
}

/// Whether a blow lands on an animal's body: players, colonists and raiders keep their own health models.
fn takes_body_hit(kind: &str, damage_type: &str, dealt: f32) -> bool {
    !is_hard_excluded_kind(kind) && !is_forced_damage_type(damage_type) && dealt > 0.0
}

/// One queued blow on an animal's body: the weapon's profile decides the wound and the spread.
fn strike(body: &mut CreatureBody, kind: HitKind, damage: f32, blunt: bool, part: Option<&str>, height: Option<f32>, seed: u64) -> Option<(HitOutcome, bool)> {
    let (sharp, spread) = wound_shape(kind, blunt);
    let damage = match kind {
        HitKind::Profiled(profile) if body.plan_id == GOLEM => damage * profile.mechanical,
        _ => damage,
    };
    Some((body.hit_spread_at(part, damage, sharp, spread, height, seed)?, sharp))
}

/// A burning arrow's burn on the part it struck; whether it killed.
fn scorch(body: &mut CreatureBody, part: &str, seed: u64) -> bool {
    let Some(outcome) = body.hit_spread(Some(part), FLAME_BURN, false, 0.0, seed ^ 1) else { return false };
    body.mark(MARK_BURN, false, &outcome.part);
    outcome.vital_killed
}

/// Marks the part the hit would have hurt and leaves the body unhurt. Whether it left a mark.
fn mark_only(body: &mut CreatureBody, kind: HitKind, hit: &BodyHit, height: Option<f32>, seed: u64) -> bool {
    let Some((outcome, sharp)) = strike(&mut body.clone(), kind, hit.damage, hit.blunt, hit.part.as_deref(), height, seed) else { return false };
    let mark = wound_mark(&hit.source, sharp);
    mark != 0 && body.mark(mark, outcome.damage >= DEEP_MARK_HP, &outcome.part)
}

/// A1.
pub fn damaged(level: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
    let Ok(id) = u32::try_from(event.entity) else { return };
    if !takes_body_hit(event.kind, event.source.damage_type, event.container.health_damage()) {
        let _ = take_blunt(id);
        let _ = take_part(id);
        return;
    }
    let flags = super::table::get(id);
    if flags.downed || flags.corpse {
        let _ = take_blunt(id);
        let _ = take_part(id);
        return;
    }
    let blunt = take_blunt(id);
    let part = take_part(id).filter(|_| is_aimed_damage(event.source.damage_type, event.source.causing, event.source.direct));
    let burning = crate::core::short(event.source.damage_type) == "arrow" && FLAMING.lock().unwrap_or_else(|e| e.into_inner()).as_mut().is_some_and(|s| s.remove(&id));
    let dmg = event.container.health_damage();
    let causing = level.causing();
    let attacker = causing.as_ref().and_then(|c| c.kind());
    let weapon = causing.and_then(|c| c.with_hand_item(Hand::Main, |v| v.project()).flatten()).map(|s| s.item());
    let struck_as = crate::engine::weapon_profiles::struck_as(event.entity, event.source);
    {
        let mut hits = BODY_HITS.lock().unwrap_or_else(|e| e.into_inner());
        if hits.len() < MAP_CAP {
            hits.push(BodyHit { entity: id, damage: dmg, source: event.source.damage_type.to_owned(), weapon, attacker, struck_as, blunt, part, by: event.source.causing, burning, misses: 0 });
        }
    }
    let Some((health, max)) = level.victim().and_then(|v| Some((v.health()?, v.max_health()?))) else { return };
    if health <= 0.0 || max <= 0.0 || health > max * LOW_HEALTH_SHARE {
        return;
    }
    let mut queue = LOW_HEALTH.lock().unwrap_or_else(|e| e.into_inner());
    if queue.len() < MAP_CAP && !queue.iter().any(|(e, _)| *e == id) {
        queue.push((id, blunt));
    }
}

/// A1.
pub fn ticked(host: &mut HostSide<'_>, event: &mut EntityTickPostEvent<'_>) {
    let HostSide::Server(host) = host else { return };
    let host: &mut dyn ServerHost = *host;
    let flags = super::table::get(event.entity);
    put_out(host, event, flags);
    if !flags.corpse && is_bleeding_cached(event.entity) {
        if let Some(level) = host.level(event.dimension) {
            let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
            if now.wrapping_add(u64::from(event.entity)) % BLEED_TICK_STEP == 0 {
                if let Some(entity) = host.entity(event.entity) {
                    if let Some(mut data) = super::read(host, entity) {
                        if let Some(body) = data.body.as_mut() {
                            let (downed, dead) = body.tick_bleeding(BLEED_TICK_STEP);
                            let still = body.bleed_rate() > 0.0 || body.blood_loss > 0.0;
                            set_bleeding(event.entity, still);
                            super::write(host, entity, &data);
                            if dead {
                                let _ = entity.kill(host);
                                return;
                            }
                            let settings = current_settings();
                            if downed && !flags.downed && settings.animals && settings.downed && is_downable(&*host, entity, event.kind) {
                                enter_downed(host, entity, event.kind, now, &settings);
                            }
                        } else {
                            set_bleeding(event.entity, false);
                        }
                    } else {
                        set_bleeding(event.entity, false);
                    }
                }
            }
        }
    }
    if !flags.downed && !flags.corpse {
        return;
    }
    let Some(level) = host.level(event.dimension) else { return };
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    if now.wrapping_add(event.entity as u64) % BED_TICK_STEP != 0 {
        return;
    }
    let Some(entity) = host.entity(event.entity) else { return };
    // A pose set while the animal joins does not hold.
    if event.kind != "minecraft:camel" && entity.pose(&*host) != Some("sleeping") {
        log::info!("foundry: a {} that should lie stood; laid down again", event.kind);
        apply_lying_pose(host, entity, event.kind, now);
    }
    if !flags.downed {
        return;
    }
    let on_bed = on_animal_bed(&*host, level, entity);
    set_on_bed(event.entity, on_bed);
    if has_tag(&*host, entity, TAG_HELD) {
        return;
    }
    let mut data = super::read(host, entity).unwrap_or_default();
    if data.down_until == 0 {
        data.down_until = knock::wake_at(now, &current_settings(), false);
        super::write(host, entity, &data);
        return;
    }
    if let Some(bonus) = on_bed {
        data.down_until = data.down_until.saturating_sub(bed_extra_ticks(bonus));
        super::write(host, entity, &data);
    }
    if now >= data.down_until {
        let _ = wake(host, entity);
    }
}

/// Whether fire that no flame or lava feeds is put out on an undead: a downed one, or a tamed one not let burn.
fn spared(flags: crate::core::animals::Flags, may_burn: bool) -> bool {
    !flags.corpse && (flags.downed || flags.tamed && !may_burn)
}

/// The sun lights an undead in its own tick and the next one hurts it, so a spared one is put out in between.
fn put_out(host: &mut dyn ServerHost, event: &EntityTickPostEvent<'_>, flags: crate::core::animals::Flags) {
    if !spared(flags, current_settings().tamed_undead_burn) || !host.entity_type_in_tag(event.kind, UNDEAD_TAG) {
        return;
    }
    let (Some(entity), Some(level)) = (host.entity(event.entity), host.level(event.dimension)) else { return };
    if entity.fire_ticks(&*host).unwrap_or(0) > 0 && !in_fire_or_lava(&*host, level, entity) {
        let _ = entity.clear_fire(host);
    }
}

/// Wake time taken off per bed tick, on top of the time that passes anyway.
fn bed_extra_ticks(bonus: f32) -> u64 {
    (BED_TICK_STEP as f32 * (bonus - 1.0)) as u64
}

/// A1.
pub fn healed(event: &mut LivingHealEvent<'_>) -> Flow {
    if event.amount > 0.0 {
        if let Some(bonus) = bed_bonus_cached(event.entity) {
            event.amount *= bonus;
        }
    }
    Flow::Continue
}

/// A1.
pub fn change_target(_host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
    let self_flags = super::table::get(event.mob.entity().id().get());
    if (self_flags.downed || self_flags.corpse) && event.new_target.is_some() {
        *event.new_target = None;
        return Flow::Continue;
    }
    if let Some(target) = *event.new_target {
        let flags = super::table::get(target.id().get());
        if flags.downed || flags.corpse {
            *event.new_target = None;
        }
    }
    Flow::Continue
}

/// A1.
pub fn interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let id = u32::try_from(event.entity).ok()?;
    match host {
        HostSide::Server(host) => {
            let host: &dyn ServerHost = *host;
            let downed = super::table::get(id).downed
                || host.entity(id).is_some_and(|e| has_tag(host, e, TAG_DOWNED));
            downed.then_some(InteractionResult::Consume)
        }
        HostSide::Client(host) => {
            let host: &dyn ClientHost = *host;
            if matches!(event.kind, "minecraft:fox" | "minecraft:cat") || is_hard_excluded_kind(event.kind) {
                return None;
            }
            // An unlisted mod mob may sleep on its own, so only the server, which knows whether it is downed, takes its click.
            if super::def(host, event.kind).is_none() || !super::listed(host, event.kind) {
                return None;
            }
            let sleeping = host.entity(id).and_then(|e| e.pose(host)) == Some("sleeping");
            sleeping.then_some(InteractionResult::Consume)
        }
    }
}

/// A1.
pub fn size(host: &dyn Host, event: &mut EntitySizeEvent<'_>) {
    if !matches!(event.pose, Pose::Sleeping) {
        return;
    }
    let Some(kind) = event.entity.kind(host).and_then(|k| k.id(host)) else { return };
    let kind = kind.as_str();
    if !crate::core::animals::corpse::is_corpse_eligible_kind(kind)
        || matches!(kind, "minecraft:villager" | "minecraft:wandering_trader")
    {
        return;
    }
    let base_width = host.entity_type_dimensions(kind).map(|d| d.width).unwrap_or(event.old_size[0]);
    let baby = host.living(event.entity).and_then(|l| l.baby(host)) == Some(true);
    let width = if baby { base_width * 0.5 } else { base_width };
    *event.size = downed_box(width);
}

/// A1.
pub fn level_tick(host: &mut dyn ServerHost, _level: LevelRef, state: &mut State, now: u64) {
    let settings = Settings::of(&state.rules);
    *SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = settings;
    if AIR_ITEM.read().unwrap_or_else(|e| e.into_inner()).is_none() {
        if let Some(key) = Identifier::parse("minecraft:air").ok().and_then(|id| host.item_key(&id)) {
            *AIR_ITEM.write().unwrap_or_else(|e| e.into_inner()) = Some(key);
        }
    }
    body_hits(host, state, now, &settings, false);
    let pending = {
        let mut queue = LOW_HEALTH.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *queue)
    };
    if pending.is_empty() || !settings.animals || !settings.downed {
        return;
    }
    for (id, blunt) in pending {
        let Some(entity) = host.entity(id) else { continue };
        let Some(living) = host.living(entity) else { continue };
        if living.alive(&*host) != Some(true) {
            continue;
        }
        let Some(kind) = entity.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()) else { continue };
        if !is_downable(&*host, entity, &kind) {
            continue;
        }
        let flags = super::table::get(id);
        if flags.downed || flags.corpse || has_tag(&*host, entity, TAG_DOWNED) || has_tag(&*host, entity, TAG_CORPSE) {
            continue;
        }
        let (Some(health), Some(max)) = (living.health(&*host), living.max_health(&*host)) else { continue };
        if health <= 0.0 || max <= 0.0 {
            continue;
        }
        let forced_death = take_forced(id);
        let blow = Blow { health_after: health, max, blunt, lethal: false, already_down: false, forced_death };
        if matches!(knock::knock(&blow, &settings, roll_percent(id, now)), Hit::Down) {
            enter_downed(host, entity, &kind, now, &settings);
            if let Some(uuid) = entity.uuid(host) {
                let until = knock::wake_at(now, &settings, false);
                for camp in &mut state.camps {
                    if let Some(row) = camp.herd.iter_mut().find(|a| a.uuid == uuid) {
                        row.data.down_until = until;
                    }
                }
            }
        }
    }
}

/// A level other than the overworld: marks its own mobs where the queued hits landed. Vanilla health alone decides
/// there, so these hits cost no body part, bleed nobody and down nobody (#220-#224 change the look only).
pub fn away_tick(host: &mut dyn ServerHost, level: LevelRef) {
    if BODY_HITS.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
        return;
    }
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    try_with_state(|state| {
        if state.loaded {
            let settings = Settings::of(&state.rules);
            body_hits(host, state, now, &settings, true);
        }
    });
}

/// The queued blows on the bodies of the mobs in the level in place; `marks_only` leaves the parts unhurt.
fn body_hits(host: &mut dyn ServerHost, state: &mut State, now: u64, settings: &Settings, marks_only: bool) {
    let hits = {
        let mut queue = BODY_HITS.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *queue)
    };
    let mut missed = Vec::new();
    for hit in hits {
        let id = hit.entity;
        let Some(entity) = host.entity(id) else {
            missed.extend(later(hit));
            continue;
        };
        let Some(living) = host.living(entity) else { continue };
        if living.alive(&*host) != Some(true) {
            continue;
        }
        let Some(kind) = entity.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()) else { continue };
        if is_hard_excluded_kind(&kind) {
            continue;
        }
        let flags = super::table::get(id);
        if flags.corpse || has_tag(&*host, entity, TAG_CORPSE) {
            continue;
        }
        let stage = if living.baby(&*host) == Some(true) { crate::core::health::Stage::Baby } else { crate::core::health::Stage::Adult };
        let height = (hit.by > 0).then(|| hit.by as u32).and_then(|by| {
            let attacker = host.entity(by)?.bounding_box(&*host)?;
            crate::core::body::attacker_height(attacker, entity.bounding_box(&*host)?)
        });
        let mut data = super::read(host, entity).unwrap_or_default();
        if data.body.is_none() {
            data.body = crate::engine::health::creature_body(&*host, &kind, stage);
        }
        let Some(body) = data.body.as_mut() else { continue };
        let seed = now ^ (u64::from(id) << 13) ^ ROLL_SEQ.fetch_add(1, Ordering::Relaxed);
        crate::engine::weapon_profiles::note_weapon(&*host, hit.weapon);
        let kind_of_hit = hit.kind(hit.weapon.and_then(|k| k.id(&*host).map(str::to_owned)), hit.attacker.and_then(|k| k.id(&*host).map(|n| n.as_str().to_owned())));
        if marks_only {
            if mark_only(body, kind_of_hit, &hit, height, seed) {
                super::write(host, entity, &data);
            }
            continue;
        }
        let Some((mut outcome, sharp)) = strike(body, kind_of_hit, hit.damage, hit.blunt, hit.part.as_deref(), height, seed) else { continue };
        let mark = wound_mark(&hit.source, sharp);
        if mark != 0 {
            body.mark(mark, outcome.damage >= DEEP_MARK_HP, &outcome.part);
        }
        if hit.burning {
            outcome.vital_killed |= scorch(body, &outcome.part, seed);
        }
        let report = HitReport {
            part: Line { en: outcome.part.clone(), ..Line::default() },
            organ: None,
            damage: match kind_of_hit {
                HitKind::Wound(damage) => damage,
                HitKind::Profiled(profile) => profile.injury,
                HitKind::Diffuse | HitKind::Instant => Damage::Blunt,
            },
            armour: ArmourOutcome::Penetrate,
            lost: outcome.damage / DAMAGE_SCALE,
        };
        crate::engine::hitscan::debug::report(host, &report);
        let bleeding = body.bleed_rate() > 0.0 || body.blood_loss > 0.0;
        set_bleeding(id, bleeding);
        super::write(host, entity, &data);
        if outcome.vital_killed {
            let _ = entity.kill(host);
            continue;
        }
        if outcome.downed && settings.animals && settings.downed && is_downable(&*host, entity, &kind) && !flags.downed && !has_tag(&*host, entity, TAG_DOWNED) {
            enter_downed(host, entity, &kind, now, &settings);
            if let Some(uuid) = entity.uuid(host) {
                let until = knock::wake_at(now, &settings, false);
                for camp in &mut state.camps {
                    if let Some(row) = camp.herd.iter_mut().find(|a| a.uuid == uuid) {
                        row.data.down_until = until;
                    }
                }
            }
        }
    }
    if !missed.is_empty() {
        let mut queue = BODY_HITS.lock().unwrap_or_else(|e| e.into_inner());
        let newer = std::mem::replace(&mut *queue, missed);
        queue.extend(newer);
        queue.truncate(MAP_CAP);
    }
}

/// A1.
pub fn knock_out(host: &mut dyn ServerHost, animal: EntityRef) -> bool {
    let Some(kind) = animal.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()) else { return false };
    if !is_downable(&*host, animal, &kind) {
        return false;
    }
    let flags = super::table::get(animal.id().get());
    if flags.downed || flags.corpse || has_tag(&*host, animal, TAG_DOWNED) || has_tag(&*host, animal, TAG_CORPSE) {
        return false;
    }
    let now = game_time(&*host);
    let settings = current_settings();
    enter_downed(host, animal, &kind, now, &settings);
    true
}

/// A1.
pub fn wake(host: &mut dyn ServerHost, animal: EntityRef) -> bool {
    let downed = super::table::get(animal.id().get()).downed || has_tag(&*host, animal, TAG_DOWNED);
    if !downed {
        return false;
    }
    let kind = animal.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()).unwrap_or_default();
    let now = game_time(&*host);
    set_on_bed(animal.id().get(), None);
    super::table::set_downed(host, animal, false);
    if let Some(living) = host.living(animal) {
        if let (Some(cur), Some(max)) = (living.health(&*host), living.max_health(&*host)) {
            let _ = living.set_health(host, wake_health(cur, max));
        }
    }
    if let Some(mob) = host.mob(animal) {
        let _ = mob.set_ai_paused(host, false);
    }
    if kind == "minecraft:camel" {
        let mut nbt = Compound::new();
        nbt.insert(JavaString::from("LastPoseTick"), Tag::Long((now as i64).max(1)));
        let _ = animal.merge_nbt(host, nbt);
    } else {
        let _ = animal.set_pose(host, Pose::Standing, false);
    }
    if kind == "minecraft:chicken" {
        let mut nbt = Compound::new();
        nbt.insert(JavaString::from("EggLayTime"), Tag::Int(6000));
        let _ = animal.merge_nbt(host, nbt);
    }
    let mut data = super::read(host, animal).unwrap_or_default();
    data.down_until = 0;
    if let Some(body) = data.body.as_mut() {
        body.heal(4.0);
        set_bleeding(animal.id().get(), body.bleed_rate() > 0.0 || body.blood_loss > 0.0);
    }
    super::write(host, animal, &data);
    sync_herd_down_until(host, animal, 0);
    true
}

/// A1.
pub fn reset() {
    *SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = Settings::default();
    *AIR_ITEM.write().unwrap_or_else(|e| e.into_inner()) = None;
    *LAST_BLUNT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *PENDING_PARTS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    LOW_HEALTH.lock().unwrap_or_else(|e| e.into_inner()).clear();
    BODY_HITS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *FORCED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *ON_BED.write().unwrap_or_else(|e| e.into_inner()) = None;
    *BLEEDING.write().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_downed_or_tamed_undead_is_spared_the_sun_and_a_wild_one_or_a_body_is_not() {
        let flags = |tamed, downed, corpse| crate::core::animals::Flags { tamed, downed, corpse, ..Default::default() };
        assert!(spared(flags(true, false, false), false));
        assert!(!spared(flags(true, false, false), true));
        assert!(spared(flags(false, true, false), false) && spared(flags(true, true, false), true));
        assert!(!spared(flags(false, false, false), false) && !spared(flags(false, true, true), false));
    }

    #[test]
    fn a_sleeping_spot_wakes_a_downed_animal_slower_than_a_bed() {
        let bed = rest_bonus(crate::core::animals::ANIMAL_BED).map(bed_extra_ticks);
        let spot = rest_bonus(crate::core::animals::ANIMAL_SLEEPING_SPOT).map(bed_extra_ticks);
        assert_eq!(bed, Some(BED_TICK_STEP));
        assert_eq!(spot, Some(BED_TICK_STEP / 2));
    }

    #[test]
    fn a_hit_on_a_mob_of_another_level_waits_and_is_given_up_after_a_while() {
        let mut hit = BodyHit { entity: 1, damage: 2.0, source: "minecraft:player_attack".into(), weapon: None, attacker: None, struck_as: None, blunt: false, part: None, by: 0, burning: false, misses: 0 };
        for misses in 1..=MAX_MISSES {
            hit = later(hit).expect("still waiting");
            assert_eq!((hit.entity, hit.damage, hit.misses), (1, 2.0, misses));
        }
        assert!(later(hit).is_none());
    }

    #[test]
    fn damage_types_pick_the_wound_mark() {
        assert_eq!(wound_mark("minecraft:on_fire", false), MARK_BURN);
        assert_eq!(wound_mark("minecraft:fireball", true), MARK_BURN);
        assert_eq!(wound_mark("minecraft:freeze", false), MARK_FROST);
        assert_eq!(wound_mark("minecraft:player_attack", true), MARK_CUT);
        assert_eq!(wound_mark("minecraft:fall", false), 0);
    }

    #[test]
    fn the_damage_profile_decides_cut_and_spread() {
        let profiles = crate::core::damage_types::Registry::shipped();
        let shape = |id: &str, blunt| wound_shape(profiles.get(id).unwrap().hit_kind(), blunt);
        assert_eq!(shape("foundry_settlements:stab", false), (true, 0.0));
        assert_eq!(shape("foundry_settlements:blunt", false), (false, 0.2));
        assert_eq!(shape("foundry_settlements:cut", true), (false, 0.0));
    }

    #[test]
    fn forced_blunt_and_bed_caches_round_trip_and_reset() {
        let _q = crate::engine::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        mark_forced(42);
        assert!(take_forced(42));
        assert!(!take_forced(42));

        set_blunt(7, true);
        set_blunt(7, false);
        assert!(!take_blunt(7));
        set_blunt(8, true);
        assert!(take_blunt(8));
        assert!(!take_blunt(8));

        set_on_bed(11, Some(1.5));
        assert_eq!(bed_bonus_cached(11), Some(1.5));
        set_on_bed(11, None);
        assert_eq!(bed_bonus_cached(11), None);

        mark_forced(99);
        set_blunt(99, true);
        set_on_bed(99, Some(2.0));
        reset();
        assert!(!take_forced(99));
        assert!(!take_blunt(99));
        assert_eq!(bed_bonus_cached(99), None);
    }

    #[test]
    fn pending_part_cache_and_aimed_damage_filter() {
        let _q = crate::engine::state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        record_part(55, "front_left_leg");
        assert_eq!(take_part(55).as_deref(), Some("front_left_leg"));
        assert_eq!(take_part(55), None);

        record_part(56, "head");
        reset();
        assert_eq!(take_part(56), None);

        assert!(is_aimed_damage("minecraft:player_attack", 1, 1));
        assert!(is_aimed_damage("minecraft:mob_attack", 2, 2));
        assert!(is_aimed_damage("minecraft:arrow", 1, 99));
        assert!(!is_aimed_damage("minecraft:in_fire", 0, 0));
        assert!(!is_aimed_damage("minecraft:fall", 0, 0));
        assert!(!is_aimed_damage("minecraft:explosion", 1, 1));
        assert!(!is_aimed_damage("minecraft:generic_kill", 1, 1));
    }
}

#[cfg(test)]
mod damage_model_tests {
    use super::*;
    use crate::core::health::{HealthData, Stage};
    use crate::core::weapon_profiles::{Bindings, Registry};

    fn cow() -> CreatureBody {
        let (data, problems) = HealthData::load([
            ("foundry_settlements", "body/quadruped", include_str!("../../../data/foundry_settlements/foundry_health/body/quadruped.json")),
            ("foundry_settlements", "cow", include_str!("../../../data/foundry_settlements/foundry_health/cow.json")),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        CreatureBody::from_creature(&data.creature("minecraft:cow", || None).unwrap(), Stage::Adult)
    }

    /// What a player's swing with `item` does, by the shipped weapon bindings and profiles.
    fn swing(item: &str) -> HitKind {
        let mut profiles = Registry::default();
        for (id, json) in [
            ("foundry_settlements:vanilla_melee_cut", include_str!("../../../data/foundry_settlements/foundry_weapons/vanilla_melee_cut.json")),
            ("foundry_settlements:vanilla_melee_blunt", include_str!("../../../data/foundry_settlements/foundry_weapons/vanilla_melee_blunt.json")),
        ] {
            profiles.insert_json(id, json, |_| true).unwrap();
        }
        let mut bindings = Bindings::default();
        bindings.insert_json(include_str!("../../../data/foundry_settlements/foundry_weapon_bindings/vanilla.json")).unwrap();
        crate::core::damage_types::SourceRegistry::shipped().classify_native(
            "minecraft:player_attack",
            Some(item),
            Some("minecraft:player"),
            &crate::core::damage_types::Registry::shipped(),
            &|_| None,
            &|item| crate::engine::weapon_profiles::item_damage_type(item, 0, &profiles, &bindings, &Default::default()),
        )
    }

    #[test]
    fn a_hit_in_another_level_marks_the_part_and_hurts_nothing() {
        let hit = BodyHit { entity: 1, damage: 5.0, source: "minecraft:player_attack".into(), weapon: None, attacker: None, struck_as: None, blunt: false, part: Some("torso".into()), by: 0, burning: false, misses: 0 };
        let (whole, mut marked) = (cow(), cow());
        assert!(mark_only(&mut marked, swing("minecraft:iron_sword"), &hit, None, 7));
        assert_ne!(marked, whole);
        for part in &mut marked.parts {
            part.marks = 0;
            part.cuts = 0;
        }
        assert_eq!(marked, whole, "only the mark differs");
    }

    #[test]
    fn a_strike_wounds_an_animal_as_the_type_it_was_captured_with() {
        let hit = |struck_as: &str| BodyHit { entity: 1, damage: 5.0, source: "minecraft:player_attack".into(), weapon: None, attacker: None, struck_as: Some(struck_as.into()), blunt: false, part: Some("torso".into()), by: 0, burning: false, misses: 0 };
        let sharp = |struck_as: &str| {
            let hit = hit(struck_as);
            strike(&mut cow(), hit.kind(Some("minecraft:iron_axe".into()), None), hit.damage, hit.blunt, hit.part.as_deref(), None, 7).unwrap().1
        };
        assert!(sharp("foundry_settlements:cut") && !sharp("foundry_settlements:blunt"));
    }

    #[test]
    fn a_burning_arrow_burns_the_part_it_struck() {
        let mut burnt = cow();
        assert!(!scorch(&mut burnt, "torso", 3));
        let torso = burnt.parts.iter().find(|p| p.name == "torso").unwrap();
        assert!(torso.damage > 0.0 && torso.marks & MARK_BURN != 0);
    }

    #[test]
    fn a_players_sword_cuts_an_animal_and_a_mace_bruises_it() {
        let (mut cut, mut bruised) = (cow(), cow());
        let (_, sharp) = strike(&mut cut, swing("minecraft:iron_sword"), 5.0, false, Some("torso"), None, 7).unwrap();
        assert!(sharp && cut.bleed_rate() > 0.0);
        let (_, sharp) = strike(&mut bruised, swing("minecraft:mace"), 5.0, true, Some("torso"), None, 7).unwrap();
        assert!(!sharp && bruised.bleed_rate() == 0.0);
    }

    #[test]
    fn players_keep_vanilla_health_while_animals_take_body_wounds() {
        assert!(takes_body_hit("minecraft:cow", "minecraft:player_attack", 4.0));
        for kind in ["minecraft:player", "foundry_settlements:colonist", "foundry_settlements:barbarian"] {
            assert!(!takes_body_hit(kind, "minecraft:player_attack", 4.0), "{kind}");
        }
        assert!(!takes_body_hit("minecraft:cow", "minecraft:player_attack", 0.0));
    }
}
