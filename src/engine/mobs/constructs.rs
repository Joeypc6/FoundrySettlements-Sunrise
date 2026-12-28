//! MECHS (#862): the constructs in the world: their long shots and shells, shock, and what their frames shrug off; hooks and goals only queue or note.

use crate::core::Vec3;
use crate::core::camp::Camp;
use crate::core::mobs::constructs::{self, Quarry, Shot, Target, is_construct};
use crate::core::raids::Note;
use crate::engine::{raid_damage, raid_world, state};
use mod_api::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Above the template's bow goal (4), below climbing, camping and the witch's throws.
const SHOOT_PRIORITY: i32 = 3;
const MAX_QUEUED: usize = 64;
/// Ticks between two looks at whom each construct may fight.
const QUARRY_EVERY: u64 = 10;

/// A shot a goal let off, fired at the end of the tick: the AI step may not add entities.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fired {
    shooter: u32,
    from: Vec3,
    velocity: Vec3,
    shell: bool,
    damage: f64,
}

/// A shell that came down, set off at the end of the tick: inside the level tick's transaction no explosion is allowed.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Landed {
    projectile: u32,
    owner: u32,
    at: Vec3,
}

static SPARK: OnceLock<ParticleKey> = OnceLock::new();
static FIRED: Mutex<Vec<Fired>> = Mutex::new(Vec::new());
static LANDED: Mutex<Vec<Landed>> = Mutex::new(Vec::new());
/// Whom each loaded construct may fight, for the hooks, which may not ask the state.
static QUARRY: Mutex<Option<HashMap<u32, Arc<Quarry>>>> = Mutex::new(None);
/// Outsiders who attacked a settlement's constructs, and until when they are fought for it.
static PROVOKED: Mutex<Option<HashMap<(Option<u32>, u32), u64>>> = Mutex::new(None);
/// Whom the shell going off now may reach.
static BLAST: Mutex<Option<Arc<Quarry>>> = Mutex::new(None);
static NOW: AtomicU64 = AtomicU64::new(0);
/// The foe each construct holds, by entity id: inside a goal the engine answers no target when the foe is a player.
static FOES: Mutex<Option<HashMap<u32, u32>>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A construct not looked at yet has nobody to fight.
fn quarry_of(construct: u32) -> Arc<Quarry> {
    lock(&QUARRY).as_ref().and_then(|q| q.get(&construct).cloned()).unwrap_or_default()
}

/// `attacker`, no raid unit, attacked `construct`: the machines of its raid fight back.
pub fn provoke(construct: u32, attacker: u32) {
    let colony = quarry_of(construct).colony;
    lock(&PROVOKED).get_or_insert_with(HashMap::new).insert((colony, attacker), NOW.load(Ordering::Relaxed) + constructs::GRUDGE);
}

fn provoked(colony: Option<u32>, id: u32) -> bool {
    lock(&PROVOKED).as_ref().and_then(|p| p.get(&(colony, id)).copied()).is_some_and(|until| NOW.load(Ordering::Relaxed) < until)
}

fn holds(quarry: &Quarry, target: &Target) -> bool {
    quarry.holds(target, provoked(quarry.colony, target.id))
}

fn target(host: &dyn Host, entity: EntityRef) -> Target {
    let living = host.living(entity);
    Target { id: entity.id().get(), living: living.is_some(), player: living.and_then(|l| l.player(host)).map(|p| p.uuid()) }
}

