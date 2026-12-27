//! Animal bodies: death, rot, the cap, the butcher's drops. A2.

use super::downed::{apply_lying_pose, game_time, has_tag};
use crate::core::animals::corpse::{self as body, CorpseHitKind, Stack, Stage};
use crate::core::animals::jobs::confirm_hunt_kill;
use crate::core::animals::{CorpseState, Note, Settings, TAG_CORPSE, handle_of};
use crate::core::goodwill::Killer;
use crate::engine::state::{self, Deferred, State};
use mod_api::*;
use std::sync::{Mutex, OnceLock, RwLock};

const NET_ANIMAL_CORPSES: &str = "foundry_settlements:animal_corpses";
const LIST_CAP: usize = 1024;
const MARK_CAP: usize = 512;
const SWEEP_STEP: u64 = 20;

#[derive(Wire, Clone, Debug, PartialEq, Eq, Default)]
pub struct AnimalCorpseStage {
    pub id: u32,
    pub stage: u8,
}

#[derive(Wire, Clone, Debug, PartialEq, Eq, Default)]
pub struct AnimalCorpseStages {
    pub all: Vec<AnimalCorpseStage>,
}

/// Sent as the stage of an animal that lies knocked out but lives.
pub const DOWN: u8 = 3;

pub fn stage_byte(stage: Stage) -> u8 {
    match stage {
        Stage::Fresh => 0,
        Stage::Rotting => 1,
        Stage::Dessicated | Stage::Gone => 2,
    }
}

/// A butchering waiting for its blow: scales the drops, moves them, adds bones.
struct Butchering {
    id: u32,
    factor: f32,
    bones: u32,
    at: [f64; 3],
    gear: Vec<ItemKey>,
    until: u64,
}

/// A loaded body: its entity, its death tick and the spot it stinks at once it is rotting.
struct Loaded {
    id: u32,
    died: u64,
    stage: Stage,
    stink: Option<[i32; 3]>,
}

static SETTINGS: RwLock<Option<Settings>> = RwLock::new(None);
static BUTCHERING: Mutex<Vec<Butchering>> = Mutex::new(Vec::new());
/// A camp's kill marks: (entity id, keeps a body, expires at).
static MARKS: Mutex<Vec<(u32, bool, u64)>> = Mutex::new(Vec::new());
static LOADED: Mutex<Vec<Loaded>> = Mutex::new(Vec::new());
/// Bodies the cap pushed out, destroyed by the next level tick.
static AWAY: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static CORPSE_HITS: Mutex<Vec<(u32, f32, String)>> = Mutex::new(Vec::new());
/// Deaths a colonist caused: (colonist uuid, victim handle), for the next level tick.
static KILLS: Mutex<Vec<(u128, u64)>> = Mutex::new(Vec::new());
static STAGE_TOKEN: OnceLock<ToClient<AnimalCorpseStages>> = OnceLock::new();
static LAST_STAGES: Mutex<Option<(AnimalCorpseStages, u64)>> = Mutex::new(None);

fn current_settings() -> Settings {
    SETTINGS.read().unwrap_or_else(|e| e.into_inner()).unwrap_or_default()
}

fn note_mark(id: u32, keep: bool, until: u64) {
    let mut marks = MARKS.lock().unwrap_or_else(|e| e.into_inner());
    marks.retain(|m| m.0 != id);
    if marks.len() >= MARK_CAP {
        marks.remove(0);
    }
    marks.push((id, keep, until));
}

fn take_mark(id: u32) -> Option<bool> {
    let mut marks = MARKS.lock().unwrap_or_else(|e| e.into_inner());
    let at = marks.iter().position(|m| m.0 == id)?;
    Some(marks.remove(at).1)
}

fn put_butchering(b: Butchering) {
    let mut all = BUTCHERING.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|x| x.id != b.id);
    if all.len() >= MARK_CAP {
        all.remove(0);
    }
    all.push(b);
}

pub(super) fn butchering_pending(id: u32) -> bool {
    BUTCHERING.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|b| b.id == id)
}

fn take_butchering(id: u32) -> Option<Butchering> {
    let mut all = BUTCHERING.lock().unwrap_or_else(|e| e.into_inner());
    let at = all.iter().position(|b| b.id == id)?;
    Some(all.remove(at))
}

