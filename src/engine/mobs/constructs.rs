//! MECHS (#862): the constructs in the world: their long shots and shells, shock, and what their frames shrug off; hooks and goals only queue or note.

use crate::core::Vec3;
use crate::core::mobs::constructs::{self, Shot, is_construct};
use crate::core::raids::Note;
use crate::engine::{raid_damage, raid_world, state};
use mod_api::*;
use std::sync::{Mutex, OnceLock};

/// Above the template's bow goal (4), below climbing, camping and the witch's throws.
const SHOOT_PRIORITY: i32 = 3;
const MAX_QUEUED: usize = 64;

/// A shot a goal let off, fired at the end of the tick: the AI step may not add entities.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fired {
    shooter: u32,
    from: Vec3,
    velocity: Vec3,
    shell: bool,
    damage: f64,
}

static SPARK: OnceLock<ParticleKey> = OnceLock::new();
static FIRED: Mutex<Vec<Fired>> = Mutex::new(Vec::new());

fn queue(shot: Fired) -> bool {
    let mut fired = FIRED.lock().unwrap_or_else(|e| e.into_inner());
    if fired.len() >= MAX_QUEUED {
        return false;
    }
    fired.push(shot);
    true
}

pub fn reset() {
    FIRED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// `server_tick_post`: looses the shots of this tick.
pub fn fire_queued(host: &mut dyn ServerHost) {
    let shots = std::mem::take(&mut *FIRED.lock().unwrap_or_else(|e| e.into_inner()));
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
        let foe = cx.mob().target(host)?.entity();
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
        raid_world::note(Note::ShockBurst { at: event.at });
    } else if event.kind == "minecraft:arrow" && host.entity(event.owner).is_some_and(|o| crate::engine::kind_of(host, o) == constructs::SIEGE_BOMBARD) {
        raid_world::note(Note::Shell { projectile: event.projectile, owner: event.owner, at: event.at });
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
        Note::ShockBurst { at } => {
            sparks(host, level, at, constructs::SHOCK_RADIUS / 3.0, 60);
            level.play_sound(host, "minecraft:entity.lightning_bolt.impact", at, SoundSource::Players, 0.7, 1.8, None);
            for entity in constructs_near(host, level, at) {
                shock(host, level, entity);
            }
        }
        Note::Shocked { entity } => {
            if let Some(entity) = host.entity(entity).filter(|e| e.level(&*host) == Some(level)) {
                shock(host, level, entity);
            }
        }
        Note::Shell { projectile, owner, at } => {
            if let Some(arrow) = host.entity(projectile) {
                let _ = arrow.discard(host);
            }
            // Its own maker as the source, so the blast spares the raid.
            let owner = host.entity(owner);
            if let Err(e) = level.explode(host, owner, at, constructs::SHELL_POWER, false, ExplosionInteraction::None, ExplosionSettings::default()) {
                log::warn!("foundry: a bombard's shell did not go off: {e:?}");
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

fn shock(host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef) {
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

/// The shot queue and the notes, as the re-entrancy test runs them with the state held.
#[cfg(test)]
pub(crate) fn queue_probe() {
    assert!(queue(Fired { shooter: 0, from: [0.0; 3], velocity: [1.0; 3], shell: true, damage: 1.0 }));
    reset();
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_long_shot_goes_before_the_templates_bow_goal() {
        assert!(SHOOT_PRIORITY < 4);
    }
}