/// Everybody a construct of `quarry` could notice: the players at large, its colonists and who provoked it.
fn seen(host: &dyn ServerHost, level: LevelRef, quarry: &Quarry) -> Vec<(Target, Vec3)> {
    let players = host.players().server_players().into_iter().filter(|p| matches!(p.game_mode(host), Some(GameMode::Survival | GameMode::Adventure))).filter_map(|p| p.body(host)).map(|b| b.entity());
    let attackers: Vec<u32> = lock(&PROVOKED).as_ref().map(|p| p.keys().filter(|(colony, _)| *colony == quarry.colony).map(|(_, id)| *id).collect()).unwrap_or_default();
    let others = quarry.colonists.iter().copied().chain(attackers).filter_map(|id| host.entity(id)).filter(|e| host.living(*e).is_some_and(|l| l.player(host).is_none()));
    players
        .chain(others)
        .filter(|e| e.level(host) == Some(level) && e.is_alive(host) == Some(true))
        .filter_map(|e| Some((target(host, e), e.position(host)?)))
        .collect()
}

/// Each tick: whom each construct may fight, and a foe for those without a fair one.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, camps: &[Camp], now: u64) {
    NOW.store(now, Ordering::Relaxed);
    if now % QUARRY_EVERY != 0 {
        return;
    }
    if let Some(p) = lock(&PROVOKED).as_mut() {
        p.retain(|_, until| now < *until);
    }
    let mut hunted: HashMap<Option<usize>, (Arc<Quarry>, Vec<(Target, Vec3)>)> = HashMap::new();
    let mut hunters = Vec::new();
    for id in crate::engine::raiders::loaded() {
        let Some(entity) = host.entity(id).filter(|e| e.level(&*host) == Some(level)) else { continue };
        if !is_construct(&crate::engine::kind_of(&*host, entity)) {
            continue;
        }
        let (Some(uuid), Some(at)) = (entity.uuid(host), entity.position(&*host)) else { continue };
        let camp = constructs::camp_of(camps, uuid, at);
        hunted.entry(camp).or_insert_with(|| {
            let quarry = camp.map_or_else(Quarry::default, |i| {
                let ids = camps[i].colonists.iter().filter_map(|c| level.entity_by_uuid(&*host, EntityUuid(c.uuid))).map(|e| e.id().get()).collect();
                Quarry::of(&camps[i], ids)
            });
            let seen = seen(&*host, level, &quarry);
            (Arc::new(quarry), seen)
        });
        hunters.push((id, camp, at));
    }
    *lock(&QUARRY) = Some(hunters.iter().map(|(id, camp, _)| (*id, hunted[camp].0.clone())).collect());
    let mut held_foes = HashMap::new();
    for (id, camp, at) in hunters {
        let (quarry, seen) = &hunted[&camp];
        let Some(mob) = host.entity(id).and_then(|e| host.mob(e)) else { continue };
        let foes = quarry.foes(at, seen, |foe| provoked(quarry.colony, foe));
        let held = |host: &dyn Host| mob.target(host).map(|t| t.entity().id().get());
        let current = held(&*host);
        if let Some(foe) = current.filter(|c| foes.iter().any(|f| f.id == *c)) {
            held_foes.insert(id, foe);
            continue;
        }
        // Only one in sight is taken on. Another hook may refuse it, such as a captive being carried: then the next nearest.
        let chosen = foes.iter().find(|f| {
            let Some(foe) = host.entity(f.id).and_then(|e| host.living(e)) else { return false };
            let sees = host.living(mob.entity()).and_then(|me| me.has_line_of_sight(&*host, foe.entity())) == Some(true);
            sees && mob.set_target(host, Some(foe)) && held(&*host) == Some(f.id)
        });
        if let Some(foe) = chosen {
            held_foes.insert(id, foe.id);
        } else if current.is_some() {
            let _ = mob.set_target(host, None);
        }
    }
    *lock(&FOES) = Some(held_foes);
}

/// `living_change_target`: a construct keeps its foe rather than turn to somebody outside the fight.
pub fn change_target(host: &dyn Host, event: &LivingChangeTargetEvent<'_>) -> Flow {
    let Some(foe) = event.new_target.map(|t| t.entity()) else { return Flow::Continue };
    let me = event.mob.entity();
    if is_construct(&crate::engine::kind_of(host, me)) && !holds(&quarry_of(me.id().get()), &target(host, foe)) {
        return Flow::Cancel;
    }
    Flow::Continue
}