fn expire(now: u64) {
    MARKS.lock().unwrap_or_else(|e| e.into_inner()).retain(|m| m.2 >= now);
    BUTCHERING.lock().unwrap_or_else(|e| e.into_inner()).retain(|b| b.until >= now);
}

fn add_loaded(id: u32, died: u64, stage: Stage) {
    let mut list = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = list.iter_mut().find(|l| l.id == id) {
        existing.stage = stage;
        return;
    }
    if list.len() >= LIST_CAP {
        list.remove(0);
    }
    list.push(Loaded { id, died, stage, stink: None });
}

fn loaded_stages() -> AnimalCorpseStages {
    let mut all: Vec<AnimalCorpseStage> = LOADED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|l| AnimalCorpseStage { id: l.id, stage: stage_byte(l.stage) })
        .collect();
    all.sort_by_key(|e| e.id);
    AnimalCorpseStages { all }
}

/// Adds the living animals that lie knocked out: a client cannot tell them from another mod's sleepers.
fn with_downed(mut stages: AnimalCorpseStages, downed: Vec<u32>) -> AnimalCorpseStages {
    let bodies: std::collections::HashSet<u32> = stages.all.iter().map(|e| e.id).collect();
    let down = downed.into_iter().filter(|id| !bodies.contains(id));
    stages.all.extend(down.map(|id| AnimalCorpseStage { id, stage: DOWN }));
    stages.all.sort_by_key(|e| e.id);
    stages.all.truncate(2 * LIST_CAP);
    stages
}

fn sync_stages(host: &mut dyn ServerHost, level: LevelRef, now: u64) {
    if level != host.level(crate::engine::DIMENSION).unwrap_or(level) || now % 5 != 0 {
        return;
    }
    let Some(token) = STAGE_TOKEN.get() else { return };
    let current = with_downed(loaded_stages(), super::table::downed_ids());
    let Ok(mut last) = LAST_STAGES.lock() else { return };
    let changed = last.as_ref().is_none_or(|(prev, at)| *prev != current || now >= at + 100 || now < *at);
    if changed {
        if let Err(e) = token.send_to_all(host, &current) {
            log::warn!("foundry: animal corpse stages not sent: {e:?}");
        }
        *last = Some((current, now));
    }
}

fn loaded_deaths() -> Vec<u64> {
    LOADED.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|l| l.died).collect()
}

/// Lets A3 and the cap reach the entity's death with the butcher's numbers; the blow itself is the caller's.
pub fn begin_butchering(host: &mut dyn ServerHost, animal: EntityRef, factor: f32, bones: u32, at: [f64; 3]) {
    let mut gear = Vec::new();
    if let Some(living) = host.living(animal) {
        for slot in EquipmentSlot::ALL {
            if let Some(stack) = living.with_equipment(&*host, slot, |v| v.project()).flatten() {
                gear.push(stack.item());
            }
        }
    }
    let until = game_time(&*host) + body::MARK_TTL;
    super::downed::mark_forced(animal.id().get());
    put_butchering(Butchering { id: animal.id().get(), factor, bones, at, gear, until });
}

/// Destroys a body that rotted away or was pushed out by the cap: only its gear drops.
fn destroy(host: &mut dyn ServerHost, animal: EntityRef) {
    let at = animal.position(&*host).unwrap_or_default();
    begin_butchering(host, animal, 0.0, 0, at);
    super::table::set_corpse(host, animal, false);
    let _ = animal.kill(host);
}

fn read_corpse(host: &mut dyn ServerHost, animal: EntityRef) -> Option<(crate::core::animals::AnimalData, CorpseState)> {
    let data = super::read(host, animal)?;
    let corpse = data.corpse?;
    Some((data, corpse))
}

pub(crate) fn is_corpse(host: &dyn Host, entity: EntityRef) -> bool {
    super::table::get(entity.id().get()).corpse || has_tag(host, entity, TAG_CORPSE)
}

fn make_room(host: &mut dyn ServerHost, settings: &Settings) {
    let ids: Vec<u32> = LOADED.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|l| l.id).collect();
    let gone: Vec<u32> = ids.into_iter().filter(|id| host.entity(*id).is_none()).collect();
    LOADED.lock().unwrap_or_else(|e| e.into_inner()).retain(|l| !gone.contains(&l.id));
    if let Some(i) = body::over_cap(&loaded_deaths(), settings) {
        let mut list = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        if i < list.len() {
            let oldest = list.remove(i);
            AWAY.lock().unwrap_or_else(|e| e.into_inner()).push(oldest.id);
        }
    }
}

pub(crate) fn death_time_of(nbt: &Compound) -> i32 {
    match nbt.get(&JavaString::from("DeathTime")) {
        Some(Tag::Short(n)) => i32::from(*n),
        Some(Tag::Int(n)) => *n,
        Some(Tag::Byte(n)) => i32::from(*n),
        _ => 0,
    }
}

pub(crate) fn clear_death_spin(host: &mut dyn ServerHost, entity: EntityRef) {
    let mut nbt = Compound::new();
    nbt.insert(JavaString::from("DeathTime"), Tag::Short(0));
    nbt.insert(JavaString::from("HurtTime"), Tag::Short(0));
    let _ = entity.merge_nbt(host, nbt);
}

pub(crate) fn settle_placed_corpse(host: &mut dyn ServerHost, entity: EntityRef, kind: &str, pos: [f64; 3], yaw: Option<f32>, corpse: bool) {
    clear_death_spin(host, entity);
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_ai_paused(host, true);
    }
    if corpse {
        let _ = entity.set_silent(host, true);
    }
    if let Some(yaw) = yaw {
        let _ = entity.teleport_to(host, pos, Some([yaw, 0.0]));
    }
    let now = game_time(&*host);
    apply_lying_pose(host, entity, kind, now);
}

fn make_corpse(host: &mut dyn ServerHost, entity: EntityRef, kind: &str, damage_type: &str, settings: &Settings) {
    let now = game_time(&*host);
    let burnt = entity.fire_ticks(&*host).is_some_and(|t| t > 0);
    if let Some(living) = host.living(entity) {
        let _ = living.set_health(host, 1.0);
    }
    make_room(host, settings);
    super::table::set_corpse(host, entity, true);
    if kind == "minecraft:chicken" {
        let mut nbt = Compound::new();
        nbt.insert(JavaString::from("EggLayTime"), Tag::Int(i32::MAX));
        let _ = entity.merge_nbt(host, nbt);
    }
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_ai_paused(host, true);
        let _ = mob.set_target(host, None);
        let _ = mob.set_brain_target(host, None);
        let _ = mob.set_persistence_required(host);
    }
    let _ = entity.set_silent(host, true);
    let _ = entity.detach_leash(host, true);
    let _ = entity.stop_riding(host);
    let _ = entity.eject_passengers(host);
    clear_death_spin(host, entity);
    apply_lying_pose(host, entity, kind, now);
    let mut data = super::read(host, entity).unwrap_or_default();
    if data.pack_key != 0 {
        let at = entity.position(&*host).unwrap_or_default();
        crate::engine::mobs::pack::queue_drop(data.pack_key, at, entity.level(&*host));
        data.pack_key = 0;
    }
    data.down_until = 0;
    let life_stage = if host.living(entity).and_then(|l| l.baby(&*host)) == Some(true) {
        crate::core::health::Stage::Baby
    } else {
        crate::core::health::Stage::Adult
    };
    let max_hp = crate::engine::health::corpse_hp(&*host, kind, life_stage).unwrap_or(body::DEFAULT_CORPSE_HP);
    let mechanical = crate::engine::health::is_mechanical(&*host, kind);
    if data.body.is_none() {
        data.body = crate::engine::health::creature_body(&*host, kind, life_stage);
    }
    let missing = data.body.as_ref().map_or(0.0, |b| b.missing_fraction());
    let mut corpse = body::fresh_with(now, burnt, max_hp, mechanical, missing);
    corpse.frenzied = has_tag(&*host, entity, crate::core::mobs::TAG_FRENZY);
    data.corpse = Some(corpse);
    super::write(host, entity, &data);
    add_loaded(entity.id().get(), now, Stage::Fresh);
    if let Some(uuid) = entity.uuid(host) {
        state::defer(Deferred::Animal(Note::Died { uuid, cause: crate::core::short(damage_type).to_owned() }));
    }
}