/// `explosion_detonate`: a bombard's shell reaches only whom the raid fights.
pub fn detonate(host: &dyn Host, event: &mut ExplosionDetonateEvent<'_>) {
    let Some(quarry) = lock(&BLAST).clone() else { return };
    event.entities.retain(|&e| holds(&quarry, &target(host, e)));
}

fn queue(shot: Fired) -> bool {
    let mut fired = lock(&FIRED);
    if fired.len() >= MAX_QUEUED {
        return false;
    }
    fired.push(shot);
    true
}

pub fn reset() {
    lock(&FIRED).clear();
    lock(&LANDED).clear();
    *lock(&QUARRY) = None;
    *lock(&FOES) = None;
    *lock(&PROVOKED) = None;
    *lock(&BLAST) = None;
}

fn land(shell: Landed) -> bool {
    let mut landed = lock(&LANDED);
    if landed.len() >= MAX_QUEUED {
        return false;
    }
    landed.push(shell);
    true
}

/// Each landed shell once, with whom it may reach set while it goes off.
fn burst_landed(mut burst: impl FnMut(Landed)) {
    for shell in std::mem::take(&mut *lock(&LANDED)) {
        *lock(&BLAST) = Some(quarry_of(shell.owner));
        burst(shell);
        *lock(&BLAST) = None;
    }
}

fn explode(host: &mut dyn ServerHost, shell: Landed) {
    if let Some(arrow) = host.entity(shell.projectile) {
        let _ = arrow.discard(host);
    }
    let (level, owner) = (host.level(crate::engine::DIMENSION), host.entity(shell.owner));
    let burst = level.map(|l| l.explode(host, owner, shell.at, constructs::SHELL_POWER, false, ExplosionInteraction::None, ExplosionSettings::default()));
    if let Some(Err(e)) = burst {
        log::warn!("foundry: a bombard's shell did not go off: {e:?}");
    }
}

/// The end of the server tick, outside any transaction: sets off the shells and looses the shots of this tick.
pub fn fire_queued(host: &mut dyn ServerHost) {
    burst_landed(|shell| explode(host, shell));
    let shots = std::mem::take(&mut *lock(&FIRED));
    for shot in shots {
        let Some(shooter) = host.entity(shot.shooter) else { continue };
        let (Some(level), Some(uuid)) = (shooter.level(&*host), shooter.uuid(host)) else { continue };
        let owner = [96, 64, 32, 0].map(|shift| (uuid >> shift) as u32 as i32);
        let nbt = Compound::from([
            (JavaString::from("Motion"), Tag::List(shot.velocity.map(|v| Tag::Double(v.to_bits())).to_vec())),
            (JavaString::from("Owner"), Tag::IntArray(owner.to_vec())),
            (JavaString::from("pickup"), Tag::Byte(0)),
            (JavaString::from("damage"), Tag::Double(shot.damage.to_bits())),
        ]);
        if !matches!(level.summon(host, "minecraft:arrow", shot.from, nbt), Ok(Some(_))) {
            continue;
        }
        let (sound, pitch) = if shot.shell { ("minecraft:entity.firework_rocket.launch", 0.6) } else { ("minecraft:item.crossbow.shoot", 1.5) };
        level.play_sound(host, sound, shot.from, SoundSource::Hostile, 2.0, pitch, None);
    }
}

/// Stands and shoots at a foe in clear sight from far beyond a bow's reach.
struct LongShot {
    kind: &'static str,
    shot: Shot,
    ready: u64,
}

fn game_time(cx: &GoalContext<'_>) -> u64 {
    let host = cx.host();
    cx.mob().entity().level(host).and_then(|l| l.game_time(host)).unwrap_or(0).max(0) as u64
}

impl LongShot {
    /// Where the shot leaves, how it flies and what it is aimed at.
    fn line(&self, cx: &GoalContext<'_>) -> Option<(Vec3, Vec3, Vec3)> {
        let host = cx.host();
        let me = cx.mob().entity();
        let foe = lock(&FOES).as_ref().and_then(|f| f.get(&me.id().get()).copied()).and_then(|id| host.entity(id))?;
        if foe.is_alive(host) != Some(true) {
            return None;
        }
        if let Some(player) = host.living(foe).and_then(|l| l.player(host))
            && !matches!(player.game_mode(host), Some(GameMode::Survival | GameMode::Adventure))
        {
            return None;
        }
        if !holds(&quarry_of(me.id().get()), &target(host, foe)) {
            return None;
        }
        if host.living(me)?.has_line_of_sight(host, foe) != Some(true) {
            return None;
        }
        let (at, there) = (me.position(host)?, foe.position(host)?);
        let to = [there[0], there[1] + 1.0, there[2]];
        let from = [at[0], at[1] + 1.5, at[2]];
        let gap = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let far = gap.iter().map(|g| g * g).sum::<f64>().sqrt();
        if far > constructs::RANGE || far < 1e-3 {
            return None;
        }
        Some((from, constructs::aim(from, to, self.shot.speed)?, to))
    }
}

impl Goal for LongShot {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE.union(GoalFlags::LOOK)
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        self.line(cx).is_some()
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
        self.ready = self.ready.max(game_time(cx) + self.shot.every / 2);
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let Some((from, velocity, to)) = self.line(cx) else { return };
        cx.look_at(to);
        let now = game_time(cx);
        if now < self.ready {
            return;
        }
        self.ready = now + self.shot.every;
        let entity = cx.mob().entity();
        let own = cx.host().living(entity).and_then(|l| l.attribute_value(cx.host(), "minecraft:attack_damage")).unwrap_or(2.0);
        queue(Fired { shooter: entity.id().get(), from, velocity, shell: self.kind == constructs::SIEGE_BOMBARD, damage: own * self.shot.damage });
    }
    fn name(&self) -> &'static str {
        "FoundryLongShot"
    }
}

struct ConstructPart {
    kind: &'static str,
    shot: Shot,
}

#[mod_api::sunrise_part]
impl EntityPart for ConstructPart {
    fn register_goals(&self, _host: &mut dyn ServerHost, event: &mut RegisterGoalsEvent<'_, '_>) {
        event.goals.add_goal(SHOOT_PRIORITY, LongShot { kind: self.kind, shot: self.shot, ready: 0 });
    }
}

pub fn register(r: &mut dyn Registrar) {
    let _ = SPARK.set(r.particle_key("minecraft:electric_spark"));
    for kind in [constructs::ARC_MARKSMAN, constructs::SIEGE_BOMBARD] {
        if let Some(shot) = constructs::shot_of(kind) {
            r.entity_part(kind, ConstructPart { kind, shot });
        }
    }
}

/// `projectile_impact`: a shock charge bursts, a bombard's shell goes off.
pub fn projectile_impact(host: &dyn Host, event: &ProjectileImpactEvent<'_>) {
    if event.dimension != crate::engine::DIMENSION {
        return;
    }
    if event.kind == constructs::SHOCK_CHARGE {
        raid_world::note(Note::ShockBurst { at: event.at, by: event.owner });
    } else if event.kind == "minecraft:arrow" && host.entity(event.owner).is_some_and(|o| crate::engine::kind_of(host, o) == constructs::SIEGE_BOMBARD) {
        land(Landed { projectile: event.projectile, owner: event.owner, at: event.at });
    }
}

/// `living_incoming_damage` of a construct: what flesh alone suffers is nothing to it, and lightning shocks it.
pub fn incoming(kind: &str, damage_type: &str, entity: i32) -> Flow {
    if !is_construct(kind) {
        return Flow::Continue;
    }
    if constructs::unfelt(damage_type) {
        return Flow::Cancel;
    }
    if let (true, Ok(entity)) = (constructs::shocks(damage_type), u32::try_from(entity)) {
        raid_world::note(Note::Shocked { entity });
    }
    Flow::Continue
}