/// K1: lays down a body for a creeper whose swell blast left none.
pub(super) fn place(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    let settings = current_settings();
    if settings.animals && settings.corpses && settings.corpse_cap > 0 {
        make_corpse(host, entity, kind, "minecraft:explosion", &settings);
    }
}

/// A2.
pub fn register(r: &mut dyn Registrar) {
    let token = r.payload_handlers().registrar("1").play_to_client_typed::<AnimalCorpseStages>(PayloadId(NET_ANIMAL_CORPSES.into()), |stages, _cx| {
        super::lying_client::set_stages(&stages.all);
        Ok(())
    });
    let _ = STAGE_TOKEN.set(token);
}

/// A2.
pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    let tagged = is_corpse(&*host, entity);
    let saved = if tagged || super::def(&*host, kind).is_some() { super::read(host, entity).and_then(|d| d.corpse) } else { None };
    if !tagged && saved.is_none() {
        return;
    }
    if !tagged {
        super::table::set_corpse(host, entity, true);
    }
    let now = game_time(&*host);
    if let Some(mob) = host.mob(entity) {
        let _ = mob.set_ai_paused(host, true);
    }
    let _ = entity.set_silent(host, true);
    clear_death_spin(host, entity);
    apply_lying_pose(host, entity, kind, now);
    add_loaded(entity.id().get(), saved.as_ref().map_or(now, |c| c.died), saved.as_ref().map_or(Stage::Fresh, body::stage));
}

/// A2.
pub fn death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
    if butchering_pending(event.entity) {
        return Flow::Continue;
    }
    let mark = take_mark(event.entity);
    let settings = current_settings();
    if !settings.animals || !settings.corpses || settings.corpse_cap <= 0 {
        return Flow::Continue;
    }
    let Some(entity) = host.entity(event.entity) else { return Flow::Continue };
    let risen = has_tag(&*host, entity, crate::core::mobs::TAG_RISEN);
    if !body::leaves_body(event.kind, risen) || host.entity_type_in_tag(event.kind, "c:bosses") || host.mob(entity).is_none() || is_corpse(&*host, entity) {
        return Flow::Continue;
    }
    if !mark.unwrap_or_else(|| body::death_keeps_body(event.source.damage_type)) {
        return Flow::Continue;
    }
    let in_raid = has_tag(&*host, entity, crate::engine::raid_world::RAID_TAG);
    if crate::core::raid_fate::lays_body(event.kind, in_raid) {
        return Flow::Continue;
    }
    make_corpse(host, entity, event.kind, event.source.damage_type, &settings);
    Flow::Cancel
}

/// The colonist behind a death; `killer` is `None` for the crew's fake player, which is no level entity.
fn hunter_of(causing: i32, killer: Option<Option<Killer>>, acting: Option<u128>) -> Option<u128> {
    if causing <= 0 {
        return None;
    }
    match killer {
        Some(Some(Killer::Colonist(uuid))) => Some(uuid),
        Some(_) => None,
        None => acting,
    }
}

fn queue_kill(hunter: u128, victim: u64) {
    let mut kills = KILLS.lock().unwrap_or_else(|e| e.into_inner());
    if kills.len() < MARK_CAP {
        kills.push((hunter, victim));
    }
}

/// Runs under the state on a melee kill, so it only queues.
pub(super) fn note_kill(host: &mut dyn ServerHost, event: &LivingDeathEvent<'_>) {
    let causing = event.source.causing;
    let entity = (causing > 0).then(|| host.entity(causing as u32)).flatten();
    let killer = entity.map(|e| crate::engine::killer_of(host, e));
    let Some(hunter) = hunter_of(causing, killer, crate::engine::acting_colonist()) else { return };
    let Some(victim) = host.entity(event.entity) else { return };
    let Some(uuid) = victim.uuid(host) else { return };
    queue_kill(hunter, handle_of(uuid));
}