/// `living_incoming_damage` of a player: a marksman's bolt goes through most of the armour.
pub fn bolt(level: &dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) {
    if event.kind != "minecraft:player" || event.source.direct_type != Some("minecraft:arrow") {
        return;
    }
    let marksman = level.causing().and_then(|c| c.kind()).and_then(raid_damage::kind_name).is_some_and(|k| k == constructs::ARC_MARKSMAN);
    if marksman {
        event.container.add_reduction_modifier(Reduction::Armor, |_, stopped| stopped * (1.0 - constructs::BOLT_PENETRATION));
    }
}

/// `mob_effect_applicable`: poison and its like find nothing to act on in a construct.
pub fn effect_applicable(host: &dyn ServerHost, event: &MobEffectApplicableEvent) -> Option<EffectApplicable> {
    if !is_construct(&crate::engine::kind_of(host, event.entity.entity())) {
        return None;
    }
    constructs::FLESH_EFFECTS.iter().any(|id| host.effect_key(id) == Some(event.effect)).then_some(EffectApplicable::Deny)
}

/// `entity_join_level`: a halt saved with the entity ends here; the camp sets it again while the shock lasts.
pub fn joined(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if is_construct(kind) {
        halt(host, entity, false);
    }
}

fn halt(host: &mut dyn ServerHost, entity: EntityRef, still: bool) {
    let Some(mob) = host.mob(entity) else { return };
    let _ = mob.set_ai_paused(host, still);
}

pub fn halt_uuid(host: &mut dyn ServerHost, level: LevelRef, uuid: u128, still: bool) {
    if let Some(entity) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
        halt(host, entity, still);
    }
}

/// The constructs' notes, with the state free.
pub fn apply(host: &mut dyn ServerHost, note: &Note) {
    let Some(level) = host.level(crate::engine::DIMENSION) else { return };
    match *note {
        Note::ShockBurst { at, by } => {
            sparks(host, level, at, constructs::SHOCK_RADIUS / 3.0, 60);
            level.play_sound(host, "minecraft:entity.lightning_bolt.impact", at, SoundSource::Players, 0.7, 1.8, None);
            for entity in constructs_near(host, level, at) {
                provoke(entity.id().get(), by);
                shock(host, level, entity);
            }
        }
        Note::Shocked { entity } => {
            if let Some(entity) = host.entity(entity).filter(|e| e.level(&*host) == Some(level)) {
                shock(host, level, entity);
            }
        }
        _ => {}
    }
}

fn constructs_near(host: &dyn ServerHost, level: LevelRef, at: Vec3) -> Vec<EntityRef> {
    let r = constructs::SHOCK_RADIUS;
    let mut found = Vec::new();
    let _ = level.visit_entities_in(host, at.map(|c| c - r), at.map(|c| c + r), &mut |entity| {
        let near = entity.position(host).is_some_and(|p| p.iter().zip(at).map(|(a, b)| (a - b).powi(2)).sum::<f64>() <= r * r);
        if near && is_construct(&crate::engine::kind_of(host, entity)) {
            found.push(entity);
        }
        std::ops::ControlFlow::Continue(())
    });
    found
}

pub fn shock(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef) {
    let kind = crate::engine::kind_of(&*host, entity);
    let (Some(uuid), Some(at)) = (entity.uuid(host), entity.position(&*host)) else { return };
    if !is_construct(&kind) {
        return;
    }
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    let stunned = state::try_with_state(|s| {
        let i = constructs::camp_of(&s.camps, uuid, at)?;
        let stunned = constructs::shock(&mut s.camps[i], uuid, &kind, now);
        s.dirty |= stunned;
        Some(stunned)
    });
    if stunned.flatten() == Some(true) {
        halt(host, entity, true);
        sparks(host, level, [at[0], at[1] + 1.0, at[2]], 0.4, 25);
        level.play_sound(host, "minecraft:block.beacon.deactivate", at, SoundSource::Hostile, 1.0, 1.6, None);
    }
}