fn confirm_kills(state: &mut State, day: u64) {
    let kills = std::mem::take(&mut *KILLS.lock().unwrap_or_else(|e| e.into_inner()));
    for (hunter, victim) in kills {
        for camp in &mut state.camps {
            if confirm_hunt_kill(camp, hunter, victim, day) {
                state.dirty = true;
                let name = camp.colonists.iter().find(|c| c.uuid == hunter).map_or("?", |c| c.name.as_str());
                log::info!("foundry: {}: hunt kill by {name}, creature {victim:016x}", camp.name);
            }
        }
    }
}

/// A2.
pub fn drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
    let Some(job) = take_butchering(event.entity) else { return Flow::Continue };
    let mut gear = job.gear.clone();
    let stacks: Vec<Stack> = event
        .drops
        .iter()
        .map(|d| {
            let held = d.stack.count() == 1 && gear.iter().position(|g| *g == d.stack.item()).map(|i| gear.remove(i)).is_some();
            Stack { count: d.stack.count(), equipment: held }
        })
        .collect();
    let seed = game_time(&*host) ^ (u64::from(event.entity) << 17);
    let counts = body::scale_drops(&stacks, job.factor, seed);
    let mut kept = Vec::with_capacity(counts.len());
    for (mut drop, count) in std::mem::take(event.drops).into_iter().zip(counts) {
        if count == 0 {
            continue;
        }
        if count != drop.stack.count() && drop.stack.set_count(count).is_err() {
            continue;
        }
        drop.position = job.at;
        kept.push(drop);
    }
    if job.bones > 0 {
        let bone = Identifier::parse(body::BONES_ITEM).ok().and_then(|id| host.item_key(&id)).and_then(|key| ItemStack::new(key, job.bones));
        if let Some(stack) = bone {
            kept.push(ItemDrop::new(stack, job.at, [0.0, 0.1, 0.0], 10));
        }
    }
    *event.drops = kept;
    Flow::Continue
}

/// A2.
pub fn incoming(_level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
    let Ok(id) = u32::try_from(event.entity) else { return Flow::Continue };
    if !super::table::get(id).corpse || butchering_pending(id) {
        return Flow::Continue;
    }
    match body::classify_damage(event.source.damage_type) {
        CorpseHitKind::ForcedKill => Flow::Continue,
        CorpseHitKind::Ignored => Flow::Cancel,
        CorpseHitKind::Fire | CorpseHitKind::Explosion | CorpseHitKind::Projectile | CorpseHitKind::Melee => {
            let amount = event.container.new_damage();
            if amount > 0.0 {
                let mut hits = CORPSE_HITS.lock().unwrap_or_else(|e| e.into_inner());
                if hits.len() < MARK_CAP {
                    hits.push((id, amount, event.source.damage_type.to_owned()));
                }
            }
            Flow::Cancel
        }
    }
}

/// A2.
pub fn ticked(_host: &mut HostSide<'_>, _event: &mut EntityTickPostEvent<'_>) {}

/// A2.
pub fn healed(event: &mut LivingHealEvent<'_>) -> Flow {
    if super::table::get(event.entity).corpse { Flow::Cancel } else { Flow::Continue }
}

/// A2.
pub fn interact(host: &mut HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let id = u32::try_from(event.entity).ok()?;
    let HostSide::Server(host) = host else { return None };
    let host: &dyn ServerHost = *host;
    let corpse = super::table::get(id).corpse || host.entity(id).is_some_and(|e| has_tag(host, e, TAG_CORPSE));
    corpse.then_some(InteractionResult::Consume)
}

fn temperature(host: &dyn Host, level: LevelRef, state: &State, pos: [i32; 3]) -> f32 {
    state
        .camps
        .iter()
        .find_map(|c| c.rt.rooms.room_at(pos).and_then(|r| r.t_c))
        .or_else(|| super::super::climate::read(host, level, pos).map(|c| crate::core::temperature::outdoor_c(&c)))
        .unwrap_or(15.0)
}

fn ensure_corpse_hp(host: &dyn Host, entity: EntityRef, data: &mut crate::core::animals::AnimalData, corpse: &mut CorpseState) {
    if corpse.max_hp > 0.0 {
        return;
    }
    let kind = entity.kind(host).and_then(|k| k.id(host)).map(|n| n.as_str().to_owned()).unwrap_or_default();
    let life_stage = if host.living(entity).and_then(|l| l.baby(host)) == Some(true) {
        crate::core::health::Stage::Baby
    } else {
        crate::core::health::Stage::Adult
    };
    let max_hp = crate::engine::health::corpse_hp(host, &kind, life_stage).unwrap_or(body::DEFAULT_CORPSE_HP);
    let mechanical = crate::engine::health::is_mechanical(host, &kind);
    if data.body.is_none() {
        data.body = crate::engine::health::creature_body(host, &kind, life_stage);
    }
    corpse.max_hp = max_hp;
    corpse.hp = max_hp;
    corpse.mechanical = mechanical;
    corpse.damage_factor = if mechanical { body::MECHANICAL_DAMAGE_FACTOR } else { 1.0 };
    corpse.missing_parts = data.body.as_ref().map_or(0.0, |b| b.missing_fraction());
}

fn process_hits(host: &mut dyn ServerHost, now: u64) {
    let hits = std::mem::take(&mut *CORPSE_HITS.lock().unwrap_or_else(|e| e.into_inner()));
    for (i, (id, amount, damage_type)) in hits.into_iter().enumerate() {
        let Some(entity) = host.entity(id) else { continue };
        if !is_corpse(&*host, entity) || butchering_pending(id) {
            continue;
        }
        let Some((mut data, mut corpse)) = read_corpse(host, entity) else { continue };
        ensure_corpse_hp(&*host, entity, &mut data, &mut corpse);
        let seed = now ^ (u64::from(id) << 17) ^ (i as u64);
        let result = body::apply_damage(&mut corpse, data.body.as_mut(), amount, &damage_type, seed);
        if result.destroyed {
            destroy(host, entity);
            continue;
        }
        if result.applied > 0.0 {
            data.corpse = Some(corpse);
            super::write(host, entity, &data);
        }
    }
}

fn rot_pass(host: &mut dyn ServerHost, level: LevelRef, state: &State, now: u64) -> Vec<(u32, Stage, Option<[i32; 3]>)> {
    let due: Vec<u32> = LOADED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|l| now.wrapping_add(u64::from(l.id)) % body::ROT_STEP == 0)
        .map(|l| l.id)
        .collect();
    let mut stink = Vec::new();
    for id in due {
        let Some(entity) = host.entity(id) else { continue };
        let Some((mut data, mut corpse)) = read_corpse(host, entity) else { continue };
        ensure_corpse_hp(&*host, entity, &mut data, &mut corpse);
        let Some(at) = entity.position(&*host) else { continue };
        let pos = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
        let temp = temperature(&*host, level, state, pos);
        let rate = crate::core::perish::rate(temp);
        let dt = now.saturating_sub(corpse.last);
        let sheltered = state.camps.iter().any(|c| c.rt.rooms.room_at(pos).is_some());
        body::advance(&mut corpse, rate, now);
        let decayed = body::deteriorate(&mut corpse, dt, sheltered, temp, now ^ u64::from(id));
        let st = body::stage(&corpse);
        if st == Stage::Gone || decayed {
            destroy(host, entity);
            continue;
        }
        data.corpse = Some(corpse);
        super::write(host, entity, &data);
        stink.push((id, st, (st == Stage::Rotting && rate > 0.0).then_some(pos)));
    }
    stink
}

/// A2.
pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    *SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = Some(Settings::of(&state.rules));
    confirm_kills(state, now / 24_000);
    process_hits(host, now);
    let away = std::mem::take(&mut *AWAY.lock().unwrap_or_else(|e| e.into_inner()));
    for id in away {
        if let Some(entity) = host.entity(id) {
            destroy(host, entity);
        }
    }
    let stinks = rot_pass(host, level, state, now);
    if !stinks.is_empty() {
        let mut list = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        for (id, st, stink) in stinks {
            if let Some(l) = list.iter_mut().find(|l| l.id == id) {
                l.stage = st;
                l.stink = stink;
            }
        }
    }
    sync_stages(host, level, now);
    if now % SWEEP_STEP != 0 {
        return;
    }
    expire(now);
    let ids: Vec<u32> = LOADED.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|l| l.id).collect();
    let gone: Vec<u32> = ids.into_iter().filter(|id| host.entity(*id).is_none_or(|e| read_corpse(host, e).is_none())).collect();
    let spots: Vec<[i32; 3]> = {
        let mut list = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|l| !gone.contains(&l.id));
        list.iter().filter_map(|l| l.stink).collect()
    };
    for camp in &mut state.camps {
        if camp.rt.rotting_animals != spots {
            camp.rt.rotting_animals.clone_from(&spots);
        }
    }
}