fn sparks(host: &mut dyn ServerHost, level: LevelRef, at: Vec3, spread: f64, count: i32) {
    if let Some(&key) = SPARK.get() {
        let _ = level.send_particles(host, &ParticleOptions::simple(key), None, at, [spread; 3], 0.1, count);
    }
}

/// The shot queue and the target tables, as the re-entrancy test runs them with the state held.
#[cfg(test)]
pub(crate) fn queue_probe() {
    provoke(5, 6);
    assert!(holds(&quarry_of(5), &Target { id: 6, living: true, player: None }));
    assert!(queue(Fired { shooter: 0, from: [0.0; 3], velocity: [1.0; 3], shell: true, damage: 1.0 }));
    reset();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landed_shell_waits_for_the_end_of_the_tick_and_goes_off_once_at_its_own_foes() {
        let _lock = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        *lock(&QUARRY) = Some(HashMap::from([(8, Arc::new(Quarry { colony: Some(1), players: vec![1], colonists: vec![20] }))]));
        let shell = |x| Landed { projectile: 7, owner: 8, at: [x, 64.0, 0.0] };
        assert!(land(shell(1.0)) && land(shell(2.0)));
        assert!(lock(&BLAST).is_none());
        let mut seen = Vec::new();
        for _ in 0..2 {
            burst_landed(|s| seen.push((s.at[0], lock(&BLAST).as_ref().map(|q| q.colonists.clone()))));
        }
        assert_eq!(seen, [(1.0, Some(vec![20])), (2.0, Some(vec![20]))]);
        assert!(lock(&BLAST).is_none());
        assert_eq!((0..MAX_QUEUED + 5).filter(|_| land(shell(0.0))).count(), MAX_QUEUED);
        reset();
        assert!(lock(&LANDED).is_empty());
    }

    #[test]
    fn construct_shots_wait_in_a_bounded_queue() {
        let _lock = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        let shot = Fired { shooter: 1, from: [0.0; 3], velocity: [1.0; 3], shell: false, damage: 2.0 };
        assert_eq!((0..MAX_QUEUED + 5).filter(|_| queue(shot)).count(), MAX_QUEUED);
        reset();
        assert!(queue(shot));
        reset();
    }

    #[test]
    fn constructs_fight_an_outsider_only_for_a_while_after_an_attack_on_their_own_raid() {
        let _lock = state::QUEUE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        NOW.store(100, Ordering::Relaxed);
        let raid = |colony| Arc::new(Quarry { colony: Some(colony), players: vec![1], colonists: vec![20] });
        *lock(&QUARRY) = Some(HashMap::from([(5, raid(1)), (6, raid(1)), (7, raid(2))]));
        let outsider = Target { id: 30, living: true, player: Some(9) };
        let fights = |construct, target: &Target| holds(&quarry_of(construct), target);
        assert!(!fights(5, &outsider) && fights(5, &Target { player: Some(1), ..outsider }));
        assert!(!fights(99, &Target { player: Some(1), ..outsider }), "one not looked at yet waits");
        provoke(5, 30);
        assert!(fights(5, &outsider) && fights(6, &outsider), "the whole raid answers");
        assert!(!fights(7, &outsider), "another raid does not");
        NOW.store(100 + constructs::GRUDGE, Ordering::Relaxed);
        assert!(!fights(5, &outsider));
        NOW.store(0, Ordering::Relaxed);
        reset();
    }

    #[test]
    fn the_long_shot_goes_before_the_templates_bow_goal() {
        assert!(SHOOT_PRIORITY < 4);
    }
}