/// Marks a camp's kill: no knock-out roll, and the body kept or not whatever the damage type is. A2.
pub fn mark_kill(host: &mut dyn ServerHost, animal: EntityRef, corpse: bool) {
    let Some(kind) = animal.kind(&*host).and_then(|k| k.id(&*host)).map(|n| n.as_str().to_owned()) else { return };
    if !body::is_corpse_eligible_kind(&kind) || host.mob(animal).is_none() {
        return;
    }
    super::downed::mark_forced(animal.id().get());
    note_mark(animal.id().get(), corpse, game_time(&*host) + body::MARK_TTL);
}

/// Sets a body's rot to `permille / 1000` (`/foundry animal rot`). A2.
pub fn set_rot(host: &mut dyn ServerHost, animal: EntityRef, permille: u32) -> bool {
    let Some((mut data, mut corpse)) = read_corpse(host, animal) else { return false };
    corpse.rot = body::rot_of_permille(permille);
    corpse.last = game_time(&*host);
    let st = body::stage(&corpse);
    data.corpse = Some(corpse);
    if !super::write(host, animal, &data) {
        return false;
    }
    let mut list = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = list.iter_mut().find(|l| l.id == animal.id().get()) {
        l.stage = st;
    }
    true
}

/// The probe the re-entry table runs: every lock this slice takes, with no state and no host.
#[cfg(test)]
pub(crate) fn probe(id: u32) {
    note_mark(id, true, 1);
    let _ = take_mark(id);
    let _ = butchering_pending(id);
    let _ = take_butchering(id);
    let _ = loaded_deaths();
    let _ = loaded_stages();
    let _ = current_settings();
    let _ = CORPSE_HITS.lock().unwrap_or_else(|e| e.into_inner()).len();
    let _ = KILLS.lock().unwrap_or_else(|e| e.into_inner()).len();
    let _ = LAST_STAGES.lock().unwrap_or_else(|e| e.into_inner()).is_some();
}

/// A2.
pub fn reset() {
    *SETTINGS.write().unwrap_or_else(|e| e.into_inner()) = None;
    BUTCHERING.lock().unwrap_or_else(|e| e.into_inner()).clear();
    MARKS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    LOADED.lock().unwrap_or_else(|e| e.into_inner()).clear();
    AWAY.lock().unwrap_or_else(|e| e.into_inner()).clear();
    CORPSE_HITS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    KILLS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *LAST_STAGES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    static GUARD: Mutex<()> = Mutex::new(());

    #[test]
    fn only_a_colonist_the_death_names_is_a_hunter() {
        let other = Some(Some(Killer::Player(3)));
        assert_eq!(hunter_of(5, Some(Some(Killer::Colonist(7))), None), Some(7), "arrow owner");
        assert_eq!(hunter_of(5, None, Some(7)), Some(7), "the crew's swing for a colonist");
        assert_eq!(hunter_of(5, None, None), None, "an unknown entity");
        assert_eq!(hunter_of(5, other, Some(7)), None, "a player");
        assert_eq!(hunter_of(5, Some(None), Some(7)), None, "another mob");
        assert_eq!(hunter_of(0, None, Some(7)), None, "/kill, fire, a fall");
    }

    #[test]
    fn a_queued_kill_reaches_its_hunter_once() {
        use crate::core::camp::{Camp, Task, TaskKind};
        use crate::core::jobs::{Action, JobKey, Stage};
        let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let mut camp = Camp::new(1, "Test", [0, 64, 0]);
        let id = camp.recruit(7, "Ada", 0).expect("recruit");
        let i = camp.index(id).expect("colonist");
        let hunt = TaskKind::Job(JobKey::Hunt { target: 9 });
        camp.colonists[i].task = Some(Task::new(hunt, vec![Stage::new([0, 64, 0], Action::Attack { target: 9 })], vec![], 0));
        let mut state = State::default();
        state.camps = vec![camp];
        queue_kill(7, 9);
        queue_kill(7, 9);
        queue_kill(8, 9);
        confirm_kills(&mut state, 0);
        assert_eq!(state.camps[0].colonists[i].title_progress.counters.get("animals_hunted"), Some(&1));
        assert!(state.dirty);
        assert_eq!(state.camps[0].raid_ai.fates.hunt_kills.len(), 1);
        assert_eq!(state.camps[0].raid_ai.fates.hunt_kills.get(&id), Some(&9));
        assert!(KILLS.lock().unwrap_or_else(|e| e.into_inner()).is_empty());
    }

    #[test]
    fn marks_are_taken_once_and_expire() {
        let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        note_mark(5, true, 100);
        note_mark(6, false, 10);
        assert_eq!(take_mark(5), Some(true));
        assert_eq!(take_mark(5), None);
        expire(50);
        assert_eq!(take_mark(6), None, "an unused mark is forgotten");
        note_mark(7, true, 1);
        note_mark(7, false, 2);
        assert_eq!(take_mark(7), Some(false), "a later mark replaces the earlier");
    }

    #[test]
    fn a_butchering_is_pending_until_taken_and_expires() {
        let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        put_butchering(Butchering { id: 3, factor: 0.5, bones: 0, at: [1.0, 2.0, 3.0], gear: Vec::new(), until: 40 });
        assert!(butchering_pending(3));
        let b = take_butchering(3).expect("pending");
        assert_eq!((b.factor, b.at), (0.5, [1.0, 2.0, 3.0]));
        assert!(!butchering_pending(3));
        put_butchering(Butchering { id: 4, factor: 1.0, bones: 2, at: [0.0; 3], gear: Vec::new(), until: 10 });
        expire(11);
        assert!(!butchering_pending(4));
    }

    #[test]
    fn knocked_out_animals_are_sent_beside_the_bodies() {
        let bodies = AnimalCorpseStages { all: vec![AnimalCorpseStage { id: 4, stage: 2 }, AnimalCorpseStage { id: 9, stage: 0 }] };
        let sent = with_downed(bodies, vec![7, 4, 1]);
        let rows: Vec<_> = sent.all.iter().map(|e| (e.id, e.stage)).collect();
        assert_eq!(rows, [(1, DOWN), (4, 2), (7, DOWN), (9, 0)]);
    }

    #[test]
    fn the_loaded_list_keeps_each_body_once_in_death_order() {
        let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        add_loaded(1, 30, Stage::Fresh);
        add_loaded(1, 99, Stage::Rotting);
        add_loaded(2, 10, Stage::Dessicated);
        assert_eq!(loaded_deaths(), vec![30, 10]);
        assert_eq!(
            loaded_stages().all,
            vec![AnimalCorpseStage { id: 1, stage: 1 }, AnimalCorpseStage { id: 2, stage: 2 }]
        );
        assert_eq!((stage_byte(Stage::Fresh), stage_byte(Stage::Rotting), stage_byte(Stage::Dessicated)), (0, 1, 2));
        reset();
        assert!(loaded_deaths().is_empty());
        assert!(loaded_stages().all.is_empty());
    }

    #[test]
    fn settings_default_before_the_first_tick_and_clear_on_reset() {
        let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        assert_eq!(current_settings(), Settings::default());
        *SETTINGS.write().unwrap() = Some(Settings { corpse_cap: 5, ..Settings::default() });
        assert_eq!(current_settings().corpse_cap, 5);
        reset();
        assert_eq!(current_settings(), Settings::default());
    }

    #[test]
    fn death_time_of_reads_short_int_byte_and_defaults_to_zero() {
        let mut nbt = Compound::new();
        assert_eq!(death_time_of(&nbt), 0);
        nbt.insert(JavaString::from("DeathTime"), Tag::Short(7));
        assert_eq!(death_time_of(&nbt), 7);
        nbt.insert(JavaString::from("DeathTime"), Tag::Int(12));
        assert_eq!(death_time_of(&nbt), 12);
        nbt.insert(JavaString::from("DeathTime"), Tag::Byte(3));
        assert_eq!(death_time_of(&nbt), 3);
    }
}
